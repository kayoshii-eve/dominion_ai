"""Which implementation of the Transformer body the self-play network should stand on:
docs/research/transformer-implementation.md.

The network is ``dominion.selfplay.net.EntityTransformer``; a variant replaces its body and nothing
else, or changes how a call is run. All variants get the same weights and the same random tokens.
One group is (size, tokens, rows, mode, set): its variants are called in turn, round after round, so
that the load of the machine falls on all alike, and a variant's time is compared with ``ours`` of
the same group. One invocation stops after ``--limit`` seconds and appends to ``--out``; run it again
for the groups that are left.

    python bench/transformer_implementation.py --out rows.jsonl
    python bench/transformer_implementation.py --table rows.jsonl
    python bench/transformer_implementation.py --check
    python bench/transformer_implementation.py --ops
    python bench/transformer_implementation.py --profile --warmup 3 --repeats 7
    python bench/transformer_implementation.py --compile-cost
    python bench/transformer_implementation.py --quick
"""

import argparse
import contextlib
import json
import os
import statistics
import sys
import time

import numpy as np
import torch
import torch.nn.functional as F
from torch import nn

import dominion
from dominion import FIRST_CARD
from dominion.selfplay import effects, kingdoms, net
from dominion.selfplay.tokens import (
    CARD_NUMBERS, EFFECT_NUMBERS, GLOBALS, NO_CARD, PLAYER_NUMBERS, TURN_NUMBERS, Tokens,
)

CARDS = np.array([dominion.card_number(c) for c in (*kingdoms.BASE, *kingdoms.BASICS)])
ACTIONS = 16
SETS = {
    # Claim the same function as ours.
    "same": ("ours", "encoder", "sdpa_math", "sdpa_efficient", "no_mask", "compile", "compile_step"),
    # Change the function, the precision or the optimizer's kernel.
    "other": ("ours", "rmsnorm", "relu", "silu", "f16", "bf16", "foreach", "fused", "fused_f16"),
}
STEP_ONLY = ("foreach", "fused", "compile_step")
GROUPS = [
    (size, tokens, rows, mode, name)
    for size in ("xs", "m")
    for tokens in (21, 40)
    for rows, mode in ((1024, "forward"), (256, "forward"), (1024, "step"))
    for name in SETS
]


class Encoder(nn.Module):
    """``torch.nn.TransformerEncoder`` as the body, holding the weights of ``blocks``."""

    def __init__(self, config: net.NetConfig, blocks: nn.ModuleList):
        super().__init__()
        layer = nn.TransformerEncoderLayer(
            config.width, config.heads, config.feed, dropout=0.0, activation="gelu", batch_first=True, norm_first=True
        )
        self.encoder = nn.TransformerEncoder(layer, config.layers, enable_nested_tensor=False)
        with torch.no_grad():
            for ours, theirs in zip(blocks, self.encoder.layers):
                for a, b in zip(block_params(ours), encoder_params(theirs)):
                    b.copy_(a)

    def forward(self, x: torch.Tensor, seen: torch.Tensor) -> torch.Tensor:
        return self.encoder(x, src_key_padding_mask=~seen)


class NoMask(net.Block):
    """Ours with no ``attn_mask``: the same function only where every token is present."""

    def forward(self, x: torch.Tensor, seen: torch.Tensor) -> torch.Tensor:
        q, k, v = self.project(self.norm(x)).unflatten(-1, (3, self.heads, -1)).permute(2, 0, 3, 1, 4)
        x = x + self.out(F.scaled_dot_product_attention(q, k, v).transpose(1, 2).flatten(2))
        return x + self.feed(x)


def block_params(b: net.Block) -> list[torch.Tensor]:
    modules = (b.project, b.out, b.norm, b.feed[0], b.feed[1][0], b.feed[1][2])
    return [p for m in modules for p in (m.weight, m.bias)]


def encoder_params(layer: nn.TransformerEncoderLayer) -> list[torch.Tensor]:
    a = layer.self_attn
    out = [a.in_proj_weight, a.in_proj_bias, a.out_proj.weight, a.out_proj.bias]
    return out + [p for m in (layer.norm1, layer.norm2, layer.linear1, layer.linear2) for p in (m.weight, m.bias)]


def body_params(model: net.EntityTransformer) -> list[torch.Tensor]:
    first = model.blocks[0]
    if isinstance(first, Encoder):
        return [p for layer in first.encoder.layers for p in encoder_params(layer)]
    return [p for b in model.blocks for p in block_params(b)]


