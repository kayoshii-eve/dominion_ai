"""The learner of ``solo``: PPO over pieces of games, with V-trace where a plan chose. Needs PyTorch.

The value is the expected result of the game under the policy, ``MIDDLE + SPREAD * out.win``. With ``p``
the policy's probability of an action when it was played and ``m`` the one it was really drawn with (they
differ only where a plan named a card), ``w = p / m`` is at most ``1 / (1 - FOLLOW)``. A decision's
change of value counts ``w`` times in the value targets, and the trace behind it is cut by ``min(1, w)``.
So the value stays that of the policy, never of the plan.

The policy loss of a decision has weight ``w``. A card the policy has given up has ``p`` near 0 and could
never come back, so an action a plan forced weighs at least ``FORCED``. That is a step along its own
advantage, up or down alike: luck has mean 0 and moves nothing, unlike imitation of the games that went
well. An action already below ``RARE`` is not pushed down further. The advantage asks what the forced
action is worth if the policy plays on from there; plans visit decks at every stage of being built, so a
combination is learnt from its last card back to its first.

A piece ends inside games. The last decision of each unfinished game waits for the next piece, and the
ones before it are taught by its value.
"""

from __future__ import annotations

from dataclasses import dataclass

import numpy as np
import torch
from torch import nn

from dominion.selfplay.net import EntityTransformer
from dominion.selfplay.solo import FOLLOW, Ended, Games
from dominion.selfplay.tokens import Tokens, tokenize

MIDDLE, SPREAD = -20.0, 8.0
FORCED, RARE = 0.3, 0.005
QUIET = 0.3
"""Advantages are divided by their spread, but by no less than this, in turns: a piece in which no choice
mattered would else teach noise at full strength."""


@dataclass(frozen=True)
class Settings:
    rows: int = 512
    decisions: int = 16_384
    epochs: int = 3
    minibatch: int = 1024
    trace: float = 0.97
    clip: float = 0.2
    entropy: float = 0.01
    value: float = 0.5
    rate: float = 1e-4
    warmup: int = 500  # optimiser steps
    decay: float = 0.01
    norm: float = 1.0
    drift: float = 0.03  # no further epoch once the KL of one has passed this
    exploring: float = 0.25


WIDE, STEP = 32, 128
"""Batches go to the device ``WIDE`` actions wide and, when playing, in multiples of ``STEP`` rows: MPS
keeps memory for every shape it has seen."""


def widened(tokens: Tokens) -> Tokens:
    more = ((0, 0), (0, max(0, WIDE - tokens.action.shape[1])))
    return tokens._replace(action=np.pad(tokens.action, more, constant_values=-1), read=np.pad(tokens.read, more))


def answer(net: EntityTransformer, tokens: Tokens) -> tuple[np.ndarray, np.ndarray]:
    """Probabilities ``(n, a)`` and values ``(n,)``."""
    device, (n, a) = next(net.parameters()).device, tokens.action.shape
    more = -n % STEP
    full = (np.concatenate([x, np.repeat(x[:1], more, 0)]) for x in widened(tokens))
    with torch.no_grad():
        out = net(Tokens(*(torch.from_numpy(x).to(device) for x in full)))
        said = torch.cat([out.policy.exp(), out.win[:, None]], 1).float().cpu().numpy()[:n]
    return said[:, :a], MIDDLE + SPREAD * said[:, -1]


def drawn(p: np.ndarray, rng: np.random.Generator) -> np.ndarray:
    up_to = p.cumsum(1, dtype=np.float64)
    return (up_to <= (rng.random(len(p)) * up_to[:, -1])[:, None]).sum(1)


def policy_of(net: EntityTransformer, rng: np.random.Generator | None = None):
    """``solo.Policy``: the likeliest action, or with ``rng`` one drawn. A net with ``always``, a function of
    one row and its mask, takes the action that says where it says one (-1: none)."""
    always = getattr(net, "always", None)

    def policy(obs: np.ndarray, mask: np.ndarray) -> np.ndarray:
        tokens = tokenize(obs, mask)
        p, _ = answer(net, tokens)
        column = p.argmax(1) if rng is None else drawn(p, rng)
        taken = tokens.action[np.arange(len(p)), column]
        if always:
            told = np.array([always(o, m) for o, m in zip(obs, mask)], np.int64)
            taken = np.where(told >= 0, told, taken)
        return taken

    return policy


