//! bff-dash: watch computational life arise.
//!
//! Design: the soup is the artifact; the chrome recedes. A dark, quiet
//! toolbar on top, vital-sign charts along the bottom, a zoomed close-up
//! and the dominant genome on the right, and the full soup filling the
//! center. One accent color — green — means "life".

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui;
use egui_plot::{Line, Plot};

use bff_core::lang::{op as bff_op, Op, STEP_BUDGET};
use bff_core::soup::{self, Config, Soup};
use bff_core::spatial::{SpatialConfig, SpatialSoup};

// ---------------------------------------------------------------- palette

const LIFE: egui::Color32 = egui::Color32::from_rgb(96, 205, 120);
const PRELIFE: egui::Color32 = egui::Color32::from_rgb(122, 156, 196);
const MUTED: egui::Color32 = egui::Color32::from_rgb(140, 140, 140);

/// Byte → RGB table, mirroring cubff `InitByteColors` (this is data color,
/// not chrome: loops green, +-/., purple, <>{} pink, null red, data gray).
fn byte_colors() -> Vec<egui::Color32> {
    (0..=u8::MAX)
        .map(|b| {
            let (r, g, bl) = match bff_op(b) {
                Op::LoopStart | Op::LoopEnd => (0, 192, 0),
                Op::Plus | Op::Minus | Op::Copy01 | Op::Copy10 => (200, 0, 200),
                Op::Dec0 | Op::Dec1 | Op::Inc0 | Op::Inc1 => (200, 128, 220),
                Op::Null => (255, 0, 0),
                _ => {
                    let v = 192 + (b as u16 / 4) as u8;
                    (v, v, v)
                }
            };
            egui::Color32::from_rgb(r, g, bl)
        })
        .collect()
}

fn glyph(b: u8) -> char {
    match b {
        0 => '0',
        b if (b as char).is_ascii_graphic() => b as char,
        _ => '·',
    }
}

// ---------------------------------------------------------------- worker

struct WorkerState {
    epoch: u64,
    num: usize,
    soup: Vec<u8>,
    he: Vec<[f64; 2]>,
    uniq: Vec<[f64; 2]>,
    zero: Vec<[f64; 2]>,
    h0: Vec<[f64; 2]>,
}

struct RunHandle {
    stop: Arc<AtomicBool>,
    pause: Arc<AtomicBool>,
    state: Arc<Mutex<WorkerState>>,
}

fn spawn_run(
    num: usize,
    seed: u64,
    mut_rate: f64,
    trace: bool,
    spatial: bool,
    grid_w: usize,
    grid_h: usize,
    interval: u64,
    render_every: u64,
) -> RunHandle {
    let stop = Arc::new(AtomicBool::new(false));
    let pause = Arc::new(AtomicBool::new(false));
    let state = Arc::new(Mutex::new(WorkerState {
        epoch: 0,
        num,
        soup: vec![0; num * 64],
        he: Vec::new(),
        uniq: Vec::new(),
        zero: Vec::new(),
        h0: Vec::new(),
    }));

    let (w_stop, w_pause, w_state) = (stop.clone(), pause.clone(), state.clone());
    std::thread::spawn(move || {
        let mp = soup::mutation_prob_from_f64(mut_rate);
        let mut epoch = 0u64;
        while !w_stop.load(Relaxed) {
            if w_pause.load(Relaxed) {
                std::thread::sleep(Duration::from_millis(50));
                continue;
            }
            if spatial {
                let cfg = SpatialConfig {
                    width: grid_w,
                    height: num / grid_w,
                    seed,
                    mutation_prob: mp,
                    step_budget: STEP_BUDGET,
                    trace,
                    radius: 2,
                };
                let mut sim = SpatialSoup::new(cfg);
                while !w_stop.load(Relaxed) {
                    if w_pause.load(Relaxed) {
                        std::thread::sleep(Duration::from_millis(50));
                        continue;
                    }
                    sim.epoch(epoch);
                    epoch += 1;
                    if epoch % interval == 0 {
                        let m = bff_core::metrics::compute(
                            &sim.soup,
                            sim.tokens.as_deref(),
                            epoch,
                            sim.total_ops,
                        );
                        if let Ok(mut st) = w_state.lock() {
                            st.he.push([epoch as f64, m.higher_entropy]);
                            st.zero.push([epoch as f64, m.zero_frac]);
                            st.h0.push([epoch as f64, m.h0]);
                            if let Some(u) = m.unique_tokens {
                                st.uniq.push([epoch as f64, u as f64]);
                            }
                        }
                    }
                    if epoch % render_every == 0 {
                        if let Ok(mut st) = w_state.lock() {
                            st.epoch = epoch;
                            st.soup.copy_from_slice(&sim.soup);
                        }
                    }
                }
            } else {
                let cfg = Config {
                    num_programs: num,
                    seed,
                    mutation_prob: mp,
                    step_budget: STEP_BUDGET,
                    trace,
                    backend: Default::default(),
                };
                let mut sim = Soup::new(cfg);
                while !w_stop.load(Relaxed) {
                    if w_pause.load(Relaxed) {
                        std::thread::sleep(Duration::from_millis(50));
                        continue;
                    }
                    sim.epoch(epoch);
                    epoch += 1;
                    if epoch % interval == 0 {
                        let m = bff_core::metrics::compute(
                            &sim.soup,
                            sim.tokens.as_deref(),
                            epoch,
                            sim.total_ops,
                        );
                        if let Ok(mut st) = w_state.lock() {
                            st.he.push([epoch as f64, m.higher_entropy]);
                            st.zero.push([epoch as f64, m.zero_frac]);
                            st.h0.push([epoch as f64, m.h0]);
                            if let Some(u) = m.unique_tokens {
                                st.uniq.push([epoch as f64, u as f64]);
                            }
                        }
                    }
                    if epoch % render_every == 0 {
                        if let Ok(mut st) = w_state.lock() {
                            st.epoch = epoch;
                            st.soup.copy_from_slice(&sim.soup);
                        }
                    }
                }
            }
        }
    });

    RunHandle {
        stop,
        pause,
        state,
    }
}

