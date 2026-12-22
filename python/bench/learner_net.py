"""Rows per second of the learner's features and network: docs/design/stage1-learner.md.

On rows of First Game (the smithy rule on both seats): ``featurize``, a forward pass without
gradient and one training step (forward, a policy and value loss, backward, Adam) of
``dominion.learn.net`` at several batch sizes, on the CPU and on MPS where there is one. The
forward pass and the step include moving the batch to the device; the forward pass also brings
the values back. Each case is run once per round, rounds one after another, so that the load of
the machine falls on all of them; the table is the median of the rounds and their range, and
CPU seconds per wall second of the process.

    uv run --locked --group learn python bench/learner_net.py --threads 1
    uv run --locked --group learn python bench/learner_net.py --threads 4
"""

import argparse
import os
import time

parser = argparse.ArgumentParser()
parser.add_argument("--threads", type=int, default=1)
parser.add_argument("--sizes", default="256,1024,4096")
parser.add_argument("--rounds", type=int, default=7)
args = parser.parse_args()
# Before NumPy and PyTorch are imported: Accelerate and OpenMP read these once.
for var in ("VECLIB_MAXIMUM_THREADS", "OPENBLAS_NUM_THREADS", "OMP_NUM_THREADS"):
    os.environ[var] = str(args.threads)

import numpy as np  # noqa: E402
import torch  # noqa: E402

import dominion as dm  # noqa: E402
from dominion.bots import BigSmithy  # noqa: E402
from dominion.learn.features import featurize  # noqa: E402
from dominion.learn.net import PolicyValueNet, to_torch  # noqa: E402

FIRST_GAME = ["Cellar", "Market", "Merchant", "Militia", "Mine", "Moat", "Remodel", "Smithy", "Village", "Workshop"]


def rows(n: int) -> tuple[np.ndarray, np.ndarray]:
    """``n`` rows from several stages of 512 games, in a fixed random order."""
    env, bot = dm.VecEnv(512, 1, FIRST_GAME), BigSmithy(1)
    batch, obs, mask = env.reset(), [], []
    step = 0
    while sum(map(len, obs)) < n:
        if step % 10 == 5:
            obs.append(batch.obs.copy())
            mask.append(batch.mask.copy())
        batch = env.step(bot(batch.obs, batch.mask))
        step += 1
    order = np.random.default_rng(1).permutation(sum(map(len, obs)))[:n]
    return np.concatenate(obs)[order], np.concatenate(mask)[order]


def main() -> None:
    torch.set_num_threads(args.threads)
    sizes = [int(s) for s in args.sizes.split(",")]
    obs, mask = rows(max(sizes))
    devices = ["cpu", "mps"] if torch.backends.mps.is_available() else ["cpu"]
    cases = {}
    for n in sizes:
        o, m = obs[:n], mask[:n]
        features = featurize(o, m)
        action = torch.from_numpy(m.argmax(1))
        cases["features", "numpy", n] = lambda o=o, m=m: featurize(o, m)
        for device in devices:
            torch.manual_seed(0)
            model = PolicyValueNet().to(device)
            adam = torch.optim.Adam(model.parameters(), lr=3e-4)

            def forward(features=features, model=model, device=device):
                with torch.no_grad():
                    model(to_torch(features, device))[1].cpu()

            def step(features=features, model=model, adam=adam, device=device, action=action):
                log_policy, value = model(to_torch(features, device))
                loss = -log_policy.gather(1, action.to(device)[:, None]).mean() + (value + 1).square().mean()
                adam.zero_grad()
                loss.backward()
                adam.step()
                if device == "mps":
                    torch.mps.synchronize()

            cases["forward", device, n] = forward
            cases["train step", device, n] = step

    for case in cases.values():
        case()
    took = {key: [] for key in cases}
    cpu = dict.fromkeys(cases, 0.0)
    for _ in range(args.rounds):
        for key, case in cases.items():
            wall, used, calls = time.perf_counter(), time.process_time(), 0
            while calls < 3 or time.perf_counter() - wall < 0.2:
                case()
                calls += 1
            elapsed = time.perf_counter() - wall
            took[key].append(elapsed / calls)
            cpu[key] += (time.process_time() - used) / elapsed / args.rounds

    print(f"torch {torch.__version__}, threads {args.threads}, {args.rounds} rounds, "
          f"load {', '.join(f'{x:.1f}' for x in os.getloadavg())}")  # fmt: skip
    print(f"{'part':<11}{'device':<7}{'rows':>6}{'ms':>9}{'rows/s':>10}  {'rows/s range':<19}{'cpu/wall':>8}")
    for key, seconds in took.items():
        part, device, n = key
        median = float(np.median(seconds))
        span = f"{n / max(seconds):,.0f}..{n / min(seconds):,.0f}"
        print(f"{part:<11}{device:<7}{n:>6}{median * 1e3:>9.2f}{n / median:>10,.0f}  {span:<19}{cpu[key]:>8.2f}")
    print("parameters", sum(p.numel() for p in PolicyValueNet().parameters()))


if __name__ == "__main__":
    main()
