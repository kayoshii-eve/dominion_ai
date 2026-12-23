"""Rows per second of a pre-norm Transformer encoder over card tokens:
docs/research/transformer-speed.md.

A forward pass without gradient and one learner step (forward, a policy and value loss,
backward, AdamW) on random rows. The time includes moving the batch to the device and the
outputs (the loss, for a step) back. Each case leaves out its first calls and reports the
median of the rest. One invocation stops after ``--limit`` seconds and appends to ``--out``;
run it again for the cases that are left. It needs torch only.

    python bench/transformer_speed.py --device cpu --threads 1 --out rows.jsonl
    python bench/transformer_speed.py --device mps --dtype float16 --out rows.jsonl
    python bench/transformer_speed.py --table rows.jsonl
    python bench/transformer_speed.py --quick
"""

import argparse
import contextlib
import json
import os
import sys
import time

parser = argparse.ArgumentParser()
parser.add_argument("--device", default="cpu", choices=["cpu", "mps"])
parser.add_argument("--dtype", default="float32", choices=["float32", "float16", "bfloat16"])
parser.add_argument("--threads", type=int, default=1)
parser.add_argument("--nets", default="0.5M,1M,4M,6.3M")
parser.add_argument("--tokens", default="24,40")
parser.add_argument("--batches", default="64,256,1024,4096")
parser.add_argument("--modes", default="forward,step")
parser.add_argument("--compile", action="store_true")
parser.add_argument("--repeats", type=int, default=7)
parser.add_argument("--warmup", type=int, default=2)
parser.add_argument("--limit", type=float, default=45.0, help="seconds of one invocation")
parser.add_argument("--case-limit", type=float, default=20.0, help="a case predicted to take longer is skipped")
parser.add_argument("--out")
parser.add_argument("--table", nargs="+", help="print the tables of these result files and stop")
parser.add_argument("--quick", action="store_true", help="the smallest case only, to show that the script runs")
args = parser.parse_args()
# Before PyTorch is imported: Accelerate and OpenMP read these once.
for var in ("VECLIB_MAXIMUM_THREADS", "OPENBLAS_NUM_THREADS", "OMP_NUM_THREADS"):
    os.environ[var] = str(args.threads)

import torch  # noqa: E402
import torch.nn.functional as F  # noqa: E402
from torch import nn  # noqa: E402

VOCABULARY, NUMBERS, CANDIDATES = 2650, 32, 32
# name: (layers, width, heads, feed-forward). The last one has the encoder of arXiv 2611.12088.
NETS = {"0.5M": (5, 64, 4, 256), "1M": (2, 128, 4, 512), "4M": (3, 256, 8, 1024), "6.3M": (6, 256, 8, 1024)}


