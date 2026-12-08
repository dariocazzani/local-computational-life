//! The primordial soup: `num_programs` tapes of 64 bytes, interacting in
//! random ordered pairs each epoch. This is a faithful port of cubff
//! `Simulation::RunSimulation` + `InitPrograms` + `MutateAndRunPrograms`,
//! including the exact SplitMix64-based initialization, Fisher–Yates shuffle
//! and per-byte mutation streams — so a run with the same seed produces the
//! same bit streams as the reference (given the same interaction ordering).
//!
//! Parallelism: each epoch is two phases. Phase 1 executes every pair into a
//! per-pair result slot (a pure function of `(seed, epoch, pi)`, disjoint
//! writes). Phase 2 scatters results back into soup slots via
//! `par_chunks_mut` + a slot→pair map. Deterministic regardless of thread
//! count.

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use rayon::prelude::*;

use crate::lang::{self, evaluate, PROG_LEN, STEP_BUDGET, TAPE_LEN};
use crate::rng::{seed_fn, splitmix64};
use crate::trace;

/// Reference default background mutation probability (1/(256*16) ≈ 0.024%),
/// stored as a numerator over 2^30 like cubff (`1 << 18`).
pub const DEFAULT_MUTATION_PROB: f64 = 1.0 / (256.0 * 16.0);

#[derive(Clone, Debug)]
pub struct Config {
    /// Number of tapes in the soup (paper default: 2^17).
    pub num_programs: usize,
    /// Run seed.
    pub seed: u64,
    /// Per-byte background mutation probability, numerator over 2^30.
    pub mutation_prob: u32,
    /// Step budget per interaction (paper: 2^13).
    pub step_budget: usize,
    /// Maintain tracer tokens (needed for unique-token / transition metrics).
    pub trace: bool,
    /// Substrate language.
    pub backend: Backend,
}

/// Which instruction set the soup evolves.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Backend {
    /// Brainfuck-like BFF (the paper's main substrate).
    Bff,
    /// rSUBLEQ4 (the paper's counterexample substrate).
    RSubleq4,
}

impl Default for Backend {
    fn default() -> Self {
        Backend::Bff
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            num_programs: 128 * 1024,
            seed: 0,
            mutation_prob: (DEFAULT_MUTATION_PROB * (1u64 << 30) as f64).round() as u32,
            step_budget: STEP_BUDGET,
            trace: false,
            backend: Backend::default(),
        }
    }
}

/// Convert a human mutation rate (e.g. 0.00024) to the packed numerator.
#[inline]
pub fn mutation_prob_from_f64(p: f64) -> u32 {
    (p * (1u64 << 30) as f64).round() as u32
}

/// Result of one pair interaction.
#[derive(Clone, Copy)]
struct Res {
    tape: [u8; TAPE_LEN],
    ttape: [u64; TAPE_LEN],
}

pub struct Soup {
    pub cfg: Config,
    /// Flat soup: `num_programs * 64` bytes.
    pub soup: Vec<u8>,
    /// Parallel tracer-token array (only when `cfg.trace`).
    pub tokens: Option<Vec<u64>>,
    /// Epoch shuffle buffer.
    shuf: Vec<u32>,
    /// Per-pair interaction results (phase-1 output).
    res: Vec<Res>,
    /// slot -> pair index map (phase-2 scatter).
    owner: Vec<u32>,
    pub total_ops: u64,
    pub epochs_done: u64,
}

impl Soup {
    pub fn new(cfg: Config) -> Self {
        assert_eq!(cfg.num_programs % 2, 0, "num_programs must be even");
        let n = cfg.num_programs;
        let tracing_default = cfg.trace;
        let mut s = Self {
            cfg,
            soup: vec![0; n * PROG_LEN],
            tokens: tracing_default.then(|| vec![0; n * PROG_LEN]),
            shuf: vec![0; n],
            res: vec![
                Res {
                    tape: [0; TAPE_LEN],
                    ttape: [0; TAPE_LEN],
                };
                n / 2
            ],
            owner: vec![0; n],
            total_ops: 0,
            epochs_done: 0,
        };
        s.init();
        s
    }

