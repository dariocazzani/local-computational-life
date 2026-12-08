//! `bff` — run, sweep, and inspect the BFF computational-life soup.

use std::fs;
use std::io::{self, Write};
use std::path::PathBuf;
use std::time::Instant;

use clap::{Parser, Subcommand};

use bff_core::lang::{self, PROG_LEN};
use bff_core::metrics;
use bff_core::soup::{self, Config, Soup, DEFAULT_MUTATION_PROB};
use bff_core::spatial::{SpatialConfig, SpatialSoup};

#[derive(Parser)]
#[command(name = "bff", about = "Computational life (arXiv 2406.19108) in Rust")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Run a primordial-soup simulation, streaming per-interval metrics.
    Run(RunArgs),
    /// Run a single BFF program on a 128-byte tape and show before/after.
    RunSingle {
        /// Program text: chars from []+-.,<>{} plus '0' for null.
        program: String,
        #[arg(long, default_value_t = 8192)]
        steps: usize,
    },
    /// Run many independent soups and estimate the state-transition rate.
    Sweep(SweepArgs),
    /// Run the §2.2 spatial (toroidal, radius-2 neighbourhood) soup.
    Spatial(SpatialArgs),
}

#[derive(clap::Args)]
struct RunArgs {
    #[arg(long, default_value_t = 0)]
    seed: u64,
    #[arg(long, default_value_t = 128 * 1024)]
    num: usize,
    #[arg(long, default_value_t = 16_384)]
    epochs: u64,
    /// Background mutation probability per byte per epoch.
    #[arg(long, default_value_t = DEFAULT_MUTATION_PROB)]
    mut_rate: f64,
    /// Emit metrics every this many epochs.
    #[arg(long, default_value_t = 64)]
    interval: u64,
    /// Write metrics as JSONL to this file ('-' = stdout).
    #[arg(long)]
    out: Option<PathBuf>,
    /// Maintain tracer tokens (unique-token transition detector).
    #[arg(long)]
    trace: bool,
    /// Substrate: bff (default) or subleq.
    #[arg(long, default_value = "bff")]
    backend: String,
    /// Directory for raw soup snapshots (for dashboard playback).
    #[arg(long)]
    snapshots: Option<PathBuf>,
    #[arg(long, default_value_t = 1024)]
    snapshot_interval: u64,
    /// Only print a final summary line.
    #[arg(short, long)]
    quiet: bool,
}

#[derive(clap::Args)]
struct SpatialArgs {
    #[arg(long, default_value_t = 240)]
    width: usize,
    #[arg(long, default_value_t = 135)]
    height: usize,
    #[arg(long, default_value_t = 0)]
    seed: u64,
    #[arg(long, default_value_t = 16_384)]
    epochs: u64,
    #[arg(long, default_value_t = 1.0 / (256.0 * 16.0))]
    mut_rate: f64,
    #[arg(long, default_value_t = 64)]
    interval: u64,
    #[arg(long)]
    out: Option<PathBuf>,
    #[arg(long)]
    trace: bool,
    #[arg(long)]
    snapshots: Option<PathBuf>,
    #[arg(long, default_value_t = 1024)]
    snapshot_interval: u64,
    #[arg(short, long)]
    quiet: bool,
}

#[derive(clap::Args)]
struct SweepArgs {
    #[arg(long, default_value_t = 100)]
    runs: usize,
    #[arg(long, default_value_t = 16_384)]
    epochs: u64,
    #[arg(long, default_value_t = 64)]
    interval: u64,
    #[arg(long, default_value_t = 256)]
    num: usize,
    #[arg(long, default_value_t = DEFAULT_MUTATION_PROB)]
    mut_rate: f64,
    /// CSV output path ('-' = stdout).
    #[arg(long, default_value = "-")]
    out: String,
    /// Substrate: bff (default) or subleq.
    #[arg(long, default_value = "bff")]
    backend: String,
}