class Block(nn.Module):
    def __init__(self, width: int, heads: int, feed: int):
        super().__init__()
        self.heads = heads
        self.norm1, self.norm2 = nn.LayerNorm(width), nn.LayerNorm(width)
        self.qkv, self.out = nn.Linear(width, 3 * width), nn.Linear(width, width)
        self.feed = nn.Sequential(nn.Linear(width, feed), nn.GELU(), nn.Linear(feed, width))

    def forward(self, x):
        rows, tokens, width = x.shape
        q, k, v = self.qkv(self.norm1(x)).view(rows, tokens, 3, self.heads, width // self.heads).permute(2, 0, 3, 1, 4)
        x = x + self.out(F.scaled_dot_product_attention(q, k, v).transpose(1, 2).reshape(rows, tokens, width))
        return x + self.feed(self.norm2(x))


def head(inputs: int, hidden: int) -> nn.Module:
    return nn.Sequential(nn.Linear(inputs, hidden), nn.GELU(), nn.Linear(hidden, hidden), nn.GELU(), nn.Linear(hidden, 1))


class Net(nn.Module):
    def __init__(self, layers: int, width: int, heads: int, feed: int):
        super().__init__()
        self.card = nn.Embedding(VOCABULARY, width)
        self.numbers = nn.Linear(NUMBERS, width)
        self.blocks = nn.ModuleList([Block(width, heads, feed) for _ in range(layers)])
        self.norm = nn.LayerNorm(width)
        self.policy = head(2 * width, 2 * width)
        self.value = head(width, 2 * width)

    def forward(self, card, numbers, points, legal):
        x = self.card(card) + self.numbers(numbers)
        for block in self.blocks:
            x = block(x)
        x = self.norm(x)
        pooled = x.mean(1)
        chosen = x.gather(1, points[:, :, None].expand(-1, -1, x.shape[2]))
        scores = self.policy(torch.cat([chosen, pooled[:, None].expand_as(chosen)], 2))[:, :, 0]
        return scores.float().masked_fill(~legal, -1e9).log_softmax(1), self.value(pooled)[:, 0].float()


def weights(name: str) -> int:
    with torch.device("meta"):
        return sum(p.numel() for p in Net(*NETS[name]).parameters())


def batch(rows: int, tokens: int) -> list[torch.Tensor]:
    g = torch.Generator().manual_seed(rows * 100 + tokens)
    count = torch.randint(2, CANDIDATES + 1, (rows, 1), generator=g)
    legal = torch.arange(CANDIDATES)[None] < count
    return [
        torch.randint(VOCABULARY, (rows, tokens), generator=g),
        torch.rand(rows, tokens, NUMBERS, generator=g),
        torch.randint(tokens, (rows, CANDIDATES), generator=g),
        legal,
    ]


def chunk_rows(name: str, rows: int, tokens: int, mode: str) -> int:
    """A step too large for the machine's memory is taken in parts of 1,024 rows, one AdamW after all."""
    layers, width, heads, feed = NETS[name]
    estimate = rows * tokens * layers * (2 * feed + 8 * width + heads * tokens) * 4
    return 1024 if mode == "step" and estimate > 5e9 else rows


def measure(name: str, tokens: int, rows: int, mode: str) -> dict:
    device = args.device
    sync = torch.mps.synchronize if device == "mps" else (lambda: None)
    dtype = getattr(torch, args.dtype)

    def precision():
        return contextlib.nullcontext() if dtype is torch.float32 else torch.autocast(device, dtype=dtype)

    torch.manual_seed(0)
    model = Net(*NETS[name]).to(device)
    run, graphs = model, 0
    if args.compile:
        from torch._dynamo.utils import counters

        # Past its default of 8 recompilations PyTorch runs the module uncompiled and only warns.
        torch._dynamo.config.recompile_limit = 1000
        torch._dynamo.reset()  # no graph of an earlier case is reused, so each case shows that it compiled
        run, graphs = torch.compile(model), counters["stats"]["unique_graphs"]
    optimizer = torch.optim.AdamW(model.parameters(), lr=1e-4)
    data = batch(rows, tokens)
    chunk = chunk_rows(name, rows, tokens, mode)
    seen = {}

    def forward():
        with torch.no_grad(), precision():
            policy, value = run(*[t.to(device) for t in data])
        seen["out"] = policy.cpu().exp().sum(1).mean().item() + 0 * value.cpu().sum().item()

    def step():
        optimizer.zero_grad()
        total = 0
        for start in range(0, rows, chunk):
            part = [t[start : start + chunk].to(device) for t in data]
            with precision():
                policy, value = run(*part)
                loss = (-policy[:, 0].mean() + (value + 1).square().mean()) * (len(part[0]) / rows)
            loss.backward()
            total = total + loss.detach()
        optimizer.step()
        seen["out"] = total.cpu().item()

    call = forward if mode == "forward" else step
    took, started, used = [], time.perf_counter(), 0.0
    for i in range(args.warmup + args.repeats):
        sync()
        wall, cpu = time.perf_counter(), time.process_time()
        call()
        sync()
        if i >= args.warmup:
            took.append(time.perf_counter() - wall)
            used += time.process_time() - cpu
        if len(took) >= 3 and time.perf_counter() - started > args.case_limit / 2:
            break
    if not torch.isfinite(torch.tensor(seen["out"])):
        raise RuntimeError(f"{name} {tokens} {rows} {mode}: output {seen['out']}")
    if mode == "forward" and abs(seen["out"] - 1) > 0.01:
        raise RuntimeError(f"the policy of {name} sums to {seen['out']}")
    if args.compile and counters["stats"]["unique_graphs"] == graphs:
        raise RuntimeError(f"{name} {tokens} {rows} {mode}: nothing was compiled")
    median = sorted(took)[len(took) // 2]
    return {
        "seconds": median,
        "rows_per_second": rows / median,
        "low": rows / max(took),
        "high": rows / min(took),
        "repeats": len(took),
        "cpu_per_wall": used / sum(took),
        "chunk": chunk,
    }


def table(paths: list[str]) -> None:
    results = [json.loads(line) for path in paths for line in open(path)]
    columns = []
    for r in results:
        column = (r["device"], r["threads"], r["dtype"], r["compile"])
        if column not in columns:
            columns.append(column)
    heads = [f"{d}{f' {t}' if d == 'cpu' else ''} {p.replace('float', 'f')}{' compile' if c else ''}" for d, t, p, c in columns]
    cell = {(r["mode"], r["net"], r["tokens"], r["batch"], (r["device"], r["threads"], r["dtype"], r["compile"])): r for r in results}
    for mode in ("forward", "step"):
        print(f"\n{mode}: rows/s\n")
        print("| net | tokens | batch | " + " | ".join(heads) + " |")
        print("|---|--:|--:|" + "--:|" * len(columns))
        for name in NETS:
            for tokens in (24, 40):
                for rows in (64, 256, 1024, 4096):
                    found = [cell.get((mode, name, tokens, rows, c)) for c in columns]
                    if any(found):
                        text = ["" if r is None else "-" if "skipped" in r else f"{r['rows_per_second']:,.0f}" + ("†" if r["chunk"] < rows else "") for r in found]
                        print(f"| {name} | {tokens} | {rows:,} | " + " | ".join(text) + " |")


    print("\nestimate: hours for N million decisions, N/forward + 2N/step at batches of 1,024\n")
    print("| net | tokens | device | 10 | 100 | 1,000 |\n|---|--:|---|--:|--:|--:|")
    for name in NETS:
        for tokens in (24, 40):
            for label, c in zip(heads, columns):
                f, s = (cell.get((mode, name, tokens, 1024, c), {}) for mode in ("forward", "step"))
                if "seconds" in f and "seconds" in s:
                    hours = [n * (1 / f["rows_per_second"] + 2 / s["rows_per_second"]) / 3600 for n in (1e7, 1e8, 1e9)]
                    print(f"| {name} | {tokens} | {label} | " + " | ".join(f"{h:,.1f}" for h in hours) + " |")


def main() -> int:
    if args.table:
        table(args.table)
        return 0
    if args.quick:
        args.nets, args.tokens, args.batches, args.repeats, args.warmup = "0.5M", "24", "64", 3, 1
    torch.set_num_threads(args.threads)
    key_of = lambda r: (r["net"], r["tokens"], r["batch"], r["mode"], r["device"], r["threads"], r["dtype"], r["compile"])
    done = {}
    if args.out and os.path.exists(args.out):
        done = {key_of(r): r for r in map(json.loads, open(args.out))}
    started = time.perf_counter()
    for name in args.nets.split(","):
        for tokens in map(int, args.tokens.split(",")):
            for mode in args.modes.split(","):
                for rows in map(int, args.batches.split(",")):
                    case = {"net": name, "tokens": tokens, "batch": rows, "mode": mode, "device": args.device,
                            "threads": args.threads, "dtype": args.dtype, "compile": args.compile}  # fmt: skip
                    if key_of(case) in done:
                        continue
                    smaller = [r for k, r in done.items() if k[:2] == (name, tokens) and k[3:] == key_of(case)[3:] and k[2] < rows]
                    predicted = 0.0
                    if smaller:
                        last = max(smaller, key=lambda r: r["batch"])
                        predicted = float("inf") if "skipped" in last else last["seconds"] * rows / last["batch"] * (args.warmup + 3)
                    if predicted > args.case_limit:
                        case["skipped"] = "too slow"
                    elif time.perf_counter() - started + predicted > args.limit:
                        print("cases are left: run again", file=sys.stderr)
                        return 0
                    else:
                        case |= measure(name, tokens, rows, mode)
                        if args.device == "mps":
                            torch.mps.empty_cache()
                    case |= {"weights": weights(name), "load": os.getloadavg()[0], "at": time.strftime("%H:%M")}
                    done[key_of(case)] = case
                    line = json.dumps(case)
                    print(line, flush=True)
                    if args.out:
                        with open(args.out, "a") as f:
                            f.write(line + "\n")
    print(f"done, torch {torch.__version__}", file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main())