// ---------------------------------------------------------------- replay

struct Replay {
    he: Vec<[f64; 2]>,
    uniq: Vec<[f64; 2]>,
    zero: Vec<[f64; 2]>,
    h0: Vec<[f64; 2]>,
    snapshots: Vec<(u64, Vec<u8>)>,
    idx: usize,
    num: usize,
}

fn json_field(line: &str, key: &str) -> Option<f64> {
    let pat = format!("\"{key}\":");
    let rest = line.find(&pat)? + pat.len();
    let rest = &line[rest..];
    let end = rest
        .find(|c: char| c == ',' || c == '}')
        .unwrap_or(rest.len());
    rest[..end].trim().parse().ok()
}

fn load_replay(jsonl: &str, snap_dir: &str) -> Result<Replay, String> {
    let text = std::fs::read_to_string(jsonl)
        .map_err(|e| format!("metrics file `{jsonl}`: {e}"))?;
    let mut r = Replay {
        he: Vec::new(),
        uniq: Vec::new(),
        zero: Vec::new(),
        h0: Vec::new(),
        snapshots: Vec::new(),
        idx: 0,
        num: 0,
    };
    for line in text.lines() {
        if !line.starts_with('{') {
            continue;
        }
        let e = json_field(line, "epoch").ok_or("malformed JSONL line")? as u64;
        if let Some(v) = json_field(line, "higher_entropy") {
            r.he.push([e as f64, v]);
        }
        if let Some(v) = json_field(line, "zero_frac") {
            r.zero.push([e as f64, v]);
        }
        if let Some(v) = json_field(line, "h0") {
            r.h0.push([e as f64, v]);
        }
        if let Some(v) = json_field(line, "unique_tokens") {
            r.uniq.push([e as f64, v]);
        }
    }
    let mut snaps: Vec<(u64, Vec<u8>)> = std::fs::read_dir(snap_dir)
        .map_err(|e| format!("snapshots dir `{snap_dir}`: {e}"))?
        .filter_map(|ent| {
            let p = ent.ok()?.path();
            let epoch: u64 = p.file_stem()?.to_str()?.parse().ok()?;
            let bytes = std::fs::read(&p).ok()?;
            Some((epoch, bytes))
        })
        .collect();
    snaps.sort();
    r.num = snaps.first().map(|(_, b)| b.len() / 64).unwrap_or(0);
    r.snapshots = snaps;
    Ok(r)
}

// ---------------------------------------------------------------- story

/// The emergence moment: first sample where complexity jumps sharply.
fn detect_transition(he: &[[f64; 2]]) -> Option<f64> {
    for w in he.windows(2) {
        if w[1][1] > 1.0 && w[1][1] - w[0][1] > 0.3 {
            return Some(w[1][0]);
        }
    }
    None
}

/// Most frequent 64-byte tape and how many tapes share it.
fn dominant_tape(soup: &[u8]) -> ([u8; 64], usize) {
    let mut counts: HashMap<[u8; 8], usize> = HashMap::new();
    let mut tapes: HashMap<[u8; 8], [u8; 64]> = HashMap::new();
    for chunk in soup.chunks(64) {
        let mut key = [0u8; 8];
        key.copy_from_slice(&chunk[..8]);
        *counts.entry(key).or_insert(0) += 1;
        tapes.entry(key).or_insert_with(|| chunk.try_into().unwrap());
    }
    let mut best_key = [0u8; 8];
    let mut best_n = 0usize;
    for (k, &c) in counts.iter() {
        if c > best_n {
            best_n = c;
            best_key = *k;
        }
    }
    (tapes[&best_key], best_n)
}