fn main() {
    match Cli::parse().cmd {
        Cmd::Run(a) => run(a),
        Cmd::RunSingle { program, steps } => run_single(&program, steps),
        Cmd::Sweep(a) => sweep(a),
        Cmd::Spatial(a) => spatial(a),
    }
}

fn spatial(a: SpatialArgs) {
    let cfg = SpatialConfig {
        width: a.width,
        height: a.height,
        seed: a.seed,
        mutation_prob: soup::mutation_prob_from_f64(a.mut_rate),
        step_budget: lang::STEP_BUDGET,
        trace: a.trace,
        radius: 2,
    };
    let mut sim = SpatialSoup::new(cfg);
    if let Some(dir) = &a.snapshots {
        fs::create_dir_all(dir).expect("create snapshots dir");
    }
    let start = Instant::now();
    for epoch in 0..a.epochs {
        sim.epoch(epoch);
        let e = epoch + 1;
        if e % a.interval == 0 {
            let m = metrics::compute(&sim.soup, sim.tokens.as_deref(), e, sim.total_ops);
            if let Some(p) = &a.out {
                let mut w: Box<dyn Write> = if p.as_os_str() == "-" {
                    Box::new(io::stdout())
                } else {
                    Box::new(
                        fs::OpenOptions::new()
                            .create(true)
                            .append(true)
                            .open(p)
                            .expect("open out"),
                    )
                };
                writeln!(w, "{}", metrics::metrics_to_json(&m, sim.soup_hash())).ok();
            }
            if !a.quiet {
                eprintln!(
                    "epoch {e:>7}  h0={:.3}  he={:+.4}  brotli={}  uniq={:?}  zero={:.3}",
                    m.h0, m.higher_entropy, m.brotli_size, m.unique_tokens, m.zero_frac,
                );
            }
            if let Some(dir) = &a.snapshots {
                if e % a.snapshot_interval == 0 {
                    fs::write(dir.join(format!("{:09}.bin", e)), &sim.soup)
                        .expect("write snapshot");
                }
            }
        }
    }
    eprintln!(
        "done: {} epochs, {} ops, {:.1}s",
        a.epochs, sim.total_ops, start.elapsed().as_secs_f64()
    );
}

fn backend(name: &str) -> bff_core::soup::Backend {
    match name {
        "subleq" => bff_core::soup::Backend::RSubleq4,
        _ => bff_core::soup::Backend::Bff,
    }
}

fn run(a: RunArgs) {
    let cfg = Config {
        num_programs: a.num,
        seed: a.seed,
        mutation_prob: soup::mutation_prob_from_f64(a.mut_rate),
        step_budget: lang::STEP_BUDGET,
        trace: a.trace,
        backend: backend(a.backend.as_str()),
    };
    let mut sim = Soup::new(cfg);
    if let Some(dir) = &a.snapshots {
        fs::create_dir_all(dir).expect("create snapshots dir");
    }

    let mut out: Option<Box<dyn Write>> = match &a.out {
        Some(p) if p.as_os_str() == "-" => Some(Box::new(io::stdout())),
        Some(p) => Some(Box::new(
            fs::File::create(p).unwrap_or_else(|e| panic!("cannot create {}: {e}", p.display())),
        )),
        None => None,
    };

    let start = Instant::now();
    let mut last_report = Instant::now();
    for epoch in 0..a.epochs {
        let ops = sim.epoch(epoch);
        let e = epoch + 1;
        if e % a.interval == 0 {
            let m = metrics::compute(&sim.soup, sim.tokens.as_deref(), e, sim.total_ops);
            if let Some(w) = out.as_mut() {
                writeln!(w, "{}", metrics::metrics_to_json(&m, sim.soup_hash())).ok();
            }
            if !a.quiet {
                let el = last_report.elapsed().as_secs_f64();
                let mops = ops as f64 / el.max(1e-9) / 1e6;
                eprintln!(
                    "epoch {e:>7}  {mops:>9.1} MOps/s  h0={:.3}  he={:+.4}  brotli={}  uniq={:?}  zero={:.3}",
                    m.h0,
                    m.higher_entropy,
                    m.brotli_size,
                    m.unique_tokens,
                    m.zero_frac,
                );
                last_report = Instant::now();
            }
            if let Some(dir) = &a.snapshots {
                if e % a.snapshot_interval == 0 {
                    let path = dir.join(format!("{:09}.bin", e));
                    fs::write(&path, &sim.soup).expect("write snapshot");
                }
            }
        }
    }
    let el = start.elapsed().as_secs_f64();
    eprintln!(
        "done: {} epochs, {} total ops, {:.1}s ({:.1} MOps/s avg)",
        a.epochs,
        sim.total_ops,
        el,
        sim.total_ops as f64 / el / 1e6
    );
}

