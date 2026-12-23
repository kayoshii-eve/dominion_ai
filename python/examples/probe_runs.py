"""Plays saved checkpoints of examples/train_solitaire.py on games 0 to 499 of seed 10002 and prints
one JSON line a checkpoint: what is bought, how likely each buy is when legal, what is trashed, and
the turns that play Village, Smithy and Remodel together. No training.

    uv run --locked --group learn python examples/probe_runs.py fg|sg sampled|greedy NAME=RUNDIR...

``sampled`` draws each action from the policy, ``greedy`` takes the most probable one.
"""

import collections, json, sys
from pathlib import Path
import numpy as np
import torch
from dominion import STOP, card_number
from dominion.layout import FIELDS, PHASES, ZONES, get
from dominion.learn.features import featurize
from dominion.learn.net import NetConfig, PolicyValueNet, to_torch
from dominion.policies import choice_of
from dominion.solitaire import SETS, own_turn_of
from dominion.solitaire_env import SolitaireEnv

GAMES = 500
torch.set_num_threads(1)
kingdom = SETS["First Game" if sys.argv[1] == "fg" else "Silver & Gold"]
sampled = sys.argv[2] == "sampled"
NAMES = (*kingdom, "Copper", "Silver", "Gold", "Estate", "Duchy", "Province", "Curse")
TRASH = ZONES.index("trash")
for arg in sys.argv[3:]:
    name, run = arg.split("=", 1)
    data = torch.load(Path(run) / "checkpoint.pt", weights_only=True)
    model = PolicyValueNet(NetConfig(**json.loads(data["config"])["net"]))
    model.load_state_dict(data["model"])
    gen = torch.Generator().manual_seed(0)
    env = SolitaireEnv(256, 10002, kingdom, 1, 100)
    done, last_turn = set(), {}
    offered, prob = collections.Counter(), collections.Counter()
    bought, turns_of = collections.Counter(), collections.defaultdict(list)
    games_with = collections.defaultdict(set)
    played = collections.defaultdict(set)  # (game, turn) to the Actions played in it
    trash = {}  # game to {card: most seen in the trash}
    entropy, buys_seen = 0.0, 0
    while not done.issuperset(range(GAMES)):
        obs, mask, game = env.obs, env.mask, env.game
        with torch.no_grad():
            logp = model(to_torch(featurize(obs, mask)))[0]
        p = logp.exp()
        actions = (torch.multinomial(p, 1, generator=gen)[:, 0] if sampled else logp.argmax(1)).numpy()
        inside = game < GAMES
        turn = own_turn_of(obs[:, FIELDS["turn_number"].offset], 0)
        buying = inside & (obs[:, FIELDS["asker_kind"].offset] == 0) & (obs[:, FIELDS["asker"].offset] == PHASES.index("buy")) & (obs[:, FIELDS["step"].offset] == 0)
        pn = p.numpy()
        entropy += float(-(pn * np.where(mask, logp.numpy(), 0.0)).sum(1)[buying].sum())
        buys_seen += int(buying.sum())
        for n in NAMES:
            c = choice_of(n)
            legal = buying & mask[:, c]
            offered[n] += int(legal.sum())
            prob[n] += float(pn[legal, c].sum())
            took = buying & (actions == c)
            bought[n] += int(took.sum())
            turns_of[n] += turn[took].tolist()
            games_with[n].update(game[took].tolist())
        cards, this = get(obs, "card"), get(obs, "turn_played")
        for n in ("Village", "Smithy", "Remodel", "Moneylender", "Chapel", "Throne Room", "Laboratory"):
            if n in kingdom:
                hit = inside & (((cards == card_number(n)) * this).sum(1) > 0)
                for g, t in zip(game[hit].tolist(), turn[hit].tolist()):
                    played[g, t].add(n)
        in_trash = get(obs, "known")[:, TRASH, :]
        for n in NAMES:
            count = (in_trash * (cards == card_number(n))).sum(1)
            for i in np.flatnonzero(inside & (count > 0)):
                t = trash.setdefault(int(game[i]), {})
                t[n] = max(t.get(n, 0), int(count[i]))
        for i in np.flatnonzero(inside):
            last_turn[int(game[i])] = int(turn[i])
        resolved = env.step(actions)
        done.update(resolved.game[resolved.next < 0].tolist())
    trashed = collections.Counter()
    for t in trash.values():
        trashed.update(t)
    sets = collections.Counter()
    for s in played.values():
        sets["triple"] += {"Village", "Smithy", "Remodel"} <= s
        sets["village_smithy"] += {"Village", "Smithy"} <= s
        sets["remodel"] += "Remodel" in s
    print(json.dumps({
        "name": name, "decisions": data["decisions"], "turns": round(float(np.mean([last_turn[g] for g in range(GAMES)])), 2),
        "buy_entropy": round(entropy / max(buys_seen, 1), 3),
        "buys": {n: round(c / GAMES, 2) for n, c in bought.most_common() if c},
        "prob_when_legal": {n: float(f"{prob[n] / offered[n]:.2g}") for n in NAMES if offered[n]},
        "median_turn": {n: int(np.median(v)) for n, v in turns_of.items() if len(v) >= 50},
        "games_with": {n: len(v) for n, v in games_with.items() if v},
        "trashed_per_game": {n: round(c / GAMES, 2) for n, c in trashed.most_common()},
        "games_that_trashed": len(trash),
        "turns_played": len(set((g, t) for g in range(GAMES) for t in range(1, last_turn[g] + 1))),
        **{k: int(v) for k, v in sets.items()},
    }), flush=True)
