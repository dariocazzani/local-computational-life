# Replicating arXiv 2406.19108 in Rust — "Computational Life"

Paper: *Computational Life: How Well-formed, Self-replicating Programs Emerge from
Simple Interaction* — Agüera y Arcas, Alakuijala, Laurie, Mordvintsev, Niklasson,
Randazzo, Versari (Google PIT) + J. Evans (UChicago), arXiv:2406.19108v2.

## 1. The core idea (what we replicate)

**Substrate — "BFF" (Brainfuck Fizzbuzz-family).** An extension of Brainfuck where
instructions and data live in the *same* tape. One byte per cell; only 10 bytes are
valid instructions, everything else is data. Three pointers:

| Inst | Meaning |
|------|---------|
| `<`  | head0 -= 1 |
| `>`  | head0 += 1 |
| `{`  | head1 -= 1 |
| `}`  | head1 += 1 |
| `-`  | tape[head0] -= 1 (wrapping byte) |
| `+`  | tape[head0] += 1 (wrapping byte) |
| `.`  | tape[head1] = tape[head0]   (copy fwd) |
| `,`  | tape[head0] = tape[head1]   (copy bwd) |
| `[`  | if tape[head0] == 0: jump forward to matching `]` |
| `]`  | if tape[head0] != 0: jump backward to matching `[` |

- Any other byte value is a **nop**.
- Instruction pointer (IP) starts at 0. Unmatched `[`/`]` → program terminates.
- Program also terminates after reading **2^13 = 8192** instruction bytes (IP may
  walk far beyond the program text; memory is cyclic).

**Primordial soup.** `2^17 = 131072` tapes ("programs"), each **64 bytes**,
initialized i.i.d. uniform. No fitness function, no creation/deletion of tapes.

**Epoch.** Repeatedly pick a random *ordered pair* (A, B) of tapes, concatenate
into a working buffer (A‖B, 128 bytes inside a larger cyclic memory), execute until
termination or the 8192-step budget, then split the result back into two 64-byte
tapes and return them to the soup. Because instructions modify the tape they run
on, both A and B are mutated by the interaction. Between interactions, apply
background mutation with rate **0.024%** per byte per epoch (default; ablatable,
including 0).

