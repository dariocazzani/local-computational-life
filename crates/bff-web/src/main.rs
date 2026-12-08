//! bff-web: the primordial soup in the browser (eframe → wasm).
//!
//! Live mode only (no replay/file-IO): the soup steps synchronously each
//! frame. Shareable demo for github.io; native dashboard stays the full
//! instrument.

use bff_core::lang::{STEP_BUDGET, PROG_LEN};
use bff_core::metrics;
use bff_core::soup::{self, Config, Soup};

const NUM: usize = 16 * 1024;
const WIDTH: usize = 128;
const BLOCK: usize = 3;
const EPOCHS_PER_FRAME: u64 = 24;

fn byte_colors() -> Vec<egui::Color32> {
    let mut v = vec![egui::Color32::GRAY; 256];
    for b in 0u8..=255 {
        let ch = (b as char).to_ascii_lowercase();
        let col = match b {
            0 => egui::Color32::from_rgb(255, 0, 0),
            b'[' | b']' => egui::Color32::from_rgb(0, 192, 0),
            b'+' | b'-' | b'.' | b',' => egui::Color32::from_rgb(200, 0, 200),
            b'<' | b'>' | b'{' | b'}' => egui::Color32::from_rgb(200, 128, 220),
            _ => egui::Color32::from_rgb(192 + b / 4, 192 + b / 4, 192 + b / 4),
        };
        v[b as usize] = col;
        let _ = ch;
    }
    v
}

struct App {
    sim: Soup,
    epoch: u64,
    running: bool,
    tex: Option<egui::TextureHandle>,
    img_size: [usize; 2],
    rendered_epoch: u64,
    colors: Vec<egui::Color32>,
    he: Vec<[f64; 2]>,
    last: std::time::Instant,
}

impl App {
    fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        let cfg = Config {
            num_programs: NUM,
            seed: 7,
            mutation_prob: soup::mutation_prob_from_f64(soup::DEFAULT_MUTATION_PROB),
            step_budget: STEP_BUDGET,
            trace: false,
            backend: Default::default(),
        };
        Self {
            sim: Soup::new(cfg),
            epoch: 0,
            running: false,
            tex: None,
            img_size: [0, 0],
            rendered_epoch: u64::MAX,
            colors: byte_colors(),
            he: Vec::new(),
            last: std::time::Instant::now(),
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::TopBottomPanel::top("tb").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Computational Life").strong());
                if ui
                    .button(if self.running { "Pause" } else { "Start" })
                    .clicked()
                {
                    self.running = !self.running;
                }
                ui.label(format!("epoch {}", self.epoch));
            });
        });
        egui::CentralPanel::default().show(ctx, |ui| {
            if self.running {
                for _ in 0..EPOCHS_PER_FRAME {
                    self.sim.epoch(self.epoch);
                    self.epoch += 1;
                }
                if self.epoch % 64 == 0 {
                    let m = metrics::compute(
                        &self.sim.soup,
                        None,
                        self.epoch,
                        self.sim.total_ops,
                    );
                    self.he.push([self.epoch as f64, m.higher_entropy]);
                }
                ctx.request_repaint();
            }
            let rows = NUM / WIDTH;
            if self.epoch != self.rendered_epoch || self.tex.is_none() {
                let img_h = rows * 8 * BLOCK;
                let mut img =
                    egui::ColorImage::new([WIDTH * BLOCK, img_h], egui::Color32::BLACK);
                for p in 0..NUM {
                    let bx = (p % WIDTH) * BLOCK;
                    let by = (p / WIDTH) * 8 * BLOCK;
                    for j in 0..PROG_LEN {
                        let col = self.colors[self.sim.soup[p * PROG_LEN + j] as usize];
                        let x = bx + (j % 8) * BLOCK;
                        let y = by + (j / 8) * BLOCK;
                        for dy in 0..BLOCK {
                            for dx in 0..BLOCK {
                                img.pixels[x + dx + (y + dy) * WIDTH * BLOCK] = col;
                            }
                        }
                    }
                }
                self.img_size = [WIDTH * BLOCK, img_h];
                let t = egui::TextureOptions::NEAREST;
                match &mut self.tex {
                    Some(h) => h.set(img, t),
                    None => self.tex = Some(ctx.load_texture("soup", img, t)),
                }
                self.rendered_epoch = self.epoch;
            }
            if let Some(t) = &self.tex {
                let (w, h) = (self.img_size[0] as f32, self.img_size[1] as f32);
                egui::ScrollArea::both()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.add(egui::Image::from_texture(t).fit_to_exact_size(egui::vec2(w, h)));
                    });
            }
        });
        egui::TopBottomPanel::bottom("ch").exact_height(160.0).show(ctx, |ui| {
            if !self.he.is_empty() {
                egui_plot::Plot::new("he")
                    .height(120.0)
                    .show(ui, |plot_ui| {
                        plot_ui.line(egui_plot::Line::new(
                            self.he.clone(),
                        ));
                    });
            }
        });
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1200.0, 800.0]),
        ..Default::default()
    };
    eframe::run_native(
        "bff-web",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}

#[cfg(target_arch = "wasm32")]
fn main() {}

/// Web entry point: eframe drives us from the canvas element in index.html.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn wasm_start() {
    use wasm_bindgen::JsCast;
    let runner = eframe::WebRunner::new();
    let canvas = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id("canvas"))
        .and_then(|e| e.dyn_into::<web_sys::HtmlCanvasElement>().ok());
    wasm_bindgen_futures::spawn_local(async move {
        runner
            .start(canvas.unwrap(), eframe::WebOptions::default(),
                Box::new(|cc| Ok(Box::new(App::new(cc)))))
            .await
            .expect("eframe web start");
    });
}