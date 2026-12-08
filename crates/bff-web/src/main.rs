//! bff-web: the primordial soup in the browser (eframe → wasm).
//!
//! Mirrors the native dashboard (bff-dash) panel-for-panel — toolbar,
//! experiment settings, legend, status, close-up + dominant genome sidebar,
//! four vital-sign charts — minus Replay (no filesystem in a browser).
//! All rendering comes from `bff-render` so the two front-ends cannot drift.

use bff_core::lang::STEP_BUDGET;
use bff_core::metrics;
use bff_core::soup::{self, Config, Soup};
use bff_core::spatial::{SpatialConfig, SpatialSoup};
use bff_render::{
    byte_colors, dominant_tape, glyph, render_family, render_grid, LIFE, MUTED, PRELIFE,
};

const EPOCHS_PER_FRAME: u64 = 24;
const NUM: usize = 16 * 1024;

enum Sim {
    Bff(Soup),
    Spatial(SpatialSoup),
}

impl Sim {
    fn epoch(&mut self, e: u64) -> u64 {
        match self {
            Sim::Bff(s) => s.epoch(e),
            Sim::Spatial(s) => s.epoch(e),
        }
    }
    fn soup(&self) -> &[u8] {
        match self {
            Sim::Bff(s) => &s.soup,
            Sim::Spatial(s) => &s.soup,
        }
    }
    fn tokens(&self) -> Option<&[u64]> {
        match self {
            Sim::Bff(s) => s.tokens.as_deref(),
            Sim::Spatial(s) => s.tokens.as_deref(),
        }
    }
    fn ops(&self) -> u64 {
        match self {
            Sim::Bff(s) => s.total_ops,
            Sim::Spatial(s) => s.total_ops,
        }
    }
}

struct App {
    sim: Sim,
    spatial: bool,
    num: usize,
    grid_w: usize,
    grid_h: usize,
    seed: u64,
    mut_rate: f64,
    trace: bool,
    color_family: bool,
    zoom: u32,
    running: bool,
    epoch: u64,
    help_open: bool,
    tex: Option<egui::TextureHandle>,
    img_size: [usize; 2],
    tex_close: Option<egui::TextureHandle>,
    close_size: [usize; 2],
    rendered_epoch: u64,
    rendered_zoom: u32,
    rendered_family: bool,
    colors: Vec<egui::Color32>,
    he: Vec<[f64; 2]>,
    uniq: Vec<[f64; 2]>,
    zero: Vec<[f64; 2]>,
    h0: Vec<[f64; 2]>,
    transition: Option<f64>,
    alive: bool,
}