    /// (Re)initialize the soup. Matches cubff `InitPrograms`:
    /// `byte = SplitMix64(64 * num * seed + 64 * index + i) % 256`.
    pub fn init(&mut self) {
        // cubff inits with `seed(0)` = seed_fn(params.seed, 0), not the raw
        // seed — verified bit-exact against the reference's checkpoints.
        let base = 64u64
            .wrapping_mul(self.cfg.num_programs as u64)
            .wrapping_mul(seed_fn(self.cfg.seed, 0));
        for k in 0..self.cfg.num_programs {
            let off = k * PROG_LEN;
            for i in 0..PROG_LEN {
                self.soup[off + i] = (splitmix64(base + 64 * k as u64 + i as u64) % 256) as u8;
            }
        }
        if self.cfg.trace {
            self.tokens = Some(
                self.soup
                    .iter()
                    .enumerate()
                    .map(|(pos, &b)| trace::pack(trace::INIT_EPOCH, pos as u64, b))
                    .collect(),
            );
        }
    }

    /// Load soup bytes (and optionally tokens) from a checkpoint.
    pub fn load(&mut self, soup: &[u8], tokens: Option<&[u64]>) {
        assert_eq!(soup.len(), self.cfg.num_programs * PROG_LEN);
        self.soup.copy_from_slice(soup);
        if self.cfg.trace {
            let toks = tokens.expect("tokens required when tracing");
            assert_eq!(toks.len(), soup.len());
            self.tokens = Some(toks.to_vec());
        }
    }

    /// One epoch: shuffle all programs, pair them up, mutate + execute each
    /// pair, write both halves back. Returns the number of ops executed.
    pub fn epoch(&mut self, epoch: u64) -> u64 {
        let num = self.cfg.num_programs;
        let mp = self.cfg.mutation_prob as u64;
        // Reset to identity, then Fisher–Yates shuffle — identical to cubff
        // (`for (i) s[i] = i;` + `do_shuffle`).
        for i in 0..num {
            self.shuf[i] = i as u32;
        }
        for i in (0..num).rev() {
            // cubff do_shuffle: SplitMix64(seed(epoch * len + i)) % (i + 1)
            let j = (splitmix64(seed_fn(
                self.cfg.seed,
                epoch.wrapping_mul(num as u64) + i as u64,
            )) % (i as u64 + 1)) as usize;
            self.shuf.swap(i, j);
        }
        let eseed = seed_fn(self.cfg.seed, epoch);

        let ops = AtomicU64::new(0);

        // ---- Phase 1: execute each pair into its own result slot. ----
        // rayon panics on wasm (no threads): sequential path there.
        {
            let soup = &self.soup;
            let tokens = self.tokens.as_ref().map(|t| t.as_slice());
            let shuf = &self.shuf;
            #[cfg(not(target_family = "wasm"))]
            self.res
                .par_iter_mut()
                .enumerate()
                .for_each(|(pi, r)| {
                    eval_pair(
                        pi,
                        r,
                        soup,
                        tokens,
                        shuf,
                        epoch,
                        eseed,
                        num,
                        mp,
                        &ops,
                        self.cfg.backend,
                        self.cfg.step_budget,
                    )
                });
            #[cfg(target_family = "wasm")]
            for (pi, r) in self.res.iter_mut().enumerate() {
                eval_pair(
                    pi,
                    r,
                    soup,
                    tokens,
                    shuf,
                    epoch,
                    eseed,
                    num,
                    mp,
                    &ops,
                    self.cfg.backend,
                    self.cfg.step_budget,
                );
            }
        }

        // ---- Phase 2: scatter results back into soup slots. ----
        {
            let (res, owner, shuf) = (&self.res, &mut self.owner, &self.shuf);
            for pi in 0..num / 2 {
                owner[shuf[2 * pi] as usize] = pi as u32;
                owner[shuf[2 * pi + 1] as usize] = pi as u32;
            }
            self.soup
                .par_chunks_mut(PROG_LEN)
                .enumerate()
                .for_each(|(slot, chunk)| {
                    let pi = owner[slot] as usize;
                    let off = if shuf[2 * pi] as usize != slot {
                        PROG_LEN
                    } else {
                        0
                    };
                    chunk.copy_from_slice(&res[pi].tape[off..off + PROG_LEN]);
                });
            if let Some(toks) = &mut self.tokens {
                toks.par_chunks_mut(PROG_LEN)
                    .enumerate()
                    .for_each(|(slot, chunk)| {
                        let pi = owner[slot] as usize;
                        let off = if shuf[2 * pi] as usize != slot {
                            PROG_LEN
                        } else {
                            0
                        };
                        chunk.copy_from_slice(&res[pi].ttape[off..off + PROG_LEN]);
                    });
            }
        }

        self.total_ops += ops.load(Relaxed);
        self.epochs_done += 1;
        ops.load(Relaxed)
    }

