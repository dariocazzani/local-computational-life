//! Shared egui rendering helpers for the soup dashboards (native + web).
//! Extracted so the two front-ends cannot diverge (a hand-copy once dropped
//! the bounds check and trapped on wasm).

use bff_core::lang::{op as bff_op, Op};

pub const LIFE: egui::Color32 = egui::Color32::from_rgb(96, 205, 120);
pub const PRELIFE: egui::Color32 = egui::Color32::from_rgb(122, 156, 196);
pub const MUTED: egui::Color32 = egui::Color32::from_rgb(140, 140, 140);

/// Byte → RGB table, mirroring cubff `InitByteColors` (this is data color,
/// not chrome: loops green, +-/., purple, <>{} pink, null red, data gray).
pub fn byte_colors() -> Vec<egui::Color32> {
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

pub fn glyph(b: u8) -> char {
    match b {
        0 => '0',
        b if (b as char).is_ascii_graphic() => b as char,
        _ => '·',
    }
}


pub fn fnv64(t: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in t {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

pub fn hsv_rgb(h: f32, s: f32, v: f32) -> egui::Color32 {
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
pub fn render_family(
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

pub fn render_grid(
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


/// Most common program (by first-8-byte key) and its copy count.
pub fn dominant_tape(soup: &[u8]) -> ([u8; 64], usize) {
    use std::collections::HashMap;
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

/// Standard base64 (no deps) so a genome can be copied / grep'd verbatim.
pub fn base64(data: &[u8]) -> String {
    const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    for c in data.chunks(3) {
        let (b0, b1, b2) = (c[0], *c.get(1).unwrap_or(&0), *c.get(2).unwrap_or(&0));
        out.push(A[(b0 >> 2) as usize] as char);
        out.push(A[(((b0 & 3) << 4) | (b1 >> 4)) as usize] as char);
        out.push(if c.len() > 1 { A[(((b1 & 15) << 2) | (b2 >> 6)) as usize] as char } else { '=' });
        out.push(if c.len() > 2 { A[(b2 & 63) as usize] as char } else { '=' });
    }
    out
}

/// The tape rendered with only the BFF alphabet: the op characters present,
/// in order (inert data bytes dropped), so the program reads as a short BFF
/// string. Returns None if the tape contains no ops at all.
pub fn bff_view(tape: &[u8]) -> Option<String> {
    const OPS: &[u8] = b"[]+-.,<>{}";
    let s: String = tape.iter().filter(|b| OPS.contains(b)).map(|b| *b as char).collect();
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}