impl App {
    fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        let mut a = Self {
            sim: Sim::Bff(Soup::new(Config::default())),
            spatial: false,
            num: NUM,
            grid_w: 240,
            grid_h: 135,
            seed: 7,
            mut_rate: soup::DEFAULT_MUTATION_PROB,
            trace: true,
            color_family: false,
            zoom: 3,
            running: false,
            epoch: 0,
            help_open: false,
            tex: None,
            img_size: [0, 0],
            tex_close: None,
            close_size: [0, 0],
            rendered_epoch: u64::MAX,
            rendered_zoom: 0,
            rendered_family: false,
            colors: byte_colors(),
            he: Vec::new(),
            uniq: Vec::new(),
            zero: Vec::new(),
            h0: Vec::new(),
            transition: None,
            alive: false,
        };
        a.restart();
        a
    }

    fn restart(&mut self) {
        if self.spatial {
            let cfg = SpatialConfig {
                width: self.grid_w,
                height: self.grid_h,
                seed: self.seed,
                mutation_prob: soup::mutation_prob_from_f64(self.mut_rate),
                step_budget: STEP_BUDGET,
                trace: self.trace,
                radius: 2,
            };
            self.sim = Sim::Spatial(SpatialSoup::new(cfg));
            self.num = self.grid_w * self.grid_h;
        } else {
            let cfg = Config {
                num_programs: self.num,
                seed: self.seed,
                mutation_prob: soup::mutation_prob_from_f64(self.mut_rate),
                step_budget: STEP_BUDGET,
                trace: self.trace,
                backend: Default::default(),
            };
            self.sim = Sim::Bff(Soup::new(cfg));
        }
        self.epoch = 0;
        self.he.clear();
        self.uniq.clear();
        self.zero.clear();
        self.h0.clear();
        self.transition = None;
        self.alive = false;
        self.rendered_epoch = u64::MAX;
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::TopBottomPanel::top("toolbar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Computational Life").strong());
                ui.add_space(8.0);
                if ui.selectable_label(!self.spatial, "Live").clicked() {
                    self.spatial = false;
                }
                if ui.selectable_label(self.spatial, "Spatial").clicked() {
                    self.spatial = true;
                }
                ui.add_space(8.0);
                if ui
                    .button(if self.running { "Pause" } else { "Start" })
                    .clicked()
                {
                    self.running = !self.running;
                }
                ui.label(format!("epoch {}", self.epoch));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("?").on_hover_text("What am I looking at?").clicked() {
                        self.help_open = true;
                    }
                });
            });
        });

        egui::SidePanel::right("experiment")
            .default_width(240.0)
            .show(ctx, |ui| {
                ui.add_space(6.0);
                ui.label(egui::RichText::new("Experiment").strong().size(18.0));
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.colored_label(PRELIFE, egui::RichText::new("ENVIRONMENT").strong().size(12.0));
                    ui.separator();
                });
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    if self.spatial {
                        ui.label("Grid width");
                        ui.add(egui::DragValue::new(&mut self.grid_w).speed(1).range(64..=512));
                        ui.label("Grid height");
                        ui.add(egui::DragValue::new(&mut self.grid_h).speed(1).range(32..=512));
                        ui.label(egui::RichText::new("toroidal wrap").small().color(MUTED));
                        ui.checkbox(&mut self.color_family, "Color by genome");
                    } else {
                        ui.label("Tapes");
                        ui.add(
                            egui::DragValue::new(&mut self.num)
                                .speed(4096)
                                .range(2048..=131_072),
                        );
                    }
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.colored_label(PRELIFE, egui::RichText::new("CHEMISTRY").strong().size(12.0));
                    ui.separator();
                });
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.label("Seed");
                    ui.add(egui::DragValue::new(&mut self.seed).speed(1));
                    ui.label("Mutation rate");
                    ui.add(
                        egui::DragValue::new(&mut self.mut_rate)
                            .speed(0.0000_1)
                            .range(0.0..=0.01),
                    );
                    if ui
                        .button(egui::RichText::new("ablation: 0").small())
                        .on_hover_text(
                            "Set mutation to zero — replicators arise from self-modification alone",
                        )
                        .clicked()
                    {
                        self.mut_rate = 0.0;
                    }
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.colored_label(PRELIFE, egui::RichText::new("INSTRUMENTS").strong().size(12.0));
                    ui.separator();
                });
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.checkbox(&mut self.trace, "Trace tokens");
                });
            });

        // Right sidebar: close-up + dominant genome.
        egui::SidePanel::right("side")
            .resizable(true)
            .default_width(340.0)
            .show(ctx, |ui| {
                ui.label(egui::RichText::new("Close-up").strong());
                ui.label(
                    egui::RichText::new("The first 64 programs, one character per dot.")
                        .small()
                        .color(MUTED),
                );
                let n_close = self.num.min(64);
                let key = format!("close{}", self.epoch);
                if self.epoch != self.rendered_epoch || self.tex_close.is_none() {
                    let soup = self.sim.soup().to_vec();
                    render_grid(
                        ctx, &key, &mut self.tex_close, &mut self.close_size,
                        &soup[..n_close * 64], n_close, 16, 12, &self.colors,
                    );
                }
                if let Some(t) = &self.tex_close {
                    let (w, h) = (self.close_size[0] as f32, self.close_size[1] as f32);
                    ui.add(egui::Image::from_texture(t).fit_to_exact_size(egui::vec2(w, h)));
                }
                ui.add_space(10.0);
                ui.label(egui::RichText::new("Dominant genome").strong());
                let soup = self.sim.soup().to_vec();
                let (tape, n) = dominant_tape(&soup);
                let pct = 100.0 * n as f64 / self.num as f64;
                ui.label(format!(
                    "The most common program appears on {n} of {} tapes ({pct:.1}%).",
                    self.num
                ));
                ui.horizontal_wrapped(|ui| {
                    for &b in &tape {
                        let col = self.colors[b as usize];
                        ui.colored_label(
                            col,
                            egui::RichText::new(glyph(b).to_string()).monospace().size(17.0),
                        );
                    }
                });
                if let Some(s) = bff_render::bff_view(&tape) {
                    ui.label(egui::RichText::new(s).monospace().size(13.0).color(LIFE));
                }
            });

        egui::TopBottomPanel::bottom("charts")
            .exact_height(240.0)
            .show(ctx, |ui| {
                let pw = (ui.available_width() / 4.0 - 12.0).max(120.0);
                let size = egui::vec2(pw, 170.0);
                ui.horizontal_top(|ui| {
                    Self::plot(ui, "he", "Soup complexity", "jumps when self-replicators emerge", &self.he, self.transition, size);
                    Self::plot(ui, "uniq", "Genetic diversity", "collapses when one genome dominates", &self.uniq, self.transition, size);
                    Self::plot(ui, "zero", "Empty cells", "fraction of the soup that is zero", &self.zero, None, size);
                    Self::plot(ui, "h0", "Byte variety", "Shannon entropy of byte values", &self.h0, None, size);
                });
            });

        egui::CentralPanel::default().show(ctx, |ui| {
            Self::legend(ui, self.spatial, self.color_family);
            ui.horizontal(|ui| {
                self.status(ui, self.epoch);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label("Zoom");
                    ui.add(egui::DragValue::new(&mut self.zoom).range(1..=8).speed(1));
                });
            });

            let avail = ui.available_size();
            let zoom = if self.spatial {
                ((avail.x / self.grid_w as f32)
                    .min(avail.y / self.grid_h as f32))
                    .floor()
                    .clamp(1.0, 8.0) as usize
            } else {
                self.zoom as usize
            };
            let soup = self.sim.soup().to_vec();
            let num = self.num;
            let gw = if self.spatial { self.grid_w } else { 0 };
            if self.epoch != self.rendered_epoch
                || self.zoom != self.rendered_zoom
                || self.color_family != self.rendered_family
                || self.tex.is_none()
            {
                if self.color_family && gw > 0 {
                    render_family(ctx, "soup", &mut self.tex, &mut self.img_size, &soup, num, gw, zoom);
                } else {
                    render_grid(
                        ctx, "soup", &mut self.tex, &mut self.img_size,
                        &soup, num, if gw > 0 { gw } else { num.min(1024) }, zoom,
                        &self.colors,
                    );
                }
                self.rendered_epoch = self.epoch;
                self.rendered_zoom = self.zoom;
                self.rendered_family = self.color_family;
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

        if self.running {
            for _ in 0..EPOCHS_PER_FRAME {
                self.sim.epoch(self.epoch);
                self.epoch += 1;
            }
            if self.epoch % 64 == 0 {
                let m = metrics::compute(self.sim.soup(), self.sim.tokens(), self.epoch, self.sim.ops());
                self.he.push([self.epoch as f64, m.higher_entropy]);
                if let Some(u) = m.unique_tokens {
                    self.uniq.push([self.epoch as f64, u as f64]);
                }
                self.zero.push([self.epoch as f64, m.zero_frac]);
                self.h0.push([self.epoch as f64, m.h0]);
                if self.transition.is_none() && m.higher_entropy > 1.0 {
                    self.transition = Some(self.epoch as f64);
                }
                let last = m.higher_entropy;
                self.alive = last > 1.0;
            }
            ctx.request_repaint();
        }

        Self::help_window(self, ctx);
    }
}

