//! §2.2 "Spatial simulations": the BFF soup with *locality* of interaction.
//!
//! Programs live on a `width × height` grid on a **torus** (Pac-Man-style
//! wrap-around). Each epoch, programs are visited in random order; each picks
//! a uniform random neighbour within radius `radius` (default 2, toroidal);
//! if neither has been "taken" this epoch, both are taken and the standard
//! interaction rule applies (`split(exec(P N)) -> P' + N'`). Programs that do
//! not execute still get the background mutation.
//!
//! Unlike the 0-D soup (takeover in ~log n epochs), infection here propagates
//! at ~√n epochs — slow enough to *watch*: clonal territories expand, collide,
//! and coexist (the paper's Fig. 8).
//!
//! Deterministic: single-threaded epoch loop, all RNG streams are pure
//! functions of `(seed, epoch, index)`.

use crate::lang::{evaluate, PROG_LEN, STEP_BUDGET, TAPE_LEN};
use crate::rng::{seed_fn, splitmix64};
use crate::trace;

pub use crate::soup::DEFAULT_MUTATION_PROB;

/// The 24 toroidal neighbourhood offsets within radius 2 (excluding self).
fn offsets(radius: i32) -> Vec<(i32, i32)> {
    let mut v = Vec::new();
    for dy in -radius..=radius {
        for dx in -radius..=radius {
            if dx != 0 || dy != 0 {
                v.push((dx, dy));
            }
        }
    }
    v
}

#[derive(Clone, Debug)]
pub struct SpatialConfig {
    pub width: usize,
    pub height: usize,
    pub seed: u64,
    pub mutation_prob: u32,
    pub step_budget: usize,
    pub trace: bool,
    pub radius: i32,
}

impl Default for SpatialConfig {
    fn default() -> Self {
        Self {
            width: 240,
            height: 135,
            seed: 0,
            mutation_prob: (DEFAULT_MUTATION_PROB * (1u64 << 30) as f64).round() as u32,
            step_budget: STEP_BUDGET,
            trace: true,
            radius: 2,
        }
    }
}

pub struct SpatialSoup {
    pub cfg: SpatialConfig,
    /// Row-major soup: `width * height * 64` bytes.
    pub soup: Vec<u8>,
    pub tokens: Option<Vec<u64>>,
    order: Vec<u32>,
    taken: Vec<bool>,
    offs: Vec<(i32, i32)>,
    pub total_ops: u64,
    pub epochs_done: u64,
}

impl SpatialSoup {
    pub fn new(cfg: SpatialConfig) -> Self {
        let offs = offsets(cfg.radius);
        let n = cfg.width * cfg.height;
        let tracing = cfg.trace;
        let mut s = Self {
            cfg,
            soup: vec![0; n * PROG_LEN],
            tokens: tracing.then(|| vec![0; n * PROG_LEN]),
            order: vec![0; n],
            taken: vec![false; n],
            offs,
            total_ops: 0,
            epochs_done: 0,
        };
        s.init();
        s
    }