def batch(rows: int, tokens: int) -> Tokens:
    """Random tokens. At 21 every token is present; at 40 a row has 21 to 40 of them."""
    g = torch.Generator().manual_seed(rows * 100 + tokens)
    k = tokens - GLOBALS

    def rand(high: int, size: tuple) -> torch.Tensor:
        return torch.randint(high, size, generator=g)

    kinds = torch.full((rows,), k) if tokens == 21 else 17 + rand(k - 16, (rows,))
    kinds[0] = k
    present = torch.arange(k)[None] < kinds[:, None]
    card = torch.where(present, torch.from_numpy(CARDS)[rand(len(CARDS), (rows, k))], NO_CARD)
    numbers = 0.3 * torch.rand(rows, k, len(CARD_NUMBERS), generator=g) * present[:, :, None]
    legal = torch.arange(ACTIONS)[None] < 2 + rand(ACTIONS - 1, (rows, 1))
    action = torch.where(legal, rand(FIRST_CARD + len(CARDS), (rows, ACTIONS)), -1)
    target = (torch.rand(rows, ACTIONS, generator=g) * (GLOBALS + kinds[:, None])).long()
    none, empty = torch.zeros(rows, dtype=torch.int64), torch.zeros(rows, 0, dtype=torch.int64)
    return Tokens(
        card, numbers, present,
        torch.rand(rows, 2, len(PLAYER_NUMBERS), generator=g),
        torch.rand(rows, len(TURN_NUMBERS), generator=g),
        rand(3, (rows,)), card[:, 0].clone(), rand(4, (rows,)), none, action, target,
        empty, empty, empty, empty, empty, torch.zeros(rows, 0, len(EFFECT_NUMBERS)), none,
    )  # fmt: skip


class Variant:
    def __init__(self, name: str, size: str, device: str, training: bool):
        torch.manual_seed(0)
        config = net.SIZES[size]
        model = net.EntityTransformer(config, CARDS, effects.rows(CARDS))
        with torch.no_grad():
            # Untrained heads are near 0; larger ones let a wrong body show in the outputs.
            for last in (model.score[-1], model.outcome[-1]):
                nn.init.normal_(last.weight, std=0.5)
        if name == "encoder":
            model.blocks = nn.ModuleList([Encoder(config, model.blocks)])
        elif name == "no_mask":
            for b in model.blocks:
                b.__class__ = NoMask
        elif name == "rmsnorm":
            for b in model.blocks:
                b.norm, b.feed[0] = nn.RMSNorm(config.width), nn.RMSNorm(config.width)
            model.norm = nn.RMSNorm(config.width)
        elif name in ("relu", "silu"):
            for b in model.blocks:
                b.feed[1][1] = nn.ReLU() if name == "relu" else nn.SiLU()
        self.name, self.device, self.training = name, device, training
        self.model = model.to(device).train(training)
        self.dtype = torch.float16 if name in ("f16", "fused_f16") else torch.bfloat16 if name == "bf16" else None
        self.run = torch.compile(self.model) if name in ("compile", "compile_step") else self.model
        backend = {"sdpa_math": "MATH", "sdpa_efficient": "EFFICIENT_ATTENTION"}.get(name)
        self.backend = backend and getattr(torch.nn.attention.SDPBackend, backend)
        if training:
            kernel = {"foreach": {"foreach": True}, "fused": {"fused": True}, "fused_f16": {"fused": True}}
            self.optimizer = torch.optim.AdamW(self.model.parameters(), lr=1e-4, **kernel.get(name, {}))
            self.apply = self.optimizer.step
            if name == "compile_step":
                self.apply = torch.compile(lambda: self.optimizer.step())

    @contextlib.contextmanager
    def context(self):
        precision = torch.autocast(self.device, dtype=self.dtype) if self.dtype else contextlib.nullcontext()
        backend = torch.nn.attention.sdpa_kernel(self.backend) if self.backend else contextlib.nullcontext()
        with precision, backend:
            yield

    def forward(self, data: Tokens) -> list[torch.Tensor]:
        """The policy's log-probabilities (0 past the last action), result logits and margin."""
        with torch.no_grad(), self.context():
            out = self.run(Tokens(*(t.to(self.device) for t in data)))
        return [out.policy.float().cpu().nan_to_num(neginf=0), out.result.float().cpu(), out.margin.float().cpu()]

    def step(self, data: Tokens) -> float:
        self.optimizer.zero_grad()
        with self.context():
            t = Tokens(*(x.to(self.device) for x in data))
            out = self.run(t)
            loss = -out.policy[:, 0].mean() + F.cross_entropy(out.result, t.step % 3) + (out.margin - 1).square().mean()
        loss.backward()
        self.apply()
        return loss.detach().cpu().item()


