# Computational Life in Rust — replicating arXiv 2406.19108

[![ci](https://github.com/dariocazzani/local-computational-life/actions/workflows/ci.yml/badge.svg)](https://github.com/dariocazzani/local-computational-life/actions/workflows/ci.yml)
[![tag](https://img.shields.io/github/v/tag/dariocazzani/local-computational-life)](https://github.com/dariocazzani/local-computational-life/tags)
[![license](https://img.shields.io/badge/license-Apache--2.0-blue)](LICENSE)
[![paper](https://img.shields.io/badge/paper-arXiv%3A2406.19108-b31b1b)](https://arxiv.org/abs/2406.19108)

Replication of *"Computational Life: How Well-formed, Self-replicating
Programs Emerge from Simple Interaction"* (Agüera y Arcas, Alakuijala, Evans,
Laurie, Mordvintsev, Niklasson, Randazzo, Versari — arXiv 2406.19108) plus a
dashboard for watching self-replicators ("life") arise from a primordial soup
of random programs.

The engine is a **faithful Rust port** of the official reference
[`paradigms-of-intelligence/cubff`](https://github.com/paradigms-of-intelligence/cubff)
(C++/CUDA, vendored for reference under `reference/cubff/`, Apache-2.0):
same interpreter semantics, same SplitMix64 initialization / shuffle / mutation
streams, same brotli quality-2/window-24 complexity metric. Runs are fully
deterministic and thread-count independent.

**Fidelity, verified** (not just claimed): the reference compiles for CPU
(`c++ -O3 -std=c++17 main.cc common.cc bff_noheads.cc` — its non-CUDA path),
and its soup checkpoints are **byte-identical** to ours at epochs 65 and 129
(seed 10248); the bundled CUDA oracle CSV
(`reference/cubff/testdata/bff_noheads.txt`) is reproduced up to a 0.01%
brotli-size difference caused by the pure-Rust brotli crate vs the C library.
Two subtleties that bit-exactness hunting exposed: the reference seeds the
initial soup with `seed_fn(params.seed, 0)` (not the raw seed) and wraps the
shuffle key in an extra `SplitMix64`.

## The paper in one page

- **Substrate (BFF)**: a tape of 128 bytes = two 64-byte programs that share a
  head each. Ten operations (`[ ] + - . , < > { }`) plus nops; execution runs
  for up to 2¹³ steps or until a malformed instruction.
- **Interaction**: every epoch, random pairs `(P, N)` apply
  `split(exec(P N)) → P′ + N′`: the pair executes, then the two halves are
  scattered back. No fitness landscape, no selection — only contact.
- **Chemistry**: each interacting byte mutates with probability
  `p = 1/(256·16) ≈ 2.44·10⁻⁴` (and in the spatial soup, non-interacting
  programs mutate too).
- **Complexity**: `H = H₀ − brotli_bpb` ("higher-order entropy"), the gap
  between byte entropy and compressed size. Pre-life sits near 0; when a
  self-replicator takes over, `H` jumps to 5–6 bits/byte while the distinct
  tracer-token count collapses by two orders of magnitude.
- **Spatial variant (§2.2)**: programs on a 240×135 grid on a torus interact
  only within `|dx| ≤ 2, |dy| ≤ 2`; infection spreads at ~√n epochs, so
  lineages compete for space visibly (their Fig. 8; ours in the dashboard).

## Results on this machine

| Experiment | Regime | Outcome |
|---|---|---|
| 0-D soup, 2¹⁷ tapes | 24 seeds × 16 384 epochs | **12/24 (50%)** sustained life; transitions at epoch ~1 700–2 500 |
| Spatial torus, 32 400 tapes | 6 seeds × 65 536 epochs | **1/6** sustained life (seed 0 @ ~49 700); locality makes emergence rare |
| Throughput | 18 cores | ~550 MOps/s (0-D, rayon); ~45 MOps/s (spatial, single-threaded by design) |

Reproduce: `target/release/bff sweep --runs 24 --epochs 16384 --num 131072 --interval 64 --out data/sweep.csv`
and `target/release/bff spatial --seed 0 --epochs 65536 ...` (see *Spatial soup* above).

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

## Setup

The Rust toolchain lives **inside this repo** (the sandboxed shell can't write
to `$HOME`). Source the env script first:

```sh
. ./env.sh        # sets RUSTUP_HOME/CARGO_HOME/PATH to the repo-local toolchain
cargo build --release
cargo test
```

(If you need a fresh toolchain: `brew install rustup` — the formula is
`rustup` now, not `rustup-init` — then `RUSTUP_HOME=$PWD/.rustup
CARGO_HOME=$PWD/.cargo rustup default stable`.)

## Usage

```sh
# Single soup run; JSONL metrics every 64 epochs, tracer tokens on:
target/release/bff run --seed 42 --epochs 16384 --trace --out data/run.jsonl

# Watch it live (progress on stderr):
target/release/bff run --seed 1 --epochs 2048 --interval 32 --trace

# Save soup snapshots for dashboard playback:
target/release/bff run --seed 1 --epochs 4096 --snapshots data/snaps --snapshot-interval 256

# Run one BFF program on a 128-byte tape (before/after view):
target/release/bff run-single '>+[-]+<[->>>]'

# Replicate the paper's population experiments (transition-rate estimate):
target/release/bff sweep --runs 100 --epochs 16384 --out data/sweep.csv

# Dashboard (native window): live runs + replay of recorded runs:
cargo run -p bff-dash --release
# In the app: toggle Replay, point JSONL at data/demo.jsonl and Snapshots at
# data/snaps-demo, press Load, then scrub. Or press ▶ Start for a live run.
```

Key flags: `--num` (tapes, default 2^17), `--mut-rate` (default 1/4096 ≈ 0.024%,
the paper default; `--mut-rate 0` for the no-mutation ablation), `--interval`
(metrics cadence), `--trace` (tracer tokens → `unique_tokens` metric).

## Metrics (per interval)

JSONL fields: `epoch, brotli_size, brotli_bpb, h0, higher_entropy,
zero_frac, unique_tokens, ops, soup_hash`.

- **higher_entropy** = Shannon entropy − brotli bits/byte: the paper's
  complexity metric. Pre-life soup: ≈0. Replicator takeover: jumps.
- **unique_tokens**: distinct tracer tokens `(epoch, position, char)`.
  Pre-life: slowly decaying from 2^23. **State transition: sudden collapse**
  (the paper's Fig. 1 signature; our `sweep` detects it as a >2× drop).

## Layout

```
crates/bff-core   # interpreter, soup, tokens, metrics (lib)
crates/bff-cli    # `bff` binary: run / run-single / sweep
crates/bff-dash   # egui dashboard: live soup heatmap + vital signs + replay
reference/cubff   # vendored official C++/CUDA reference (Apache-2.0)
PLAN.md           # design + replication plan
```

See `PLAN.md` for the algorithm, fidelity notes, and milestone status.


## Spatial soup (§2.2, toroidal)

```sh
target/release/bff spatial --seed 0 --epochs 16384 --interval 256 --trace   --out data/spatial-seed0.jsonl
```

Programs sit on a 240×135 grid on a **torus**; two tapes interact only within
radius 2 (Pac-Man wrap-around). Infection spreads at ~√n epochs instead of
~log n, so you can *watch* replicator waves cross the grid and compete for
space. In the dashboard, switch to **Spatial** mode and enable *Color by
genome*: every tape becomes one coloured square, so clonal territories and
lineage collisions are visible at a glance.