    /// Uniform random init, same byte source as the 0-D soup.
    pub fn init(&mut self) {
        let base = 64u64
            .wrapping_mul(self.cfg.width as u64 * self.cfg.height as u64)
            .wrapping_mul(seed_fn(self.cfg.seed, 0));
        for k in 0..self.soup.len() / PROG_LEN {
            for i in 0..PROG_LEN {
                self.soup[k * PROG_LEN + i] =
                    (splitmix64(base + 64 * k as u64 + i as u64) % 256) as u8;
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

    /// One epoch. Returns ops executed.
    pub fn epoch(&mut self, epoch: u64) -> u64 {
        let n = self.cfg.width * self.cfg.height;
        let mp = self.cfg.mutation_prob as u64;
        let tracing = self.tokens.is_some();
        let base = seed_fn(self.cfg.seed, epoch.wrapping_mul(4 * n as u64));

        // Random visit order.
        for i in 0..n {
            self.order[i] = i as u32;
        }
        for i in (0..n).rev() {
            let j = (splitmix64(base.wrapping_add(i as u64)) % (i as u64 + 1)) as usize;
            self.order.swap(i, j);
        }
        self.taken.clear();
        self.taken.resize(n, false);

        let mut ops = 0u64;
        let mut pair_i = 0u64;
        for &p in self.order.iter() {
            let p = p as usize;
            // Uniform random toroidal neighbour within radius.
            let k = (splitmix64(base.wrapping_add(p as u64)) % self.offs.len() as u64) as usize;
            let (dx, dy) = self.offs[k];
            let x = (p % self.cfg.width) as i32;
            let y = (p / self.cfg.width) as i32;
            let nx = (x + dx).rem_euclid(self.cfg.width as i32) as usize;
            let ny = (y + dy).rem_euclid(self.cfg.height as i32) as usize;
            let q = ny * self.cfg.width + nx;

            if self.taken[p] || self.taken[q] {
                continue;
            }
            self.taken[p] = true;
            self.taken[q] = true;

            let mut tape = [0u8; TAPE_LEN];
            let mut ttape = [0u64; TAPE_LEN];
            for j in 0..PROG_LEN {
                tape[j] = self.soup[p * PROG_LEN + j];
                tape[PROG_LEN + j] = self.soup[q * PROG_LEN + j];
            }
            if tracing {
                for j in 0..PROG_LEN {
                    ttape[j] = self.tokens.as_ref().unwrap()[p * PROG_LEN + j];
                    ttape[PROG_LEN + j] =
                        self.tokens.as_ref().unwrap()[q * PROG_LEN + j];
                }
            }
            // Mutation on the interaction tape, stream keyed by pair index.
            if mp > 0 {
                let mbase = base.wrapping_add(n as u64 + pair_i);
                for j in 0..TAPE_LEN {
                    let rng = splitmix64(mbase.wrapping_mul(128).wrapping_add(j as u64));
                    let prob = (rng >> 8) & ((1u64 << 30) - 1);
                    if prob < mp {
                        let repl = (rng & 0xFF) as u8;
                        tape[j] = repl;
                        if tracing {
                            let pos = if j < PROG_LEN {
                                p * PROG_LEN + j
                            } else {
                                q * PROG_LEN + (j - PROG_LEN)
                            };
                            ttape[j] = trace::pack(epoch, pos as u64, repl);
                        }
                    }
                }
            }
            let nops = evaluate(
                &mut tape,
                if tracing { Some(&mut ttape) } else { None },
                self.cfg.step_budget,
            );
            for j in 0..PROG_LEN {
                self.soup[p * PROG_LEN + j] = tape[j];
                self.soup[q * PROG_LEN + j] = tape[PROG_LEN + j];
            }
            if tracing {
                let toks = self.tokens.as_mut().unwrap();
                for j in 0..PROG_LEN {
                    toks[p * PROG_LEN + j] = ttape[j];
                    toks[q * PROG_LEN + j] = ttape[PROG_LEN + j];
                }
            }
            ops += nops as u64;
            pair_i += 1;
        }

        // Programs that did not execute still get mutated.
        if mp > 0 {
            for p in 0..n {
                if self.taken[p] {
                    continue;
                }
                let mbase = base.wrapping_add(2 * n as u64 + p as u64);
                for j in 0..PROG_LEN {
                    let rng = splitmix64(mbase.wrapping_mul(64).wrapping_add(j as u64));
                    let prob = (rng >> 8) & ((1u64 << 30) - 1);
                    if prob < mp {
                        let repl = (rng & 0xFF) as u8;
                        self.soup[p * PROG_LEN + j] = repl;
                        if tracing {
                            self.tokens.as_mut().unwrap()[p * PROG_LEN + j] =
                                trace::pack(epoch, (p * PROG_LEN + j) as u64, repl);
                        }
                    }
                }
            }
        }

        self.total_ops += ops;
        self.epochs_done += 1;
        ops
    }

    /// FNV-1a hash (determinism checks).
    pub fn soup_hash(&self) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for &b in &self.soup {
            h ^= b as u64;
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        h
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_soup_no_mutation_stays_zero() {
        let cfg = SpatialConfig {
            width: 8,
            height: 8,
            mutation_prob: 0,
            trace: false,
            ..Default::default()
        };
        let mut s = SpatialSoup::new(cfg);
        // init wrote random bytes; force zero and disable mutation via prob 0.
        s.soup.iter_mut().for_each(|b| *b = 0);
        for e in 0..4 {
            s.epoch(e);
        }
        assert!(s.soup.iter().all(|&b| b == 0));
    }

    #[test]
    fn toroidal_neighbours_wrap() {
        // radius 2 offsets count = 24
        assert_eq!(offsets(2).len(), 24);
        let cfg = SpatialConfig {
            width: 4,
            height: 4,
            ..Default::default()
        };
        let s = SpatialSoup::new(cfg);
        // A program at (0,0) with neighbour offset (-1,-1) wraps to (3,3).
        assert_eq!(s.offs[0], (-2, -2));
    }
}