    /// FNV-1a hash of the soup bytes (for determinism checks / dashboards).
    pub fn soup_hash(&self) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for &b in &self.soup {
            h ^= b as u64;
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        h
    }
}

/// Re-export for convenience.
pub use crate::lang::parse as parse_program;
pub use lang::Op;


/// One interaction: build tape from the pair, mutate, evaluate, store result.
/// Free function so both the parallel and the wasm-sequential path share it.
#[allow(clippy::too_many_arguments)]
fn eval_pair(
    pi: usize,
    r: &mut Res,
    soup: &[u8],
    tokens: Option<&[u64]>,
    shuf: &[u32],
    epoch: u64,
    eseed: u64,
    num: usize,
    mp: u64,
    ops: &AtomicU64,
    backend: Backend,
    step_budget: usize,
) {
    let p1 = shuf[2 * pi] as usize;
    let p2 = shuf[2 * pi + 1] as usize;

    let mut tape = [0u8; TAPE_LEN];
    for j in 0..PROG_LEN {
        tape[j] = soup[p1 * PROG_LEN + j];
        tape[PROG_LEN + j] = soup[p2 * PROG_LEN + j];
    }

    let mut ttape = [0u64; TAPE_LEN];
    if let Some(toks) = tokens {
        for j in 0..PROG_LEN {
            ttape[j] = toks[p1 * PROG_LEN + j];
            ttape[PROG_LEN + j] = toks[p2 * PROG_LEN + j];
        }
    }

    // Background mutation, identical to cubff's mutation stream.
    if mp > 0 {
        for j in 0..TAPE_LEN {
            let rng = splitmix64(
                ((num as u64)
                    .wrapping_mul(eseed)
                    .wrapping_add(pi as u64))
                    .wrapping_mul(2 * PROG_LEN as u64)
                    + j as u64,
            );
            let prob = (rng >> 8) & ((1u64 << 30) - 1);
            if prob < mp {
                let repl = (rng & 0xFF) as u8;
                tape[j] = repl;
                if tokens.is_some() {
                    let pos = if j < PROG_LEN {
                        p1 * PROG_LEN + j
                    } else {
                        p2 * PROG_LEN + (j - PROG_LEN)
                    };
                    ttape[j] = trace::pack(epoch, pos as u64, repl);
                }
            }
        }
    }

    let n = if backend == Backend::RSubleq4 {
        crate::subleq::evaluate_subleq4(&mut tape, step_budget)
    } else {
        evaluate(
            &mut tape,
            if tokens.is_some() {
                Some(&mut ttape)
            } else {
                None
            },
            step_budget,
        )
    };
    r.tape = tape;
    r.ttape = ttape;
    ops.fetch_add(n as u64, Relaxed);
}
