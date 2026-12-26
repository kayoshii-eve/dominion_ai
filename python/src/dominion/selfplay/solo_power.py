"""The power of a deck: the coins one turn of it yields on average, played by one rule for all cards that
reads only ``effects``. It says at once whether a card trashed, gained or bought made the deck better, long
before the game's result does, and it owes nothing to how well the learning policy plays yet.

``coins`` simulates it; ``Power`` is a small network fitted to simulated random decks, for speed. ``left``
turns it into turns: the points still short, in Provinces, at 8 coins each and ``power`` coins a turn.

    python -m dominion.selfplay.solo_power OUT.pt     (a minute and a half on 8 cores)
"""

from __future__ import annotations

import sys
from multiprocessing import Pool

import numpy as np
import torch
from torch import nn

from dominion import FIRST_CARD, STOP, Game, card_number, layout
from dominion.policies import PLAY_ALL
from dominion.selfplay import effects
from dominion.selfplay.kingdoms import BASE, _ten

NAMES = ("Copper", "Silver", "Gold", "Estate", "Duchy", "Province", "Curse", *BASE)
NUMBERS = np.array([card_number(n) for n in NAMES])
_T = np.nan_to_num(effects._TABLE)


def _of(column: str) -> np.ndarray:
    return _T[:, effects.COLUMNS.index(column)]


_FIRST = _of("actions") * 100 + _of("cards") * 3 + _of("coins") * 2 + _of("coins_later") + _of("draw_to") / 2 + _of("plays") * 150
"""Which Action is played first: those that give an Action back, then the one with most cards and coins."""


def one_turn(kingdom, deck: dict[str, int], seed: int) -> int:
    """The coins of a turn of ``deck``, freshly shuffled. Nothing is trashed that may be kept."""
    game = Game.later(list(kingdom), seed, 9, (list(deck.items()), [("Copper", 7), ("Estate", 3)]), [])
    while True:
        seat, _, kind, asker, _ = game.decision
        mask = game.legal_mask()
        legal = np.flatnonzero(mask)
        cards = legal[legal >= FIRST_CARD]
        if seat == 0 and kind == 0:
            phase = layout.PHASES[asker]
            if phase == "buy":
                return int(layout.get(game.observe(0)[0], "turn_coins"))
            if phase == "action":
                action = cards[_FIRST[cards - FIRST_CARD].argmax()] if len(cards) else STOP
            else:
                action = PLAY_ALL if mask[PLAY_ALL] else cards[0] if len(cards) else STOP
        elif mask[STOP]:
            action = STOP
        else:
            action = cards[_of("cost_coins")[cards - FIRST_CARD].argmin()] if len(cards) else legal[0]
        game.step(int(action))


def coins(kingdom, deck: dict[str, int], turns: int = 40, seed: int = 0) -> float:
    return float(np.mean([one_turn(kingdom, deck, seed + i) for i in range(turns)]))


def _example(seed: int) -> tuple[list[int], float]:
    from dominion.selfplay.solo_practice import middle

    rng = np.random.default_rng([31, seed])
    kingdom = _ten(rng, BASE)
    deck = dict(middle(rng, kingdom, int(rng.integers(1, 20))).deck)
    if rng.random() < 0.3:
        deck["Duchy"] = int(rng.integers(1, 5))
    if rng.random() < 0.5:
        for c in ("Copper", "Estate"):
            deck[c] = int(rng.integers(0, deck.get(c, 0) + 1))
    deck = {c: n for c, n in deck.items() if n} or {"Copper": 1}
    return [deck.get(n, 0) for n in NAMES], coins(kingdom, deck, 40, seed * 64)


class Power(nn.Module):
    def __init__(self):
        super().__init__()
        does = np.array(effects.table()[NUMBERS])
        self.register_buffer("does", torch.tensor(does, dtype=torch.float32))
        self.net = nn.Sequential(nn.Linear(2 * len(NAMES) + 2 + does.shape[1], 192), nn.GELU(), nn.Linear(192, 192), nn.GELU(), nn.Linear(192, 1))

    def forward(self, count: torch.Tensor) -> torch.Tensor:
        """Coins of decks ``(n, len(NAMES))``, the copies of each card."""
        size = count.sum(1, keepdim=True).clamp(min=1)
        share = count / size
        x = torch.cat([share * 4, count / 5, size / 20, 5 / size.clamp(min=5), share @ self.does * 4], 1)
        return self.net(x)[:, 0] * 3 + 5

    def turns(self, count: np.ndarray, short: np.ndarray) -> np.ndarray:
        """Turns until ``short`` points are bought at Provinces' price with the power the deck has now."""
        with torch.no_grad():
            power = self(torch.from_numpy(count.astype(np.float32))).numpy()
        return np.minimum(short / 6 * 8 / np.maximum(power, 1.0), 40.0)


def fit(count: np.ndarray, power: np.ndarray, steps: int = 6000, seed: int = 0) -> Power:
    torch.manual_seed(seed)
    model, x, y = Power(), torch.from_numpy(count.astype(np.float32)), torch.from_numpy(power.astype(np.float32))
    optimizer = torch.optim.AdamW(model.parameters(), 2e-3)
    schedule = torch.optim.lr_scheduler.OneCycleLR(optimizer, 3e-3, steps)
    for _ in range(steps):
        part = torch.randint(len(y), (1024,))
        optimizer.zero_grad()
        nn.functional.mse_loss(model(x[part]), y[part]).backward()
        optimizer.step()
        schedule.step()
    return model.eval()


def load(path) -> Power:
    model = Power()
    model.load_state_dict(torch.load(path, weights_only=True))
    return model.eval()


if __name__ == "__main__":
    with Pool(8) as pool:
        made = pool.map(_example, range(90_000), chunksize=500)
    torch.save(fit(np.array([a for a, _ in made]), np.array([b for _, b in made])).state_dict(), sys.argv[1])