**Tracer tokens.** Each character carries a 64-bit token `(epoch, position, char)`.
Fresh chars (init or mutation) get new unique tokens; `.`/`,` copy tokens (the
overwritten char's token is displaced); `+`/`-` change only the char part. This is
the "radioactive tracer" that lets us pinpoint exactly when/where the first
replicator emerges.

**Metrics / life detection.**
- *Unique token count* over the whole soup per epoch: no transition → decays to a
  plateau (~3M of 8M); replicator takeover → **sudden collapse** dominated by a
  few token ids (their Fig. 1). This is the state-transition detector.
- *High-order entropy* = Shannon entropy(bytes) − brotli-q2 compressed size / n.
  A novel complexity metric: i.i.d. noise → 0; many copies of the same string →
  substantial. Approximates Kolmogorov complexity via LZ-style compression.

**Target results.** 1000 runs × 16k epochs: ~40% of runs show a state transition
within 16k epochs. Higher mutation rate speeds the transition; mutation rate 0
still transitions at roughly the same frequency (proving it's not just random
bit-flips). Post-transition: rising complexity, zero-poisoning phases, competing
replicator families (Figs. 2–5), e.g. palindrome-style `[<,}]`/`[<,}` copiers.

(Out of scope for v1: spatial soups, Forth/Z80/8080 substrates, SUBLEQ
counterexample — the plan leaves module seams for them.)

## 2. This machine

Apple Silicon arm64, 18 cores, 128 GB RAM. Rust toolchain **not installed** —
step 0: `brew install rustup-init && rustup-init -y` (or rustup.rs script).

Memory fit is trivial: soup = 131072 × 64 B = **8 MiB**; tokens = 8.4M × 8 B =
**64 MiB**. Everything fits in L3-adjacent caches; a run is fully RAM-resident.

## 3. Architecture

**UPDATE (implementation started):** we located the official reference code,
[`paradigms-of-intelligence/cubff`](https://github.com/paradigms-of-intelligence/cubff)
(Apache-2.0, vendored at `reference/cubff/`), and pinned the exact semantics:

- Soup default: **128 KiB = 2^17 programs** of 64 bytes; interaction tape is
  the 128-byte concatenation; heads mask with `& 127`; `pc` runs in `[0,128)`
  and terminates when it leaves the range or brackets are unmatched; step
  budget 2^13.
- Init: `byte = SplitMix64(64*num*seed + 64*prog + i) % 256`.
- Epoch: reset identity + Fisher–Yates shuffle
  (`j = SplitMix64(seed(epoch*len+i)) % (i+1)`, descending), pair
  `(shuf[2k], shuf[2k+1])`, mutate each of the 128 bytes with
  `rng = SplitMix64((num*seed_epoch + k)*128 + i)`; `repl = rng & 0xFF`,
  `prob = (rng>>8) & (2^30-1)`; mutate iff `prob < mutation_prob` where the
  default is `round(1/(256*16) * 2^30) = 1<<18`; then `Evaluate(tape, 8192)`;
  write both halves back.
- Metrics per callback interval (default 64 epochs): brotli q2/lgwin24 over
  the whole soup, Shannon h0, `higher_entropy = h0 - brotli_bpb`, top/bottom
  16 bytes. The Rust `brotli` crate is bitwise identical to the C encoder at
  quality ≤ 9, so our complexity numbers are directly comparable.
- `CheckSelfRep` (per-program replicator scoring, 13 iters × 4 extra gens,
  threshold 5) is the reference's `--eval-selfrep`; ported later (M4).

With the same SplitMix64 streams our runs are deterministic and, in principle,
bit-comparable against cubff (modulo interaction ordering, which the paper
leaves unspecified beyond "random pairs").

Cargo workspace:

```
local-computational-life/
  Cargo.toml            # [workspace]
  crates/
    bff-core/           # substrate + soup sim + metrics (lib, no UI deps)
    bff-cli/            # `bff` binary: run / sweep / trace subcommands
    bff-dash/           # egui dashboard reading run artifacts
```

### bff-core
- `Instruction` enum + decode table (u8 → op); `exec()` interpreter over a
  `&mut [u8]` cyclic buffer with `ip, h0, h1` positions; step budget 8192;
  wrapping arithmetic; `[`/`]` matching computed on the fly (scan forward/back,
  nested-aware, bounded by budget).
- `Soup`: `Vec<u8>` tapes + `Vec<u64>` tokens + per-epoch RNG. Epoch loop:
  pair (A,B) shuffled without replacement each epoch (random permutation of tape
  ids, chunked for cache locality), interaction, split-back, background mutation.
- RNG: per-thread `xoshiro256++` seeded from `(run_seed, thread_id)` →
  fully deterministic, resumable runs. Pair order + seed = exact replay.
- Tracing: `TokenId(u64)` = `(epoch: u32, pos: u16, char: u8, gen: u16)` bitpacked;
  `.`/`,` propagate; `+`/`-` keep token, rewrite char field.
- Metrics:
  - `unique_tokens()`: count distinct token ids — sorted u64 (radix or
    `sort_unstable`) or a 2^23-entry bitmap since ids are dense (epoch ≤ 2^17,
    pos ≤ 63, char ≤ 255 fits 2^23 bits = 1 MiB bitmap → O(N) count, fast).
  - `shannon_entropy()`: 256-bin histogram.
  - `brotli_complexity()`: concat soups (or a sampled subset of tapes),
    compress via `brotli` crate at quality 2 → `H − comp_size/n`.
- Parallelism: `rayon`. Epoch work is embarrassingly parallel *within* the
  permutation chunks with a shared lock-free epoch buffer — simplest correct
  approach: each thread owns a contiguous slice of the permuted tape list and
  interactions are applied to a working copy, merged per chunk (interactions are
  only approximate-parallel; paper doesn't specify ordering semantics beyond
  random pairs, so chunk-parallel with per-chunk pair sampling is faithful and
  fast). Document the choice; provide a `--sequential` strict-order mode for
  ground-truth replay.
- Config struct (`SoupConfig`): n_tapes (2^17), tape_len (64), step_budget
  (2^13), mutation_rate (0.00024), epochs (16k), seed.

### bff-cli (`bff`)
- `bff run --seed S [--epochs 16000] [--mut-rate ...] [--out run.jsonl]`
  — one full run; streams per-epoch metrics (epoch, unique_tokens, shannon,
  brotli_complexity, top-k token dominance, zero fraction) to JSONL.
- `bff sweep --runs 1000 [--jobs 18]` — the Fig. 5/6/7 experiments: many runs,
  summarize transition rate, epoch-of-transition histogram, mutation-rate
  heatmap data.
- `bff trace --run <file>` — replay a seed; locate first replicator (first epoch
  where unique-token count drops sharply / token dominance spike); dump the tape
  snapshot before/after + the interacting pair, ASCII-art like Fig. 2/3, and the
  heads-eye view (ip/h0/h1 traces per step) like Fig. 4.
- `bff replay-extract` — take a dominated token, reconstruct the consensus
  genome, run it concatenated with zeros to *show* it self-replicating
  (their "example self-replicator" demo).

### bff-dash (egui dashboard)
Native egui window (fastest path to something good on this Mac; can export
static SVGs too):
- **Soup heatmap**: 131072×64 bytes as an image texture — byte value as hue,
  live during a run; second view tinted by token-id cluster.
- **Vital-signs panel**: line charts — unique tokens (with the transition
  collapse), high-order entropy, zero fraction, top-32 token dominance. This is
  Fig. 1 rendered live.
- **Transition inspector**: on detected transition, jump to the epoch, show the
  culprit tape + interaction partner, token-lineage overlay.
- **Playback**: scrub epochs from a recorded run (store snapshots every N
  epochs), animated so you literally watch replicators take over the soup.
- Charts via `egui_plot`. Runs load from JSONL + snapshot files.

## 4. Performance sketch

- Interaction cost ≤ 8192 steps; typical interactions terminate early (mostly
  garbage code crashing into unmatched brackets). Estimate ~10^9–10^10 simple
  steps/run worst case → minutes-to-an-hour on 18 cores; `sweep` of 1000 runs
  parallelized over cores.
- Bitmap unique-token count makes per-epoch metrics O(N) with N=8M → negligible.
- Brotli-q2 per epoch on 8 MiB is the only heavy metric — compute every 16th
  epoch or on a 4k-tape sample (paper plots suggest sparse sampling suffices);
  exact mode available.

## 5. Milestones

1. **M0** — toolchain install; workspace scaffold. **DONE** (repo-local
   `RUSTUP_HOME`/`CARGO_HOME` via `env.sh`; brew formula is `rustup`).
2. **M1** — `bff-core`: interpreter + unit tests. **DONE** (11 tests pass;
   faithful to cubff `Evaluate` incl. scan quirks and op counting).
3. **M2** — soup epoch loop + tracing + metrics; single-run JSONL;
   determinism verified (same seed ⇒ identical metrics + soup_hash). **DONE**.
   Pre-transition dynamics qualitatively match the paper (h0≈8.0, brotli≈
   soup size, unique tokens slowly decaying, higher_entropy slowly rising).
4. **M3** — validation: 1000-run sweep, mutation-rate ablation; expect ~40%
   transition @ 16k epochs. **IN PROGRESS**.
5. **M4** — `trace` + `replay-extract` case-study tooling (Fig. 2/3/4 clones),
   `CheckSelfRep` port.
6. **M5** — `bff-dash`: live soup heatmap + vital signs + transition inspector.
   **DONE (v1)**: egui dashboard with Live mode (worker-threaded sim, soup
   heatmap with cubff byte colors, four vital-sign plots) and Replay mode
   (JSONL + snapshot scrubbing). Transition *inspector* (jump-to-epoch +
   culprit-tape dump) deferred to M4 tooling.
7. **M6** — polish: README, results writeup with our own Fig. 1/5/6 analogues.

Success criterion: on this machine we can (a) reproduce the statistical
phenomenon (transition rate vs epochs vs mutation rate), (b) pinpoint a first
replicator with token tracing, and (c) watch the takeover in the dashboard.

## 6. Risks / open questions

- **Pair-selection & parallel-ordering semantics** are under-specified in the
  paper; we pick a reasonable scheme and document it. The phenomenon (emergence
  + statistics) is robust to this.
- **Init alphabet**: "uniform distribution" — we test both uniform-over-256 and
  uniform-over-the-11-symbol alphabet; Fig. 2 suggests zeros exist at init or
  arise early; parameterize.
- Brotli-quality parity with v1.1.0 `brotli -q2` is approximate; only used as a
  complexity *proxy*, so fine.


## M4b — Spatial (toroidal) soup, §2.2  [DONE, validating]
- `bff-core/src/spatial.rs`: 240×135 grid on a torus, radius-2 neighbourhood,
  random visit order + uniform random neighbour + taken-marking; non-executing
  programs still mutate. Deterministic single-threaded epoch loop.
- `bff spatial` CLI subcommand (same JSONL/snapshot tooling as `run`).
- Dashboard: **Spatial** mode; the soup canvas *is* the grid; optional
  "Color by genome" view renders each tape as one solid square tinted by
  genome family (paper Fig. 8 style) — clonal territories and competing
  lineages become directly visible.

## Fidelity verification (done)
- Reference built for CPU; soup checkpoints byte-identical to ours (epochs
  65/129, seed 10248); oracle CSV reproduced within 0.01% (brotli lib diff).
- Fixed during hunting: init seed = seed_fn(seed,0); extra SplitMix64 wrap in
  the shuffle key. Sweeps re-run on the corrected streams (data/*-v2).