@dataclass
class Taken:
    """One decision, kept until the piece that learns from it."""

    tokens: tuple[np.ndarray, ...]
    column: int
    p: float
    weight: float
    value: float
    forced: bool


def traced(
    value: np.ndarray, after: np.ndarray, last: np.ndarray, weight: np.ndarray, trace: float
) -> tuple[np.ndarray, np.ndarray]:
    """Advantages and value targets of decisions in the order of their games. ``after`` is the value of
    the next one, or the result where the game ended; ``last`` is where this piece of a game stops."""
    gain, target, d = np.empty(len(value)), np.empty(len(value)), 0.0
    for i in range(len(value) - 1, -1, -1):
        if last[i]:
            d = 0.0
        change = after[i] - value[i]
        gain[i] = change + trace * d
        d = weight[i] * change + trace * min(1.0, weight[i]) * d
        target[i] = value[i] + d
    return gain, target


def policy_weight(weight: np.ndarray, forced: np.ndarray, p: np.ndarray, gain: np.ndarray) -> np.ndarray:
    lift = forced & ((p > RARE) | (gain > 0))
    return np.where(lift, np.maximum(weight, FORCED), weight)


class Collector:
    def __init__(self, games: Games, net: EntityTransformer, settings: Settings, rng: np.random.Generator):
        self.games, self.net, self.settings, self.rng = games, net, settings, rng
        self.held: list[list[Taken]] = [[] for _ in range(games.n)]

    def collect(self, wait=lambda: None) -> tuple[dict, list[Ended]]:
        """At least ``settings.decisions`` decisions as arrays, and the games that ended meanwhile."""
        ended, chains, count, games = [], [], 0, self.games
        while count < self.settings.decisions:
            wait()
            rows, actions = games.rows, np.zeros(0, np.int64)
            if len(rows):
                actions = self._decide(rows)
                count += len(rows)
            for i, end in games.step(actions):
                ended.append(end)
                if self.held[i]:
                    chains.append((self.held[i], end.result))
                self.held[i] = []
        for i, chain in enumerate(self.held):
            if len(chain) > 1:
                chains.append((chain[:-1], chain[-1].value))
                self.held[i] = chain[-1:]
        return self._arrays(chains), ended

    def _decide(self, rows: np.ndarray) -> np.ndarray:
        obs, mask = self.games.obs, self.games.mask
        t = tokenize(obs, mask)
        p, value = answer(self.net, t)
        column = drawn(p, self.rng)
        for j, i in enumerate(rows):
            plan, named = self.games.spec[i].plan, -1
            wanted = -1 if plan is None else plan.wants(obs[j], mask[j], self.rng)
            if wanted >= 0:
                named = int(np.flatnonzero(t.action[j] == wanted)[0])
                if self.rng.random() < FOLLOW:
                    column[j] = named
            chosen, forced = float(p[j, column[j]]), bool(column[j] == named)
            truly = chosen if named < 0 else (1 - FOLLOW) * chosen + FOLLOW * forced
            self.held[i].append(Taken(tuple(x[j] for x in t), int(column[j]), chosen, chosen / truly, float(value[j]), forced))
        return t.action[np.arange(len(rows)), column]

    def _arrays(self, chains: list) -> dict:
        taken = [d for chain, _ in chains for d in chain]
        value = np.array([d.value for d in taken])
        stop = np.cumsum([len(c) for c, _ in chains]) - 1
        last = np.zeros(len(taken), bool)
        last[stop] = True
        after = np.roll(value, -1)
        after[stop] = [v for _, v in chains]
        weight, p = np.array([d.weight for d in taken]), np.array([d.p for d in taken])
        gain, target = traced(value, after, last, weight, self.settings.trace)
        fields = []
        for f, name in enumerate(Tokens._fields):
            column = [d.tokens[f] for d in taken]
            if name in ("action", "read"):
                wide = np.full((len(column), max(map(len, column))), -1 if name == "action" else 0, np.int64)
                for row, x in zip(wide, column):
                    row[: len(x)] = x
                fields.append(wide)
            else:
                fields.append(np.array(column))
        numbers = {"before": np.log(np.maximum(p, 1e-30)), "weight": weight, "gain": gain, "target": target, "value": value}
        return {
            "tokens": Tokens(*fields),
            "column": np.array([d.column for d in taken]),
            "forced": np.array([d.forced for d in taken]),
            **{name: x.astype(np.float32) for name, x in numbers.items()},
        }