def synchronize(device: str) -> None:
    if device == "mps":
        torch.mps.synchronize()


def interleaved(calls: dict, device: str, warmup: int, repeats: int, seconds: float) -> dict:
    """Each round calls every entry once, in an order that rotates. A call that raises is dropped and
    its message kept. After ``warmup`` rounds, up to ``repeats`` are timed, 7 at least."""
    names, took, failed = list(calls), {n: [] for n in calls}, {}
    started = time.perf_counter()
    for i in range(warmup + repeats):
        shift = i % len(names)
        for name in names[shift:] + names[:shift]:
            if name in failed:
                continue
            synchronize(device)
            wall, cpu = time.perf_counter(), time.process_time()
            try:
                calls[name]()
            except Exception as error:  # reported in the row, never dropped silently
                failed[name] = f"{type(error).__name__}: {str(error).splitlines()[0][:200]}"
                continue
            synchronize(device)
            if i >= warmup:
                took[name].append((time.perf_counter() - wall, time.process_time() - cpu))
        if i - warmup >= 6 and time.perf_counter() - started > seconds:
            break
    out = {}
    for name in names:
        if name in failed:
            out[name] = {"failed": failed[name]}
            continue
        walls = [w for w, _ in took[name]]
        out[name] = {
            "seconds": statistics.median(walls),
            "low": min(walls),
            "high": max(walls),
            "repeats": len(walls),
            "cpu": statistics.median(c for _, c in took[name]),
        }
    return out


def measure(group: tuple, device: str, warmup: int, repeats: int) -> list[dict]:
    size, tokens, rows, mode, which = group
    from torch._dynamo.utils import counters

    torch._dynamo.reset()
    data = batch(rows, tokens)
    names = [n for n in SETS[which] if (mode == "step" or n not in STEP_ONLY) and (tokens == 21 or n != "no_mask")]
    variants = {n: Variant(n, size, device, mode == "step") for n in names}
    calls = {n: (lambda v=v: v.step(data) if mode == "step" else v.forward(data)) for n, v in variants.items()}
    graphs = counters["stats"]["unique_graphs"]
    results = interleaved(calls, device, warmup, repeats, 30.0)
    compiled = counters["stats"]["unique_graphs"] - graphs
    if any(n.startswith("compile") for n in names) and not compiled:
        raise RuntimeError(f"{group}: nothing was compiled")
    keys = {"size": size, "tokens": tokens, "batch": rows, "mode": mode, "set": which, "device": device}
    extra = {"graphs": compiled, "load": round(os.getloadavg()[0], 1), "at": time.strftime("%H:%M")}
    return [keys | {"variant": n} | r | extra for n, r in results.items()]


def check(device: str) -> None:
    """Every variant against ours from the same weights: the outputs of one batch, the gradient of one
    backward pass, and how far the weights moved in three steps. ``ours`` again is the floor."""
    print(f"check on {device}, 64 rows, 40 tokens with padding (no_mask: 21 tokens, all present)")
    print("| size | variant | policy | result | margin | loss | gradient, relative | 3-step update, relative |")
    for size in ("xs", "m"):
        for tokens, names in ((40, ("ours", *SETS["same"], *SETS["other"][4:])), (21, ("ours", "ours", "no_mask"))):
            data = batch(64, tokens)
            reference = None
            for name in (n for n in names if n != "no_mask" or tokens == 21):
                try:
                    v = Variant(name, size, device, False)
                    out = v.forward(data)
                    v = Variant(name, size, device, True)
                    start = flat(v)
                    loss = v.step(data)
                    grads = flat(v, grad=True)
                    for _ in range(2):
                        v.step(data)
                    update = flat(v) - start
                except Exception as error:
                    print(f"| {size} {tokens} | {name} | failed: {str(error).splitlines()[0][:160]} |")
                    continue
                if reference is None:
                    reference = out, loss, grads, update
                    continue
                gaps = [(a - b).abs().max().item() for a, b in zip(out, reference[0])]
                grad = (grads - reference[2]).abs().max().item() / reference[2].abs().max().item()
                moved = (update - reference[3]).norm().item() / reference[3].norm().item()
                print(
                    f"| {size} {tokens} | {name} | " + " | ".join(f"{g:.1e}" for g in gaps)
                    + f" | {abs(loss - reference[1]):.1e} | {grad:.1e} | {moved:.1e} |"
                )  # fmt: skip


