//! Drawing the app without a window, for `--screenshot` when the window can't draw (Linux
//! stops drawing windows while the screen is asleep or locked). It runs the same interface
//! code on an off-screen egui context and fills egui's triangles on the processor.

use eframe::egui::{self, Color32, Pos2, Rect, Vec2};
use eframe::egui::epaint::{self, ClippedPrimitive, ImageData, Primitive, TextureId};
use std::collections::HashMap;
use std::path::Path;

/// Draws `frames` frames of the app at `size` points and saves the last one as a PNG.
pub fn save_picture(path: &Path, start_page: Option<String>, size: Vec2, ppp: f32) -> Result<(), String> {
    let ctx = egui::Context::default();
    // The same fallback the window uses for symbols and emoji the built-in fonts lack.
    ctx.add_font_provider(std::sync::Arc::new(egui_system_font_provider::SystemFontProvider::new()));
    let mut app = crate::app::SeoApp::create(&ctx, Some(path.to_path_buf()), start_page);
    let mut textures: HashMap<TextureId, egui::ColorImage> = HashMap::new();
    let mut last = None;
    for frame in 0..12 {
        let mut raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), time: Some(frame as f64 * 0.25), predicted_dt: 0.25, ..Default::default() };
        raw.viewports.entry(raw.viewport_id).or_default().native_pixels_per_point = Some(ppp);
        let mut out = ctx.run_ui(raw, |ui| app.draw(ui));
        for (id, deltas) in &out.textures_delta.set {
            for delta in deltas {
                let ImageData::Color(img) = &delta.image;
                match delta.pos {
                    None => {
                        textures.insert(*id, (**img).clone());
                    }
                    Some([x0, y0]) => {
                        if let Some(t) = textures.get_mut(id) {
                            let [iw, ih] = img.resolution();
                            let [tw, th] = t.resolution();
                            for y in 0..ih {
                                for x in 0..iw {
                                    if x0 + x < tw && y0 + y < th {
                                        t.pixels_mut()[(y0 + y) * tw + x0 + x] = img.pixels()[y * iw + x];
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        for id in &out.textures_delta.free {
            textures.remove(id);
        }
        out.textures_delta.clear();
        last = Some((out.shapes, out.pixels_per_point));
    }
    let (shapes, ppp) = last.ok_or("nothing was drawn")?;
    let prims = ctx.tessellate(shapes, ppp);
    let (w, h) = ((size.x * ppp).round() as usize, (size.y * ppp).round() as usize);
    let mut canvas = Canvas { w, h, px: vec![[0.0; 4]; w * h] };
    for ClippedPrimitive { clip_rect, primitive } in &prims {
        if let Primitive::Mesh(mesh) = primitive {
            let clip = [(clip_rect.min.x * ppp).max(0.0), (clip_rect.min.y * ppp).max(0.0), (clip_rect.max.x * ppp).min(w as f32), (clip_rect.max.y * ppp).min(h as f32)];
            let tex = textures.get(&mesh.texture_id);
            for tri in mesh.indices.chunks_exact(3) {
                let v = [&mesh.vertices[tri[0] as usize], &mesh.vertices[tri[1] as usize], &mesh.vertices[tri[2] as usize]];
                canvas.triangle(v, ppp, clip, tex);
            }
        }
    }
    let mut bytes = Vec::with_capacity(w * h * 4);
    for p in &canvas.px {
        let bg = 1.0 - p[3];
        for c in 0..3 {
            bytes.push(((p[c] + bg) * 255.0).round().clamp(0.0, 255.0) as u8);
        }
        bytes.push(255);
    }
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    image::RgbaImage::from_raw(w as u32, h as u32, bytes).ok_or("bad picture size")?.save(path).map_err(|e| e.to_string())
}

struct Canvas {
    w: usize,
    h: usize,
    /// Premultiplied colour, blended the way egui's own renderers do (in gamma space).
    px: Vec<[f32; 4]>,
}

fn rgba(c: Color32) -> [f32; 4] {
    [c.r() as f32 / 255.0, c.g() as f32 / 255.0, c.b() as f32 / 255.0, c.a() as f32 / 255.0]
}

/// Bilinear sample of a premultiplied texture at normalised (u, v).
fn sample(t: &egui::ColorImage, u: f32, v: f32) -> [f32; 4] {
    let [tw, th] = t.resolution();
    if tw == 0 || th == 0 {
        return [1.0; 4];
    }
    let x = (u * tw as f32 - 0.5).clamp(0.0, tw as f32 - 1.0);
    let y = (v * th as f32 - 0.5).clamp(0.0, th as f32 - 1.0);
    let (x0, y0) = (x.floor() as usize, y.floor() as usize);
    let (x1, y1) = ((x0 + 1).min(tw - 1), (y0 + 1).min(th - 1));
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let p = |x: usize, y: usize| rgba(t.pixels()[y * tw + x]);
    let (a, b, c, d) = (p(x0, y0), p(x1, y0), p(x0, y1), p(x1, y1));
    let mut out = [0.0; 4];
    for i in 0..4 {
        out[i] = (a[i] * (1.0 - fx) + b[i] * fx) * (1.0 - fy) + (c[i] * (1.0 - fx) + d[i] * fx) * fy;
    }
    out
}

impl Canvas {
    fn triangle(&mut self, v: [&epaint::Vertex; 3], ppp: f32, clip: [f32; 4], tex: Option<&egui::ColorImage>) {
        let p: Vec<(f32, f32)> = v.iter().map(|v| (v.pos.x * ppp, v.pos.y * ppp)).collect();
        let area = (p[1].0 - p[0].0) * (p[2].1 - p[0].1) - (p[1].1 - p[0].1) * (p[2].0 - p[0].0);
        if area.abs() < 1e-6 {
            return;
        }
        let min_x = p.iter().map(|q| q.0).fold(f32::MAX, f32::min).max(clip[0]).floor() as i64;
        let max_x = p.iter().map(|q| q.0).fold(f32::MIN, f32::max).min(clip[2]).ceil() as i64;
        let min_y = p.iter().map(|q| q.1).fold(f32::MAX, f32::min).max(clip[1]).floor() as i64;
        let max_y = p.iter().map(|q| q.1).fold(f32::MIN, f32::max).min(clip[3]).ceil() as i64;
        let cols: Vec<[f32; 4]> = v.iter().map(|v| rgba(v.color)).collect();
        // Shared edges are filled once (top-left rule), so touching triangles don't double up.
        let edge = |a: (f32, f32), b: (f32, f32)| -> bool {
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            if area > 0.0 { (dy == 0.0 && dx < 0.0) || dy > 0.0 } else { (dy == 0.0 && dx > 0.0) || dy < 0.0 }
        };
        let tl = [edge(p[1], p[2]), edge(p[2], p[0]), edge(p[0], p[1])];
        for y in min_y.max(0)..max_y.min(self.h as i64) {
            let cy = y as f32 + 0.5;
            if cy < clip[1] || cy >= clip[3] {
                continue;
            }
            for x in min_x.max(0)..max_x.min(self.w as i64) {
                let cx = x as f32 + 0.5;
                if cx < clip[0] || cx >= clip[2] {
                    continue;
                }
                let e = |a: (f32, f32), b: (f32, f32)| (b.0 - a.0) * (cy - a.1) - (b.1 - a.1) * (cx - a.0);
                let w = [e(p[1], p[2]) / area, e(p[2], p[0]) / area, e(p[0], p[1]) / area];
                if (0..3).any(|i| w[i] < 0.0 || (w[i] == 0.0 && !tl[i])) {
                    continue;
                }
                let mut c = [0.0f32; 4];
                for i in 0..4 {
                    c[i] = cols[0][i] * w[0] + cols[1][i] * w[1] + cols[2][i] * w[2];
                }
                if let Some(t) = tex {
                    let u = v[0].uv.x * w[0] + v[1].uv.x * w[1] + v[2].uv.x * w[2];
                    let vv = v[0].uv.y * w[0] + v[1].uv.y * w[1] + v[2].uv.y * w[2];
                    let s = sample(t, u, vv);
                    for i in 0..4 {
                        c[i] *= s[i];
                    }
                }
                let d = &mut self.px[y as usize * self.w + x as usize];
                for i in 0..4 {
                    d[i] = c[i] + d[i] * (1.0 - c[3]);
                }
            }
        }
    }
}