impl App {
    fn legend(ui: &mut egui::Ui, spatial: bool, family: bool) {
        ui.horizontal_wrapped(|ui| {
            if family && spatial {
                ui.label(egui::RichText::new("bright block").color(LIFE).strong());
                ui.label(egui::RichText::new("= clonal lineage").small().color(MUTED));
                ui.add_space(8.0);
                ui.label(egui::RichText::new("dim block").color(egui::Color32::from_rgb(90, 90, 105)).strong());
                ui.label(egui::RichText::new("= unique program").small().color(MUTED));
            } else {
                let sw = |ui: &mut egui::Ui, col: egui::Color32, what: &str| {
                    ui.label(egui::RichText::new("█").color(col).size(13.0));
                    ui.label(egui::RichText::new(what).small().color(MUTED));
                    ui.add_space(6.0);
                };
                sw(ui, egui::Color32::from_rgb(0, 192, 0), "loops [ ]");
                sw(ui, egui::Color32::from_rgb(200, 0, 200), "edits + - . ,");
                sw(ui, egui::Color32::from_rgb(200, 128, 220), "moves < > { }");
                sw(ui, egui::Color32::from_rgb(255, 0, 0), "empty");
                sw(ui, egui::Color32::from_rgb(192, 192, 192), "data byte");
            }
            if spatial {
                ui.add_space(8.0);
                ui.label(egui::RichText::new("grid wraps like Pac-Man").small().color(MUTED));
            }
        });
    }

