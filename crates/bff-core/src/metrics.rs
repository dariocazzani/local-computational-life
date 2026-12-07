//! Soup complexity metrics, matching the paper:
//! - Shannon entropy `h0` over soup bytes,
//! - Brotli (quality 2, window 24) compressed size of the whole soup —
//!   bitwise identical to the C encoder at quality ≤ 9,
//! - "high-order entropy" = `h0 - brotli_bits_per_byte`,
//! - unique tracer-token count (state-transition detector),
//! - most/least frequent bytes.

use rayon::prelude::*;

/// One epoch's worth of soup metrics.
#[derive(Clone, Debug, Default)]
pub struct Metrics {
    pub epoch: u64,
    /// Shannon entropy (bits/byte) of the soup.
    pub h0: f64,
    pub brotli_size: usize,
    pub brotli_bpb: f64,
    /// high-order entropy = h0 - brotli_bpb (the paper's complexity metric).
    pub higher_entropy: f64,
    pub zero_frac: f64,
    /// Distinct tracer tokens in the soup (None unless tracing enabled).
    pub unique_tokens: Option<usize>,
    /// Top-16 most frequent bytes with their frequency.
    pub frequent_bytes: Vec<(u8, f64)>,
    pub ops: u64,
}

/// Compressed size of `data` with brotli quality 2 / lgwin 24,
/// exactly like cubff's `BrotliEncoderCompress(2, 24, GENERIC, ...)`.
pub fn brotli_size(data: &[u8]) -> usize {
    use std::io::Write;
    let mut out: Vec<u8> = Vec::new();
    {
        let mut w = brotli::CompressorWriter::new(&mut out, 1 << 16, 2, 24);
        w.write_all(data).expect("brotli write failed");
        w.flush().expect("brotli flush failed");
    }
    out.len()
}

/// Count distinct tokens by parallel radix-ish sort. Tokens are u64; we use a
/// chunked approach: sort chunks, then a global merge count via sorting a
/// copy (simple and fast enough at metric intervals).
fn count_unique_tokens(tokens: &[u64]) -> usize {
    // 8 MiB of u64 — parallel sort via rayon's par_sort_unstable, then dedup.
    let mut v: Vec<u64> = tokens.to_vec();
    v.par_sort_unstable();
    v.dedup();
    v.len()
}

pub fn compute(soup: &[u8], tokens: Option<&[u64]>, epoch: u64, ops: u64) -> Metrics {
    let n = soup.len();
    let mut counts = [0u64; 256];
    for &b in soup {
        counts[b as usize] += 1;
    }
    let mut h0 = 0.0f64;
    for &c in counts.iter() {
        if c > 0 {
            let frac = c as f64 / n as f64;
            h0 -= frac * frac.log2();
        }
    }
    let bs = brotli_size(soup);
    let bpb = bs as f64 * 8.0 / n as f64;

    let mut order: Vec<usize> = (0..256).collect();
    order.sort_by(|&a, &b| (counts[b], b).cmp(&(counts[a], a)));
    let frequent = order
        .iter()
        .take(16)
        .map(|&i| (i as u8, counts[i] as f64 / n as f64))
        .collect();

    Metrics {
        epoch,
        h0,
        brotli_size: bs,
        brotli_bpb: bpb,
        higher_entropy: h0 - bpb,
        zero_frac: counts[0] as f64 / n as f64,
        unique_tokens: tokens.map(count_unique_tokens),
        frequent_bytes: frequent,
        ops,
    }
}

/// Serialize metrics as one JSONL line.
pub fn metrics_to_json(m: &Metrics, soup_hash: u64) -> String {
    let uniq = match m.unique_tokens {
        Some(u) => u.to_string(),
        None => "null".to_string(),
    };
    format!(
        concat!(
            "{{\"epoch\":{e},\"brotli_size\":{bs},\"brotli_bpb\":{bpb},",
            "\"h0\":{h0},\"higher_entropy\":{he},\"zero_frac\":{zf},",
            "\"unique_tokens\":{ut},\"ops\":{ops},\"soup_hash\":{sh}}}"
        ),
        e = m.epoch,
        bs = m.brotli_size,
        bpb = fmt(m.brotli_bpb),
        h0 = fmt(m.h0),
        he = fmt(m.higher_entropy),
        zf = fmt(m.zero_frac),
        ut = uniq,
        ops = m.ops,
        sh = soup_hash
    )
}

fn fmt(x: f64) -> String {
    format!("{x:.6}")
}