fn run_single(program: &str, steps: usize) {
    let parsed = lang::parse(program);
    assert!(parsed.len() <= PROG_LEN, "program longer than one tape");
    let mut tape = [0u8; 128];
    tape[..parsed.len()].copy_from_slice(&parsed);
    println!("before: {}", render(&tape));
    let ops = lang::evaluate(&mut tape, None, steps);
    println!("after:  {}", render(&tape));
    println!("ops: {ops} (budget {steps})");
}

/// Render a tape as a string: printable bytes as-is, null as '0', else '.'.
fn render(tape: &[u8]) -> String {
    tape.iter()
        .map(|&b| match b {
            0 => '0',
            b if b.is_ascii_graphic() => b as char,
            _ => '.',
        })
        .collect()
}

fn sweep(a: SweepArgs) {
    let mut sink: Box<dyn Write> = if a.out == "-" {
        Box::new(io::stdout())
    } else {
        Box::new(fs::File::create(&a.out).expect("create sweep out"))
    };
    writeln!(
        sink,
        "seed,transition_epoch,final_epoch,final_higher_entropy,final_unique_tokens,final_zero_frac"
    )
    .ok();

    let mut transitions = 0usize;
    for seed in 0..a.runs {
        let cfg = Config {
            num_programs: a.num,
            seed: seed as u64,
            mutation_prob: soup::mutation_prob_from_f64(a.mut_rate),
            step_budget: lang::STEP_BUDGET,
            trace: true,
            backend: backend(a.backend.as_str()),
        };
        let mut sim = Soup::new(cfg);
        // Heuristic transition detector: unique-token count collapses below
        // half of its first measurement (the paper's Fig. 1 signature).
        let mut baseline: Option<usize> = None;
        let mut transition: Option<u64> = None;
        let mut last = metrics::Metrics::default();
        let mut epoch = 0u64;
        while epoch < a.epochs {
            sim.epoch(epoch);
            epoch += 1;
            if epoch % a.interval == 0 {
                let m = metrics::compute(&sim.soup, sim.tokens.as_deref(), epoch, sim.total_ops);
                if let Some(u) = m.unique_tokens {
                    match baseline {
                        None => baseline = Some(u),
                        Some(b) if transition.is_none() && u * 2 < b => {
                            transition = Some(epoch);
                        }
                        _ => {}
                    }
                }
                last = m;
            }
        }
        // Life = the transition PERSISTS to the end of the run
        // (final complexity > 1 bit/byte). Transient cascades that recover
        // are pre-life; counting them was a known false positive.
        if last.higher_entropy > 1.0 {
            transitions += 1;
        }
        writeln!(
            sink,
            "{seed},{},{},{:.4},{:?},{:.4}",
            transition.map(|t| t.to_string()).unwrap_or_default(),
            epoch,
            last.higher_entropy,
            last.unique_tokens,
            last.zero_frac
        )
        .ok();
        eprintln!("seed {seed}: transition @ {transition:?}");
    }
    eprintln!(
        "sustained transition rate: {}/{} = {:.1}%",
        transitions,
        a.runs,
        100.0 * transitions as f64 / a.runs as f64
    );
}