    fn status(&self, ui: &mut egui::Ui, epoch: u64) {
        if let Some(t) = self.transition.filter(|_| self.alive) {
            ui.colored_label(LIFE, format!("Life emerged at epoch {t:.0}. A self-replicator is taking over the soup — watch it become striped with clones."));
        } else if self.alive {
            ui.colored_label(LIFE, format!("Life · epoch {epoch}. A self-replicator is taking over the soup — watch it become striped with clones."));
        } else {
            ui.colored_label(PRELIFE, format!("Pre-life · epoch {epoch}. Random programs interacting; no self-replication yet."));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn plot(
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
            let mut p = egui_plot::Plot::new(id)
                .width(size.x)
                .height(size.y)
                .x_axis_label("epoch")
                .legend(egui_plot::Legend::default());
            let _ = &mut p;
            p.show(ui, |plot_ui| {
                plot_ui.line(egui_plot::Line::new(pts.to_vec()).name(title));
                if let Some(mx) = marker {
                    let ymax = pts.iter().map(|q| q[1]).fold(0.0f64, f64::max);
                    plot_ui.line(
                        egui_plot::Line::new(vec![[mx, 0.0], [mx, ymax]])
                            .name("first life")
                            .color(LIFE)
                            .width(2.0f32),
                    );
                }
            });
        });
    }

    fn help_window(&mut self, ctx: &egui::Context) {
        let mut open = self.help_open;
        let w = egui::Window::new("help")
            .id(egui::Id::new("help"))
            .default_width(560.0)
            .resizable(false)
            .open(&mut open);
        w.show(ctx, |ui| {
            ui.label(egui::RichText::new("What you are looking at").strong().size(16.0));
            ui.add_space(4.0);
            ui.label("This is a soup of tiny programs. Each row of dots is one program, 64 characters long.");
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
            ui.label("Every tick (an epoch), random pairs of programs meet: each runs the other's code on a shared 128-character tape and they overwrite each other. There are no goals and no fitness, only interaction. Mostly nothing happens. But sometimes a program accidentally learns to copy itself, and then it spreads like an epidemic:");
            ui.add_space(4.0);
            ui.label("· soup complexity jumps — the arrangement stops being random");
            ui.label("· genetic diversity collapses — one genome dominates");
            ui.label("· the soup becomes striped with clones of the winner");
        });
        self.help_open = open;
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1400.0, 900.0]),
        ..Default::default()
    };
    eframe::run_native("bff-web", options, Box::new(|cc| Ok(Box::new(App::new(cc)))))
}

#[cfg(target_arch = "wasm32")]
fn main() {}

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
            .start(
                canvas.unwrap(),
                eframe::WebOptions::default(),
                Box::new(|cc| Ok(Box::new(App::new(cc)))),
            )
            .await
            .expect("eframe web start");
    });
}