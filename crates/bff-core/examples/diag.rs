//! Diagnostic: inspect init distribution and soup state.
//! Run: cargo run -p bff-core --example diag

use bff_core::soup::{Config, Soup};

fn main() {
    let cfg = Config {
        num_programs: 4096,
        seed: 7,
        ..Default::default()
    };
    let sim = Soup::new(cfg);

    let mut counts = [0u64; 256];
    for &b in &sim.soup {
        counts[b as usize] += 1;
    }
    let n = sim.soup.len() as f64;
    let mut h0 = 0.0;
    for &c in counts.iter() {
        if c > 0 {
            let f = c as f64 / n;
            h0 -= f * f.log2();
        }
    }
    println!("init soup len={} h0={h0:.4} zeros={}", sim.soup.len(), counts[0]);
    println!("first tape: {:?}", &sim.soup[..64]);
    println!("nonzero byte count: {}", counts.iter().filter(|&&c| c > 0).count());

    // distinct tapes
    let mut set = std::collections::HashSet::new();
    for chunk in sim.soup.chunks(64) {
        set.insert(chunk.to_vec());
    }
    println!("distinct tapes at init: {}", set.len());

    // One epoch, then re-measure.
    let mut sim = sim;
    let ops = sim.epoch(0);
    let mut counts2 = [0u64; 256];
    for &b in &sim.soup {
        counts2[b as usize] += 1;
    }
    let mut h02 = 0.0;
    for &c in counts2.iter() {
        if c > 0 {
            let f = c as f64 / n;
            h02 -= f * f.log2();
        }
    }
    let mut set2 = std::collections::HashSet::new();
    for chunk in sim.soup.chunks(64) {
        set2.insert(chunk.to_vec());
    }
    println!(
        "after 1 epoch: ops={ops} h0={h02:.4} zeros={} distinct_tapes={}",
        counts2[0],
        set2.len()
    );
    println!("first tape now: {:?}", &sim.soup[..64]);
    let changed = sim.soup.iter().zip(std::iter::repeat(0u8)).count();
    let _ = changed;
}