def flat(v: Variant, grad: bool = False) -> torch.Tensor:
    """Every weight (or its gradient) in one vector, in the same order for both bodies."""
    shared = [p for n, p in v.model.named_parameters() if not n.startswith("blocks.")]
    return torch.cat([(p.grad if grad else p.detach()).float().cpu().flatten() for p in body_params(v.model) + shared])


def ops(device: str) -> None:
    """The attention operators each variant really runs: a forced backend or a fast path that changes
    nothing shows here."""
    data = batch(64, 40)
    for where in (device, "cpu"):
        for name in ("ours", "sdpa_math", "sdpa_efficient", "encoder"):
            for training in (False, True):
                try:
                    v = Variant(name, "xs", where, training)
                    with torch.profiler.profile(activities=[torch.profiler.ProfilerActivity.CPU]) as p:
                        v.step(data) if training else v.forward(data)
                except Exception as error:
                    print(where, name, "step" if training else "forward", "failed:", str(error).splitlines()[0][:200])
                    continue
                marks = ("scaled_dot_product", "fused_attention", "transformer_encoder_layer_fwd")
                found = sorted({f"{e.key} x{e.count}" for e in p.key_averages() if any(m in e.key for m in marks)})
                print(where, name, "step" if training else "forward", found)


def profile(device: str, warmup: int, repeats: int) -> None:
    """The parts of one step of ours, each timed alone (forward and backward) at the step's shapes."""
    for size, tokens in (("xs", 21), ("m", 40)):
        config = net.SIZES[size]
        width, heads, rows = config.width, config.heads, 1024
        data = batch(rows, tokens)
        seen = F.pad(data.present, (GLOBALS, 0), value=True).to(device)
        x = torch.randn(rows, tokens, width, device=device)
        whole = Variant("ours", size, device, True)
        outside = Variant("ours", size, device, True)
        outside.model.blocks = nn.ModuleList()
        blocks = whole.model.blocks

        def backward(y: torch.Tensor) -> None:
            y.sum().backward()

        def projections() -> None:
            y = x.clone().requires_grad_()
            for b in blocks:
                y = y + b.out(b.project(y)[..., :width])
            backward(y)

        def attention() -> None:
            y = x.clone().requires_grad_().view(rows, tokens, heads, -1).transpose(1, 2)
            for _ in blocks:
                y = y + F.scaled_dot_product_attention(y, y, y, attn_mask=seen[:, None, None])
            backward(y)

        def feed() -> None:
            y = x.clone().requires_grad_()
            for b in blocks:
                y = y + b.feed[1](y)
            backward(y)

        def norms() -> None:
            y = x.clone().requires_grad_()
            for b in blocks:
                y = b.feed[0](b.norm(y))
            backward(whole.model.norm(y))

        def optimizer() -> None:
            whole.optimizer.step()

        def moving() -> None:
            [t.to(device) for t in data]
            torch.ones((), device=device).cpu().item()

        whole.step(data)
        calls = {
            "whole step": lambda: whole.step(data),
            "attention: q k v and output projections": projections,
            "attention: scaled_dot_product_attention": attention,
            "feed-forward": feed,
            "layer norms": norms,
            "inputs, heads, loss (step without blocks, its optimizer included)": lambda: outside.step(data),
            "AdamW on all weights (default kernel)": optimizer,
            "moving the batch to the device": moving,
        }
        results = interleaved(calls, device, warmup, repeats, 20.0)
        total = results["whole step"]["seconds"]
        print(f"\n{size}, {tokens} tokens, {rows} rows, {device}, {time.strftime('%H:%M')}")
        print("| part | ms | of the whole step | CPU ms |")
        for name, r in results.items():
            if "failed" in r:
                print(f"| {name} | failed: {r['failed']} |")
                continue
            print(f"| {name} | {1e3 * r['seconds']:.1f} | {r['seconds'] / total:.0%} | {1e3 * r['cpu']:.1f} |")


