# Computational Life in Rust

**Watch self-replicators ("life") emerge from a soup of random programs.**

[![ci](https://github.com/dariocazzani/local-computational-life/actions/workflows/ci.yml/badge.svg)](https://github.com/dariocazzani/local-computational-life/actions/workflows/ci.yml)
[![tag](https://img.shields.io/github/v/tag/dariocazzani/local-computational-life)](https://github.com/dariocazzani/local-computational-life/tags)
[![license](https://img.shields.io/badge/license-Apache--2.0-blue)](LICENSE)
[![paper](https://img.shields.io/badge/paper-arXiv%3A2406.19108-b31b1b)](https://arxiv.org/abs/2406.19108)
[![demo](https://img.shields.io/badge/demo-live%20in%20browser-2ea44f)](https://dariocazzani.github.io/local-computational-life/)

> **Try it:** <https://dariocazzani.github.io/local-computational-life/> — the
> soup runs in your browser (WASM), no install. Press **Start**.

A faithful Rust replication of *"Computational Life: How Well-formed,
Self-replicating Programs Emerge from Simple Interaction"* (Agüera y Arcas,
Alakuijala, Evans, Laurie, Mordvintsev, Niklasson, Randazzo, Versari —
arXiv 2406.19108), plus a dashboard that makes the emergence visible to
someone who has never read the paper.

## What you are looking at

A *soup*: tens of thousands of tiny programs (64 characters each) with no
goals and no fitness. Every epoch, random pairs meet, run each other's code on
a shared 128-byte tape, and overwrite each other. Mostly nothing happens. But
occasionally a program accidentally learns to copy itself — and then it
spreads like an epidemic: the soup's complexity jumps, genetic diversity
collapses, and the field becomes striped with clones of one genome.

That transition is the paper's central claim, and this repo lets you watch it:

- **Live mode** — a primordial soup, epochs ticking, complexity/diversity
  vitals at the bottom, a close-up and the dominant genome on the right.
- **Spatial mode** (§2.2) — the same soup on a toroidal grid, where programs
  only interact with their neighbours; replicate the paper's Fig. 8 waves and
  colour the grid by genome family to watch lineages compete for space.
- **Replay** (native app) — scrub a recorded run epoch by epoch.

## The paper in one page

- **Substrate (BFF)**: a 128-byte tape holding two 64-byte programs, one read
  head and one write head each. Ten operations (`[ ] + - . , < > { }`) plus
  nops; execution runs up to 2¹³ steps or until a malformed instruction.
- **Interaction**: every epoch, random pairs `(P, N)` apply
  `split(exec(P N)) → P′ + N′`. No selection — only contact.
- **Chemistry**: each interacting byte mutates with probability
  `p = 1/(256·16) ≈ 2.44·10⁻⁴` (set it to 0 for the paper's no-mutation
  ablation; the dashboard has a one-click button).
- **Complexity**: `H = H₀ − brotli_bpb`, the gap between byte entropy and
  compressed size. Pre-life sits near 0; a replicator takeover jumps to 5–6.
- **Spatial variant (§2.2)**: a 240×135 toroidal grid, interaction only
  within `|dx| ≤ 2, |dy| ≤ 2`. Infection spreads at ~√n epochs, so waves
  cross the grid visibly instead of appearing everywhere at once.
- **Counterexample substrate**: the paper also shows that other
  self-modifying substrates (rSUBLEQ4) *do not* need to reach the same
  transition; this repo ports that backend too (`--backend subleq`).

## Results on this machine

| Experiment | Regime | Outcome |
|---|---|---|
| 0-D soup, 131 072 tapes | 24 seeds × 16 384 epochs | **7/24 (29%)** sustained life; transitions at epochs 2 304–2 496 |
| Spatial torus, 32 400 tapes | 6 seeds × 65 536 epochs | **3/6 (50%)** sustained life (epochs 8 192 / 25 088 / 59 392) |
| Throughput | 18 cores, Apple Silicon | ~550 MOps/s (0-D, rayon); ~45 MOps/s (spatial, single-threaded by design) |

Sustained life = the final interval's `higher_entropy > 1.0` (transient
cascades don't count). Reproduce:

```sh
target/release/bff sweep  --runs 24 --epochs 16384 --num 131072 --interval 64 --out data/sweep.csv
target/release/bff spatial --seed 0 --epochs 65536 --interval 512 --trace --out data/spatial.jsonl
```

## Fidelity, verified — not just claimed

The engine is a faithful port of the official reference
[`paradigms-of-intelligence/cubff`](https://github.com/paradigms-of-intelligence/cubff)
(C++/CUDA, vendored under `reference/cubff/`, Apache-2.0): same interpreter
semantics, same SplitMix64 initialization / shuffle / mutation streams, same
brotli quality-2 / window-24 complexity metric. Runs are deterministic and
thread-count independent.

Proof: the reference compiled for CPU produces soup checkpoints
**byte-identical** to ours at epochs 65 and 129 (seed 10248), and its bundled
oracle CSV is reproduced up to a ~0.01% brotli-size difference (pure-Rust
brotli crate vs the C library). Bit-exactness hunting exposed two subtleties:
the reference seeds the initial soup with `seed_fn(seed, 0)` (not the raw
seed), and the shuffle key needs an extra `SplitMix64` wrap.

## Try it

```sh
. ./env.sh && cargo build --release   # toolchain lives inside the repo

# Watch a soup live in the native dashboard:
./target/release/bff-dash

# Or from the command line — JSONL metrics every 64 epochs:
target/release/bff run --seed 42 --epochs 16384 --trace --out data/run.jsonl

# Spatial soup on the torus:
target/release/bff spatial --seed 0 --epochs 65536 --interval 512 --trace

# The paper's counterexample substrate:
target/release/bff run --backend subleq --seed 0 --epochs 512 --num 4096

# Replay a recorded run in the dashboard: point Replay at data/demo.jsonl
# and data/snaps-demo, press Load, scrub.
```

Key flags: `--num` (tapes), `--mut-rate` (paper default ≈ 2.44·10⁻⁴; `0` for
the ablation), `--interval` (metrics cadence), `--trace` (tracer tokens →
`unique_tokens`), `--backend subleq` (rSUBLEQ4 counterexample).

The browser demo builds from `crates/bff-web` (`sh scripts/build-web.sh`) and
publishes to GitHub Pages; it mirrors the native dashboard minus Replay (no
filesystem in a browser).

## Metrics

JSONL fields: `epoch, brotli_size, brotli_bpb, h0, higher_entropy,
zero_frac, unique_tokens, ops, soup_hash`.

- **higher_entropy** — the paper's complexity metric; ≈0 pre-life, jumps on
  takeover.
- **unique_tokens** — distinct tracer tokens `(epoch, position, char)`; a
  sudden collapse is the paper's Fig. 1 signature of the transition.

## Layout

```
crates/bff-core    interpreter, soups, tokens, metrics (lib)
crates/bff-cli     `bff` binary: run / run-single / sweep / spatial
crates/bff-dash    egui dashboard: live + spatial + replay
crates/bff-render  shared egui rendering (dashboard + web cannot diverge)
crates/bff-web     WASM build of the dashboard (github.io demo)
reference/cubff    vendored official C++/CUDA reference (Apache-2.0)
PLAN.md            design + replication plan
```

## Citation

```bibtex
@misc{aguera2024computationallife,
  title   = {Computational Life: How Well-formed, Self-replicating Programs
             Emerge from Simple Interaction},
  author  = {Blaise Ag{"u}era y Arcas and Jyrki Alakuijala and James Evans
             and Ben Laurie and Alexander Mordvintsev and Eyvind Niklasson
             and Ettore Randazzo and Luca Versari},
  year    = {2024},
  eprint  = {2406.19108},
  archive = {arXiv},
  doi     = {10.48550/arXiv.2406.19108}
}
```