// ---------------------------------------------------------------- rendering

#[allow(clippy::too_many_arguments)]
/// FNV-1a over a tape, for genome-family grouping.
fn fnv64(t: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in t {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

fn hsv_rgb(h: f32, s: f32, v: f32) -> egui::Color32 {
    let i = (h * 6.0).floor() % 6.0;
    let f = h * 6.0 - i;
    let p = v * (1.0 - s);
    let q = v * (1.0 - f * s);
    let t = v * (1.0 - (1.0 - f) * s);
    let (r, g, b) = match i as u32 {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    egui::Color32::from_rgb((r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8)
}

/// Solid-square view (paper Fig. 8): each tape is one coloured square, tinted
/// by genome family — clonal territories and competing lineages pop out.
fn render_family(
    ctx: &egui::Context,
    key: &str,
    tex: &mut Option<egui::TextureHandle>,
    size_out: &mut [usize; 2],
    soup: &[u8],
    num: usize,
    width: usize,
    block: usize,
) {
    let mut counts: std::collections::HashMap<u64, usize> = std::collections::HashMap::new();
    for p in 0..num {
        *counts.entry(fnv64(&soup[p * 64..p * 64 + 64])).or_insert(0) += 1;
    }
    let mut fams: Vec<(u64, usize)> = counts.into_iter().collect();
    fams.sort_by(|a, b| b.1.cmp(&a.1));
    fams.truncate(48);
    let pal: Vec<egui::Color32> = (0..fams.len())
        .map(|r| hsv_rgb((r as f32 * 0.61803398875) % 1.0, 0.62, 0.95))
        .collect();
    let mut fam_of = std::collections::HashMap::new();
    for (r, &(fh, _)) in fams.iter().enumerate() {
        fam_of.insert(fh, r);
    }
    let rows = num.div_ceil(width);
    let mut img = egui::ColorImage::new(
        [width * block, rows * block],
        egui::Color32::from_rgb(10, 10, 12),
    );
    for p in 0..num {
        let h = fnv64(&soup[p * 64..p * 64 + 64]);
        let col = match fam_of.get(&h) {
            Some(&r) => pal[r],
            // Unique tape: muted per-tape hue so pre-life reads as a
            // confetti field, not a broken empty screen.
            None => hsv_rgb((h as f32 / u64::MAX as f32) % 1.0, 0.28, 0.42),
        };
        let bx = (p % width) * block;
        let by = (p / width) * block;
        for dy in 0..block {
            for dx in 0..block {
                img.pixels[bx + dx + (by + dy) * width * block] = col;
            }
        }
    }
    size_out[0] = width * block;
    size_out[1] = rows * block;
    let opts = egui::TextureOptions::NEAREST;
    match tex {
        Some(t) => t.set(img.clone(), opts),
        None => *tex = Some(ctx.load_texture(key, img, opts)),
    }
}

fn render_grid(
    ctx: &egui::Context,
    tex_key: &str,
    tex: &mut Option<egui::TextureHandle>,
    size_out: &mut [usize; 2],
    soup: &[u8],
    num: usize,
    width: usize,
    block: usize,
    colors: &[egui::Color32],
) {
    if soup.len() != num * 64 || num == 0 {
        return;
    }
    let rows = num.div_ceil(width);
    let prog_h = 8 * block;
    let size = [width * block, rows * prog_h];
    let mut buf = vec![egui::Color32::BLACK; size[0] * size[1]];
    for (p, prog) in soup.chunks(64).enumerate() {
        let bx = (p % width) * block;
        let by = (p / width) * prog_h;
        for (j, &b) in prog.iter().enumerate() {
            let x = bx + (j % 8) * block;
            let y = by + (j / 8) * block;
            for dy in 0..block {
                for dx in 0..block {
                    if x + dx < size[0] && y + dy < size[1] {
                        buf[(y + dy) * size[0] + x + dx] = colors[b as usize];
                    }
                }
            }
        }
    }
    let img = egui::ColorImage {
        size,
        pixels: buf,
    };
    match tex.take() {
        Some(mut t) => {
            t.set(img, egui::TextureOptions::NEAREST);
            *tex = Some(t);
        }
        None => {
            let t = ctx.load_texture(tex_key, img, egui::TextureOptions::NEAREST);
            *tex = Some(t);
        }
    }
    *size_out = size;
}

// ---------------------------------------------------------------- app

/// Repo root, derived from the executable's location
/// (<root>/target/release/bff-dash), so relative data paths work no matter
/// where the app is launched from.
fn repo_root() -> std::path::PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        // <root>/target/<profile>/bff-dash  ->  <root>
        if let Some(root) = exe.parent().and_then(|p| p.parent()).and_then(|p| p.parent()) {
            return root.to_path_buf();
        }
    }
    std::path::PathBuf::from(".")
}

struct App {
    replay_mode: bool,
    spatial: bool,
    grid_w: usize,
    grid_h: usize,
    color_family: bool,
    rendered_family: bool,
    // live config
    num: usize,
    seed: u64,
    mut_rate: f64,
    trace: bool,
    // live state
    handle: Option<RunHandle>,
    paused: bool,
    // rendering
    tex: Option<egui::TextureHandle>,
    tex_close: Option<egui::TextureHandle>,
    img_size: [usize; 2],
    close_size: [usize; 2],
    rendered_epoch: u64,
    colors: Vec<egui::Color32>,
    // replay
    replay: Option<Replay>,
    jsonl_path: String,
    snap_dir: String,
    replay_err: Option<String>,
    // story
    transition: Option<f64>,
    alive: bool,
    help_open: bool,
    // soup view
    zoom: u32,
    rendered_zoom: u32,
    // replay transport
    replay_play: bool,
    last_advance: Instant,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        // Quiet dark chrome.
        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = egui::Color32::from_rgb(18, 20, 24);
        visuals.window_fill = egui::Color32::from_rgb(24, 27, 32);
        visuals.faint_bg_color = egui::Color32::from_rgb(30, 33, 39);
        cc.egui_ctx.set_visuals(visuals);
        cc.egui_ctx.all_styles_mut(|s| {
            s.spacing.item_spacing = egui::vec2(10.0, 6.0);
            if let Some(t) = s.text_styles.get_mut(&egui::TextStyle::Body) {
                t.size = 15.0;
            }
            if let Some(t) = s.text_styles.get_mut(&egui::TextStyle::Monospace) {
                t.size = 14.0;
            }
        });
        Self {
            replay_mode: false,
            spatial: false,
            grid_w: 240,
            grid_h: 135,
            color_family: false,
            rendered_family: false,
            num: 32_768,
            seed: 0,
            mut_rate: bff_core::soup::DEFAULT_MUTATION_PROB,
            trace: true,
            handle: None,
            paused: false,
            tex: None,
            tex_close: None,
            img_size: [0, 0],
            close_size: [0, 0],
            rendered_epoch: u64::MAX,
            colors: byte_colors(),
            replay: None,
            jsonl_path: repo_root().join("data/demo.jsonl").display().to_string(),
            snap_dir: repo_root().join("data/snaps-demo").display().to_string(),
            replay_err: None,
            transition: None,
            alive: false,
            help_open: false,
            zoom: 3,
            rendered_zoom: 0,
            replay_play: false,
            last_advance: Instant::now(),
        }
    }

    /// Top toolbar: identity, mode, controls. Everything else recedes.
    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("Computational Life")
                        .strong()
                        .size(17.0),
                );
                ui.add_space(14.0);
                // Mode switch.
                if ui
                    .selectable_label(!self.replay_mode && !self.spatial, "Live")
                    .clicked()
                {
                    self.replay_mode = false;
                    self.spatial = false;
                }
                if ui.selectable_label(self.spatial, "Spatial").clicked() {
                    self.replay_mode = false;
                    self.spatial = true;
                }
                if ui.selectable_label(self.replay_mode, "Replay").clicked() {
                    self.replay_mode = true;
                    self.spatial = false;
                }
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Help").clicked() {
                    self.help_open = !self.help_open;
                }
                ui.add_space(6.0);
                if !self.replay_mode {
                    if self.handle.is_none() {
                        if ui.button("Start").clicked() {
                            if self.spatial {
                                self.num = self.grid_w * self.grid_h;
                            }
                            self.handle = Some(spawn_run(
                                self.num,
                                self.seed,
                                self.mut_rate,
                                self.trace,
                                self.spatial,
                                self.grid_w,
                                self.grid_h,
                                16,
                                8,
                            ));
                            self.paused = false;
                            self.rendered_epoch = u64::MAX;
                            self.transition = None;
                        }
                    } else if ui
                        .button(if self.paused { "Resume" } else { "Pause" })
                        .clicked()
                    {
                        self.paused = !self.paused;
                        if let Some(h) = &self.handle {
                            h.pause.store(self.paused, Relaxed);
                        }
                    }
                    if ui.button("Stop").clicked()
                    {
                        if let Some(h) = self.handle.take() {
                            h.stop.store(true, Relaxed);
                        }
                        self.paused = false;
                    }
                } else {
                    if ui.button("Load recording").clicked() {
                        self.replay_err = None;
                        match load_replay(&self.jsonl_path, &self.snap_dir) {
                            Ok(r) => {
                                self.replay = Some(r);
                                self.rendered_epoch = u64::MAX;
                                self.transition = None;
                            }
                            Err(e) => self.replay_err = Some(e),
                        }
                    }
                    ui.label("Snapshots");
                    ui.text_edit_singleline(&mut self.snap_dir);
                    ui.label("Metrics");
                    ui.text_edit_singleline(&mut self.jsonl_path);
                }
            });
        });
        if let Some(err) = &self.replay_err {
            ui.colored_label(egui::Color32::from_rgb(230, 100, 90), err);
        }
        if self.replay_mode {
            ui.separator();
            ui.horizontal(|ui| {
                if let Some(r) = &mut self.replay {
                    if !r.snapshots.is_empty() {
                        if ui
                            .button(if self.replay_play { "Pause" } else { "Play" })
                            .clicked()
                        {
                            self.replay_play = !self.replay_play;
                            self.last_advance = Instant::now();
                        }
                        ui.label(format!(
                            "epoch {} of {}",
                            r.snapshots[r.idx].0,
                            r.snapshots.last().map(|s| s.0).unwrap_or(0)
                        ));
                        ui.add(
                            egui::Slider::new(
                                &mut r.idx,
                                0..=r.snapshots.len().saturating_sub(1),
                            )
                            .text("time"),
                        );
                        ui.label(
                            egui::RichText::new("arrows step · space plays")
                                .small()
                                .color(MUTED),
                        );
                    } else {
                        ui.label("No recording loaded — set the paths above and click Load recording.");
                    }
                } else {
                    ui.label("No recording loaded — set the paths above and click Load recording.");
                }
            });
        }
    }

    /// One-line colour TL;DR so the canvas is self-explanatory.
    fn legend(ui: &mut egui::Ui, spatial: bool, family: bool) {
        ui.horizontal_wrapped(|ui| {
            if family {
                ui.label(
                    egui::RichText::new("bright block")
                        .color(LIFE)
                        .strong(),
                );
                ui.label(
                    egui::RichText::new("= clonal lineage (identical genomes)")
                        .small()
                        .color(MUTED),
                );
                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new("dim block")
                        .color(egui::Color32::from_rgb(90, 90, 105))
                        .strong(),
                );
                ui.label(
                    egui::RichText::new("= unique program")
                        .small()
                        .color(MUTED),
                );
            } else {
                let swatch = |ui: &mut egui::Ui, col: egui::Color32, what: &str| {
                    ui.label(egui::RichText::new("█").color(col).size(13.0));
                    ui.label(egui::RichText::new(what).small().color(MUTED));
                    ui.add_space(6.0);
                };
                swatch(ui, egui::Color32::from_rgb(0, 192, 0), "loops [ ]");
                swatch(
                    ui,
                    egui::Color32::from_rgb(200, 0, 200),
                    "edits + - . ,",
                );
                swatch(
                    ui,
                    egui::Color32::from_rgb(200, 128, 220),
                    "moves < > { }",
                );
                swatch(ui, egui::Color32::from_rgb(255, 0, 0), "empty");
                swatch(ui, egui::Color32::from_rgb(192, 192, 192), "data byte");
                if spatial {
                    ui.label(
                        egui::RichText::new("· grid wraps like Pac-Man")
                            .small()
                            .color(MUTED),
                    );
                }
            }
        });
    }

    /// A coloured section header with a rule, for the settings panel.
    fn section(ui: &mut egui::Ui, title: &str) {
        ui.horizontal(|ui| {
            ui.colored_label(
                PRELIFE,
                egui::RichText::new(title.to_uppercase())
                    .strong()
                    .size(12.0),
            );
            ui.separator();
        });
        ui.add_space(5.0);
    }

    /// The status strip above the canvas: the story so far, in one line.
    fn status(&self, ui: &mut egui::Ui, epoch: u64, has_data: bool) {
        if has_data {
            if let Some(t) = self.transition.filter(|_| self.alive) {
                ui.colored_label(
                    LIFE,
                    format!(
                        "Life emerged at epoch {t:.0}. A self-replicator is taking \
                         over the soup — watch it become striped with clones."
                    ),
                );
            } else if self.alive {
                ui.colored_label(
                    LIFE,
                    format!(
                        "Life · epoch {epoch}. A self-replicator is taking \
                         over the soup — watch it become striped with clones."
                    ),
                );
            } else {
                ui.colored_label(
                    PRELIFE,
                    format!(
                        "Pre-life · epoch {epoch}. Random programs interacting; no \
                         self-replication yet."
                    ),
                );
            }
        }
    }

    /// Help window (opened from the toolbar), not a permanent panel.
    fn help_window(&mut self, ctx: &egui::Context) {
        let mut open = self.help_open;
        let w = egui::Window::new("help")
            .id(egui::Id::new("help"))
            .default_width(560.0)
            .resizable(false)
            .open(&mut open);
        w.show(ctx, |ui| {
            ui.label(
                egui::RichText::new("What you are looking at")
                    .strong()
                    .size(16.0),
            );
            ui.add_space(4.0);
            ui.label(
                "This is a soup of tiny programs. Each row of dots is one program, \
                 64 characters long.",
            );
            ui.add_space(8.0);
            ui.label("The colors mean:");
            for (text, col) in [
                ("[ ]   loops", egui::Color32::from_rgb(0, 192, 0)),
                ("+ - . ,   edit and copy characters", egui::Color32::from_rgb(200, 0, 200)),
                ("< > { }   move the read and write heads", egui::Color32::from_rgb(200, 128, 220)),
                ("0   empty cells", egui::Color32::from_rgb(255, 0, 0)),
                ("other   inert data", egui::Color32::GRAY),
            ] {
                ui.colored_label(col, text);
            }
            ui.add_space(8.0);
            ui.label(
                "Every tick (an epoch), random pairs of programs meet: each runs the \
                 other's code on a shared 128-character tape and they overwrite each \
                 other. There are no goals and no fitness, only interaction. Mostly \
                 nothing happens. But sometimes a program accidentally learns to copy \
                 itself, and then it spreads like an epidemic:",
            );
            ui.add_space(4.0);
            ui.label("· soup complexity jumps — the arrangement stops being random");
            ui.label("· genetic diversity collapses — a few genomes come to dominate");
            ui.label("· the soup becomes striped with clones of the winner");
            ui.add_space(4.0);
            ui.label(
                "That jump is the moment life begins. It is exactly the phenomenon \
                 studied in the paper “Computational Life” (2024): self-replicating \
                 programs emerging from simple interaction, with no fitness landscape.",
            );
        });
        self.help_open = open;
    }

    fn plot(
        &self,
        ui: &mut egui::Ui,
        id: &str,
        title: &str,
        subtitle: &str,
        pts: &[[f64; 2]],
        marker: Option<f64>,
        size: egui::Vec2,
    ) {
        if pts.is_empty() {
            ui.add_sized(size, egui::Label::new(""));
            return;
        }
        ui.vertical(|ui| {
            ui.label(egui::RichText::new(title).strong());
            ui.label(egui::RichText::new(subtitle).small().color(MUTED));
            Plot::new(id)
                .width(size.x)
                .height(size.y)
                .show(ui, |plot_ui| {
                plot_ui.line(Line::new(pts.to_vec()).name(title));
                if let Some(mx) = marker {
                    let ymax = pts.iter().map(|p| p[1]).fold(0.0f64, f64::max);
                    plot_ui.line(
                        Line::new(vec![[mx, 0.0], [mx, ymax]])
                            .name("first life")
                            .color(LIFE)
                            .width(2.0f32),
                    );
                }
            });
        });
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::TopBottomPanel::top("toolbar").show(ctx, |ui| self.toolbar(ui));

        // Hyperparams live here, out of the toolbar: named sections in
        // cards so the controls explain themselves.
        if !self.replay_mode {
            egui::SidePanel::right("experiment")
                .default_width(300.0)
                .resizable(true)
                .show(ctx, |ui| {
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new("Experiment").strong().size(18.0));
                    ui.add_space(10.0);
                    Self::section(ui, "Environment");
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        if self.spatial {
                            ui.label(egui::RichText::new("Grid width").size(15.0));
                            ui.add(
                                egui::DragValue::new(&mut self.grid_w)
                                    .speed(1)
                                    .range(64..=512),
                            );
                            ui.label(
                                egui::RichText::new("× 135 rows · toroidal wrap")
                                    .small()
                                    .color(MUTED),
                            );
                            ui.checkbox(&mut self.color_family, "Color by genome");
                        } else {
                            ui.label(egui::RichText::new("Tapes").size(15.0));
                            ui.add(
                                egui::DragValue::new(&mut self.num)
                                    .speed(4096)
                                    .range(2048..=131_072),
                            );
                            ui.label(
                                egui::RichText::new("programs in the soup")
                                    .small()
                                    .color(MUTED),
                            );
                        }
                    });
                    ui.add_space(8.0);
                    Self::section(ui, "Chemistry");
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        ui.label(egui::RichText::new("Seed").size(15.0));
                        ui.add(egui::DragValue::new(&mut self.seed).speed(1));
                        ui.label(
                            egui::RichText::new("same seed ⇒ same universe")
                                .small()
                                .color(MUTED),
                        );
                        ui.add_space(4.0);
                        ui.label(egui::RichText::new("Mutation rate").size(15.0));
                        ui.add(
                            egui::DragValue::new(&mut self.mut_rate)
                                .speed(0.0000_1)
                                .range(0.0..=0.01),
                        );
                        if ui
                            .button(egui::RichText::new("ablation: 0").small())
                            .on_hover_text(
                                "Set mutation to zero — the paper's strongest claim: \
                                 replicators arise from self-modification alone",
                            )
                            .clicked()
                        {
                            self.mut_rate = 0.0;
                        }
                        ui.label(
                            egui::RichText::new("per-byte chance during each interaction")
                                .small()
                                .color(MUTED),
                        );
                    });
                    ui.add_space(8.0);
                    Self::section(ui, "Instruments");
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        ui.checkbox(&mut self.trace, "Trace tokens");
                        ui.label(
                            egui::RichText::new("records lineage; enables the \
                                                 diversity chart")
                                .small()
                                .color(MUTED),
                        );
                    });
                });
        }

        // Keyboard transport in replay: arrows step, space toggles play.
        if self.replay_mode {
            if ctx.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
                if let Some(r) = &mut self.replay {
                    if r.idx + 1 < r.snapshots.len() {
                        r.idx += 1;
                        self.rendered_epoch = u64::MAX;
                    }
                }
            }
            if ctx.input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
                if let Some(r) = &mut self.replay {
                    r.idx = r.idx.saturating_sub(1);
                    self.rendered_epoch = u64::MAX;
                }
            }
            if ctx.input(|i| i.key_pressed(egui::Key::Space)) {
                self.replay_play = !self.replay_play;
                self.last_advance = Instant::now();
            }
            if self.replay_play
                && self.last_advance.elapsed() > Duration::from_millis(120)
            {
                if let Some(r) = &mut self.replay {
                    if r.idx + 1 < r.snapshots.len() {
                        r.idx += 1;
                        self.rendered_epoch = u64::MAX;
                        self.last_advance = Instant::now();
                    } else {
                        self.replay_play = false;
                    }
                }
            }
        }

        // Gather what the canvas and charts show this frame.
        let mut soup_view: Option<(Vec<u8>, usize, u64)> = None;
        let mut he: Vec<[f64; 2]> = Vec::new();
        let mut uniq: Vec<[f64; 2]> = Vec::new();
        let mut zero: Vec<[f64; 2]> = Vec::new();
        let mut h0: Vec<[f64; 2]> = Vec::new();

        if self.replay_mode {
            if let Some(r) = &self.replay {
                if !r.snapshots.is_empty() {
                    let (e, soup) = r.snapshots[r.idx].clone();
                    soup_view = Some((soup, r.num, e));
                }
                he = r.he.clone();
                uniq = r.uniq.clone();
                zero = r.zero.clone();
                h0 = r.h0.clone();
            }
        } else if let Some(h) = &self.handle {
            if let Ok(st) = h.state.try_lock() {
                soup_view = Some((st.soup.clone(), st.num, st.epoch));
                he = st.he.clone();
                uniq = st.uniq.clone();
                zero = st.zero.clone();
                h0 = st.h0.clone();
            }
        }

        if !he.is_empty() {
            self.transition = detect_transition(&he).or(self.transition);
            self.alive = he.last().map_or(false, |w| w[1] > 1.0);
        }

        // Charts along the bottom: one row, four equal-width plots, fixed
        // strip height (no divider to fight with).
        egui::TopBottomPanel::bottom("charts")
            .exact_height(240.0)
            .show(ctx, |ui| {
                let pw = (ui.available_width() / 4.0 - 12.0).max(120.0);
                let size = egui::vec2(pw, 170.0);
                ui.horizontal_top(|ui| {
                    self.plot(
                        ui,
                        "he",
                        "Soup complexity",
                        "jumps when self-replicators emerge",
                        &he,
                        self.transition,
                        size,
                    );
                    self.plot(
                        ui,
                        "uniq",
                        "Genetic diversity",
                        "collapses when one genome dominates",
                        &uniq,
                        self.transition,
                        size,
                    );
                    self.plot(
                        ui,
                        "zero",
                        "Empty cells",
                        "fraction of the soup that is zero",
                        &zero,
                        None,
                        size,
                    );
                    self.plot(
                        ui,
                        "h0",
                        "Byte variety",
                        "Shannon entropy of byte values",
                        &h0,
                        None,
                        size,
                    );
                });
            });

        // Right sidebar: close-up + dominant genome.
        if soup_view.is_some() {
            egui::SidePanel::right("side")
                .resizable(true)
                .default_width(380.0)
                .show(ctx, |ui| {
                    if let Some((soup, num, epoch)) = &soup_view {
                        let (soup, num, epoch) = (soup.clone(), *num, *epoch);
                        ui.label(egui::RichText::new("Close-up").strong());
                        ui.label(
                            egui::RichText::new("The first 64 programs, one character per dot.")
                                .small()
                                .color(MUTED),
                        );
                        let n_close = num.min(64);
                        let key = format!("close{epoch}");
                        if epoch != self.rendered_epoch || self.tex_close.is_none() {
                            render_grid(
                                ctx,
                                &key,
                                &mut self.tex_close,
                                &mut self.close_size,
                                &soup[..n_close * 64],
                                n_close,
                                16,
                                12,
                                &self.colors,
                            );
                        }
                        if let Some(t) = &self.tex_close {
                            let w = self.close_size[0] as f32;
                            let h = self.close_size[1] as f32;
                            ui.add(egui::Image::from_texture(t).fit_to_exact_size(egui::vec2(w, h)));
                        }
                        ui.add_space(10.0);
                        ui.label(egui::RichText::new("Dominant genome").strong());
                        let (tape, n) = dominant_tape(&soup);
                        let pct = 100.0 * n as f64 / num as f64;
                        ui.label(format!(
                            "The most common program appears on {n} of {num} tapes ({pct:.1}%).",
                        ));
                        ui.horizontal_wrapped(|ui| {
                            for &b in &tape {
                                let col = self.colors[b as usize];
                                ui.colored_label(
                                    col,
                                    egui::RichText::new(glyph(b).to_string())
                                        .monospace()
                                        .size(17.0),
                                );
                            }
                        });
                    }
                });
        }

        // Center: the soup itself, with a zoom control.
        egui::CentralPanel::default().show(ctx, |ui| {
            Self::legend(ui, self.spatial, self.color_family);
            if let Some((soup, num, epoch)) = soup_view {
                ui.horizontal(|ui| {
                    self.status(ui, epoch, true);
                    ui.with_layout(
                        egui::Layout::right_to_left(egui::Align::Center),
                        |ui| {
                            ui.label("Zoom");
                            ui.add(
                                egui::DragValue::new(&mut self.zoom)
                                    .range(1..=8)
                                    .speed(1),
                            );
                        },
                    );
                });
                let gw = if self.spatial { self.grid_w } else { 0 };
                if epoch != self.rendered_epoch
                    || self.zoom != self.rendered_zoom
                    || self.tex.is_none()
                    || self.color_family != self.rendered_family
                {
                    if self.color_family && gw > 0 {
                        render_family(
                            ctx,
                            "soup",
                            &mut self.tex,
                            &mut self.img_size,
                            &soup,
                            num,
                            gw,
                            self.zoom as usize,
                        );
                    } else {
                        render_grid(
                            ctx,
                            "soup",
                            &mut self.tex,
                            &mut self.img_size,
                            &soup,
                            num,
                            if gw > 0 { gw } else { num.min(1024) },
                            self.zoom as usize,
                            &self.colors,
                        );
                    }
                    self.rendered_epoch = epoch;
                    self.rendered_zoom = self.zoom;
                    self.rendered_family = self.color_family;
                }
                if let Some(t) = &self.tex {
                    let w = self.img_size[0] as f32;
                    let h = self.img_size[1] as f32;
                    let (dw, dh) = if self.spatial {
                        let avail = ui.available_width();
                        let scale = (avail / w).clamp(0.25, 8.0);
                        (w * scale, h * scale)
                    } else {
                        (w, h)
                    };
                    egui::ScrollArea::both()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.add(egui::Image::from_texture(t).fit_to_exact_size(egui::vec2(dw, dh)));
                        });
                }
            } else {
                // Empty state: teach the interface, invite the first action.
                ui.centered_and_justified(|ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space(60.0);
                        ui.label(
                            egui::RichText::new("Computational Life")
                                .strong()
                                .size(28.0),
                        );
                        ui.add_space(10.0);
                        ui.label(
                            egui::RichText::new(
                                "A soup of random programs. Press Start and watch \
                                 self-replicators arise.",
                            )
                            .size(15.0),
                        );
                        ui.add_space(24.0);
                        if !self.replay_mode {
                            if ui
                                .add_sized([160.0, 40.0], egui::Button::new("Start"))
                                .clicked()
                            {
                                if self.spatial {
                                    self.num = self.grid_w * self.grid_h;
                                }
                                self.handle = Some(spawn_run(
                                    self.num,
                                    self.seed,
                                    self.mut_rate,
                                    self.trace,
                                    self.spatial,
                                    self.grid_w,
                                    self.grid_h,
                                    16,
                                    8,
                                ));
                                self.paused = false;
                                self.rendered_epoch = u64::MAX;
                                self.transition = None;
                            }
                        } else if self.replay.is_none() {
                            if ui.button("Load recording").clicked() {
                                self.replay_err = None;
                                match load_replay(&self.jsonl_path, &self.snap_dir) {
                                    Ok(r) => {
                                        self.replay = Some(r);
                                        self.rendered_epoch = u64::MAX;
                                        self.transition = None;
                                    }
                                    Err(e) => self.replay_err = Some(e),
                                }
                            }
                        }
                        ui.add_space(16.0);
                        ui.label(
                            egui::RichText::new(
                                "Life, if it comes, usually arrives within a few \
                                 thousand epochs.",
                            )
                            .small()
                            .color(MUTED),
                        );
                    });
                });
            }
        });

        ctx.request_repaint_after(Duration::from_millis(100));
    }
}

fn main() -> Result<(), eframe::Error> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1500.0, 1000.0])
            .with_title("Computational Life"),
        ..Default::default()
    };
    eframe::run_native(
        "bff-dash",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}