class Learner:
    def __init__(self, net: EntityTransformer, settings: Settings):
        self.net, self.settings, self.steps = net, settings, 0
        self.device = next(net.parameters()).device
        self.optimizer = torch.optim.AdamW(net.parameters(), settings.rate, weight_decay=settings.decay)

    def learn(self, data: dict) -> dict:
        s, n = self.settings, len(data["column"])

        def put(x: np.ndarray) -> torch.Tensor:
            return torch.from_numpy(x).to(self.device)

        tokens = Tokens(*map(put, widened(data["tokens"])))
        normal = (data["gain"] - data["gain"].mean()) / max(float(data["gain"].std()), QUIET)
        push = policy_weight(data["weight"], data["forced"], np.exp(data["before"]), normal).astype(np.float32)
        gain, column, before, weight = map(put, (normal, data["column"], data["before"], push))
        own = put((~data["forced"]).astype(np.float32))
        target = put((data["target"] - np.float32(MIDDLE)) / np.float32(SPREAD))
        size, rows, epochs = min(s.minibatch, n), [], 0
        for _ in range(s.epochs):
            order, first = torch.randperm(n, device=self.device), len(rows)
            for at in range(0, n - size + 1, size):
                part = order[at : at + size]
                out = self.net(Tokens(*(x[part] for x in tokens)))
                moved = out.policy.gather(1, column[part, None])[:, 0] - before[part]
                ratio, g = moved.exp(), gain[part]
                policy = -(weight[part] * torch.minimum(ratio * g, ratio.clamp(1 - s.clip, 1 + s.clip) * g)).mean()
                value = nn.functional.smooth_l1_loss(out.win, target[part])
                entropy = -(out.policy.exp() * out.policy.masked_fill(out.policy == -torch.inf, 0)).sum(1).mean()
                loss = policy + s.value * value - s.entropy * entropy
                self.optimizer.zero_grad()
                loss.backward()
                norm = nn.utils.clip_grad_norm_(self.net.parameters(), s.norm)
                self.steps += 1
                for group in self.optimizer.param_groups:
                    group["lr"] = s.rate * min(1.0, self.steps / s.warmup)
                self.optimizer.step()
                with torch.no_grad():
                    kl = ((ratio - 1 - moved) * own[part]).sum() / own[part].sum().clamp(min=1)
                    clipped = ((ratio - 1).abs() > s.clip).float().mean()
                    rows.append(torch.stack([loss, policy, value, entropy, kl, clipped, norm]))
            epochs += 1
            if float(torch.stack(rows[first:])[:, 4].mean()) > s.drift:
                break
        said = torch.stack(rows).float().cpu().numpy()
        if self.device.type == "mps":
            torch.mps.empty_cache()
        names = ("loss", "policy", "value", "entropy", "kl", "clipped", "grad_norm")
        left = np.var(data["target"] - data["value"]) / max(float(np.var(data["target"])), 1e-8)
        forced = data["forced"]
        some = bool(forced.any())
        return {
            **dict(zip(names, said.mean(0).tolist())),
            "kl_last": float(said[-(len(said) // epochs) :, 4].mean()),
            "explained": float(1 - left),
            "epochs": epochs,
            "learned": n,
            "forced": float(forced.mean()),
            "forced_better": float((data["gain"][forced] > 0).mean()) if some else 0.0,
            "forced_gain": float(data["gain"][forced].mean()) if some else 0.0,
            "forced_p": float(np.exp(data["before"][forced]).mean()) if some else 0.0,
        }