def compile_cost(device: str) -> None:
    """Seconds of single calls of the compiled network: the first, the second, and the first two at a
    row count not seen before."""
    print("| size | mode | 1,024 rows, first | again | 768 rows, first | 512 rows, first |")
    for size in ("xs", "m"):
        for mode in ("forward", "step"):
            torch._dynamo.reset()
            v = Variant("compile_step", size, device, mode == "step")
            took = []
            for rows in (1024, 1024, 768, 512):
                data = batch(rows, 21)
                synchronize(device)
                started = time.perf_counter()
                v.step(data) if mode == "step" else v.forward(data)
                synchronize(device)
                took.append(time.perf_counter() - started)
            print(f"| {size} | {mode} | " + " | ".join(f"{t:.2f}" for t in took) + " |")


def table(paths: list[str]) -> None:
    """Rows a second of ours and each variant's ratio to ours of the same group, one column a run."""
    runs = [{key(r): r for r in map(json.loads, open(path))} for path in paths]
    print("| size | tokens | rows | mode | variant | ours rows/s | times ours, one value a run | CPU/wall |")
    printed = set()
    for case, r in runs[0].items():
        size, tokens, rows, mode, which, variant = case
        ratios = []
        for run in runs:
            x, ours = run.get(case), run.get((size, tokens, rows, mode, which, "ours"))
            ratios.append("-" if x is None else "failed" if "failed" in x else f"{ours['seconds'] / x['seconds']:.2f}")
        base = runs[0][(size, tokens, rows, mode, which, "ours")]
        note = f"failed: {r['failed']}" if "failed" in r else f"{r['cpu'] / r['seconds']:.2f}"
        if variant != "ours" or case[:4] not in printed:
            speed = f"{rows / base['seconds']:,.0f}"
            print(f"| {size} | {tokens} | {rows} | {mode} | {variant} | {speed} | {' / '.join(ratios)} | {note} |")
        printed.add(case[:4])
    print("\n| variant | forward, least to most | step, least to most |\n|---|--:|--:|")
    spans: dict = {}
    for run in runs:
        for case, x in run.items():
            size, tokens, rows, mode, which, variant = case
            if variant != "ours" and "failed" not in x:
                ratio = run[(size, tokens, rows, mode, which, "ours")]["seconds"] / x["seconds"]
                spans.setdefault((variant, mode), []).append(ratio)
    for variant in dict.fromkeys(v for v, _ in spans):
        cells = [spans.get((variant, mode)) for mode in ("forward", "step")]
        print(f"| {variant} | " + " | ".join(f"{min(c):.2f} - {max(c):.2f}" if c else "" for c in cells) + " |")


def key(r: dict) -> tuple:
    return tuple(r[k] for k in ("size", "tokens", "batch", "mode", "set", "variant"))


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--device", default="mps", choices=["cpu", "mps", "cuda"])
    parser.add_argument("--warmup", type=int, default=3)
    parser.add_argument("--repeats", type=int, default=9)
    parser.add_argument("--limit", type=float, default=30.0, help="no group starts after this many seconds")
    parser.add_argument("--out")
    parser.add_argument("--table", nargs="+", help="print the table of these result files, one a run")
    parser.add_argument("--check", action="store_true")
    parser.add_argument("--ops", action="store_true")
    parser.add_argument("--profile", action="store_true")
    parser.add_argument("--compile-cost", action="store_true")
    parser.add_argument("--quick", action="store_true", help="one small group, to show that the script runs")
    args = parser.parse_args()
    if args.table:
        table(args.table)
    elif args.check:
        check(args.device)
    elif args.ops:
        ops(args.device)
    elif args.profile:
        profile(args.device, args.warmup, args.repeats)
    elif args.compile_cost:
        compile_cost(args.device)
    else:
        groups = [("xs", 21, 64, "step", "same"), ("xs", 21, 64, "step", "other")] if args.quick else GROUPS
        done = set()
        if args.out and os.path.exists(args.out):
            done = {key(r)[:5] for r in map(json.loads, open(args.out))}
        left = [g for g in groups if g not in done]
        started = time.perf_counter()
        for group in left:
            if time.perf_counter() - started > args.limit:
                break
            rows = measure(group, args.device, args.warmup, args.repeats)
            for row in rows:
                print(json.dumps(row), file=open(args.out, "a") if args.out else sys.stdout, flush=True)
            done.add(group)
            print(group, f"{time.perf_counter() - started:.0f} s", file=sys.stderr)
        print(f"groups left: {sum(g not in done for g in groups)}, torch {torch.__version__}", file=sys.stderr)
    return 0


if __name__ == "__main__":
    sys.exit(main())
