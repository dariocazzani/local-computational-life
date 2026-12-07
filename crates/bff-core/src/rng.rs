//! SplitMix64 — the *exact* PRNG used by the reference implementation
//! (cubff `common_language.h`). Keeping it identical makes our runs
//! bit-reproducible against the C++/CUDA original.

/// Deterministic hash: same as cubff `SplitMix64`.
#[inline]
pub fn splitmix64(seed: u64) -> u64 {
    let mut z = seed.wrapping_add(0x9E3779B97F4A7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
    z ^ (z >> 31)
}

/// The reference's `seed(...)` lambda: `SplitMix64(SplitMix64(params_seed) ^ SplitMix64(x))`.
#[inline]
pub fn seed_fn(params_seed: u64, x: u64) -> u64 {
    splitmix64(splitmix64(params_seed) ^ splitmix64(x))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn well_known_value() {
        // Values verified against an independent Python implementation of the
        // standard SplitMix64 (identical to cubff's).
        assert_eq!(splitmix64(0), 0xE220A8397B1DCDAF);
        assert_eq!(splitmix64(42), 0xBDD732262FEB6E95);
    }

    #[test]
    fn deterministic_and_spread() {
        assert_eq!(splitmix64(42), splitmix64(42));
        assert_ne!(splitmix64(42), splitmix64(43));
        assert_eq!(seed_fn(7, 1), seed_fn(7, 1));
        assert_ne!(seed_fn(7, 1), seed_fn(7, 2));
    }
}
