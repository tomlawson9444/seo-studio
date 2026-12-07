//! Colours, cards and small charts drawn with the painter.

use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Margin, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};

pub const NAVY: Color32 = Color32::from_rgb(24, 27, 52);
pub const NAVY_2: Color32 = Color32::from_rgb(36, 40, 72);
pub const BG: Color32 = Color32::from_rgb(243, 244, 249);
pub const CARD: Color32 = Color32::WHITE;
pub const BORDER: Color32 = Color32::from_rgb(226, 228, 238);
pub const TEXT: Color32 = Color32::from_rgb(30, 33, 52);
pub const MUTED: Color32 = Color32::from_rgb(110, 115, 138);
pub const ACCENT: Color32 = Color32::from_rgb(20, 160, 140);
pub const ACCENT_2: Color32 = Color32::from_rgb(92, 84, 230);
pub const RED: Color32 = Color32::from_rgb(222, 64, 72);
pub const ORANGE: Color32 = Color32::from_rgb(240, 146, 34);
pub const BLUE: Color32 = Color32::from_rgb(56, 132, 230);
pub const GREEN: Color32 = Color32::from_rgb(34, 170, 96);

pub fn card_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(16))
}

/// A white card filling the available width.
pub fn card<R>(ui: &mut egui::Ui, title: &str, min_height: f32, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    card_frame()
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height(min_height);
            if !title.is_empty() {
                ui.label(RichText::new(title).size(15.0).strong().color(TEXT));
                ui.add_space(8.0);
            }
            add(ui)
        })
        .inner
}

/// How many card columns fit: at most `want`, each at least `min_w` wide.
pub fn ncols(ui: &egui::Ui, want: usize, min_w: f32) -> usize {
    let n = ((ui.available_width() + 8.0) / (min_w + 8.0)).floor() as usize;
    n.clamp(1, want.max(1))
}

pub fn health_color(score: u32) -> Color32 {
    match score {
        0..=59 => RED,
        60..=79 => ORANGE,
        _ => GREEN,
    }
}

pub fn severity_color(s: crate::audit::Severity) -> Color32 {
    match s {
        crate::audit::Severity::Error => RED,
        crate::audit::Severity::Warning => ORANGE,
        crate::audit::Severity::Notice => BLUE,
    }
}

/// A coloured rounded tag.
pub fn pill(ui: &mut egui::Ui, text: &str, color: Color32) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(text.to_string(), FontId::proportional(11.5), color);
    let size = galley.size() + Vec2::new(14.0, 6.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
    let bg = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 30);
    ui.painter().rect_filled(rect, CornerRadius::same(9), bg);
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, color);
    resp
}

/// A half-circle gauge with a score in the middle.
pub fn gauge(ui: &mut egui::Ui, score: u32, size: f32, caption: &str) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(size, size * 0.62), Sense::hover());
    let painter = ui.painter_at(rect.expand(4.0));
    let center = Pos2::new(rect.center().x, rect.bottom() - size * 0.08);
    let r = size * 0.42;
    let width = size * 0.085;
    let arc = |from: f32, to: f32| -> Vec<Pos2> {
        let n = 64;
        (0..=n)
            .map(|i| {
                let t = from + (to - from) * i as f32 / n as f32;
                let a = std::f32::consts::PI * (1.0 + t);
                Pos2::new(center.x + r * a.cos(), center.y + r * a.sin())
            })
            .collect()
    };
    painter.add(egui::Shape::line(arc(0.0, 1.0), Stroke::new(width, Color32::from_rgb(232, 234, 242))));
    let frac = (score as f32 / 100.0).clamp(0.0, 1.0);
    if frac > 0.0 {
        painter.add(egui::Shape::line(arc(0.0, frac), Stroke::new(width, health_color(score))));
    }
    painter.text(Pos2::new(center.x, center.y - r * 0.32), Align2::CENTER_CENTER, format!("{score}%"), FontId::proportional(size * 0.2), TEXT);
    if !caption.is_empty() {
        painter.text(Pos2::new(center.x, center.y - r * 0.02), Align2::CENTER_CENTER, caption, FontId::proportional(11.5), MUTED);
    }
}

/// A big number with a label under it.
pub fn big_number(ui: &mut egui::Ui, value: &str, label: &str, color: Color32) {
    ui.vertical(|ui| {
        ui.label(RichText::new(value).size(26.0).strong().color(color));
        ui.label(RichText::new(label).size(12.0).color(MUTED));
    });
}

/// A line chart. `invert` puts small values at the top (for rankings).
pub fn line_chart(ui: &mut egui::Ui, points: &[(String, f32)], height: f32, color: Color32, invert: bool, suffix: &str) {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
    let painter = ui.painter_at(rect);
    if points.is_empty() {
        painter.text(rect.center(), Align2::CENTER_CENTER, "No history yet", FontId::proportional(13.0), MUTED);
        return;
    }
    let plot = Rect::from_min_max(rect.min + Vec2::new(40.0, 6.0), rect.max - Vec2::new(8.0, 22.0));
    let (mut lo, mut hi) = points.iter().fold((f32::MAX, f32::MIN), |(l, h), p| (l.min(p.1), h.max(p.1)));
    if invert {
        lo = 1.0f32.min(lo);
    } else {
        lo = 0.0f32.min(lo);
    }
    if (hi - lo).abs() < 1.0 {
        hi = lo + 1.0;
    }
    hi += (hi - lo) * 0.08;
    let y_of = |v: f32| {
        let t = (v - lo) / (hi - lo);
        if invert { plot.top() + t * plot.height() } else { plot.bottom() - t * plot.height() }
    };
    let n = points.len();
    let x_of = |i: usize| if n == 1 { plot.center().x } else { plot.left() + plot.width() * i as f32 / (n - 1) as f32 };
    for k in 0..=4 {
        let v = lo + (hi - lo) * k as f32 / 4.0;
        let y = y_of(v);
        painter.line_segment([Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)], Stroke::new(1.0, Color32::from_rgb(236, 238, 245)));
        painter.text(Pos2::new(plot.left() - 6.0, y), Align2::RIGHT_CENTER, format!("{:.0}{suffix}", v), FontId::proportional(10.5), MUTED);
    }
    let pts: Vec<Pos2> = points.iter().enumerate().map(|(i, p)| Pos2::new(x_of(i), y_of(p.1))).collect();
    // Soft fill under the line.
    if pts.len() > 1 && !invert {
        let mut poly = pts.clone();
        poly.push(Pos2::new(pts.last().unwrap().x, plot.bottom()));
        poly.push(Pos2::new(pts[0].x, plot.bottom()));
        let fill = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 22);
        for w in pts.windows(2) {
            painter.add(egui::Shape::convex_polygon(
                vec![w[0], w[1], Pos2::new(w[1].x, plot.bottom()), Pos2::new(w[0].x, plot.bottom())],
                fill,
                Stroke::NONE,
            ));
        }
    }
    painter.add(egui::Shape::line(pts.clone(), Stroke::new(2.4, color)));
    for p in pts.iter().filter(|_| n <= 40) {
        painter.circle_filled(*p, 3.6, color);
        painter.circle_filled(*p, 1.6, Color32::WHITE);
    }
    let step = (n / 6).max(1);
    for (i, p) in points.iter().enumerate() {
        if i % step == 0 || i == n - 1 {
            let label = p.0.get(5..).unwrap_or(&p.0);
            let align = if n > 1 && i == n - 1 { Align2::RIGHT_CENTER } else if n > 1 && i == 0 { Align2::LEFT_CENTER } else { Align2::CENTER_CENTER };
            let x = x_of(i) + if n > 1 && i == n - 1 { 4.0 } else if n > 1 && i == 0 { -4.0 } else { 0.0 };
            painter.text(Pos2::new(x, plot.bottom() + 12.0), align, label, FontId::proportional(10.5), MUTED);
        }
    }
    if let Some(h) = resp.hover_pos() {
        if let Some((i, _)) = pts.iter().enumerate().min_by(|a, b| (a.1.x - h.x).abs().total_cmp(&(b.1.x - h.x).abs())) {
            painter.line_segment([Pos2::new(pts[i].x, plot.top()), Pos2::new(pts[i].x, plot.bottom())], Stroke::new(1.0, MUTED));
            resp.on_hover_text(format!("{}: {:.1}{suffix}", points[i].0, points[i].1));
        }
    }
}

/// Vertical bars with labels under them.
pub fn bar_chart(ui: &mut egui::Ui, bars: &[(String, f32, Color32)], height: f32) {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
    let painter = ui.painter_at(rect);
    let plot = Rect::from_min_max(rect.min + Vec2::new(4.0, 16.0), rect.max - Vec2::new(4.0, 22.0));
    let max = bars.iter().map(|b| b.1).fold(1.0, f32::max);
    let n = bars.len().max(1) as f32;
    let slot = plot.width() / n;
    let bw = (slot * 0.56).min(56.0);
    painter.line_segment([plot.left_bottom(), plot.right_bottom()], Stroke::new(1.0, BORDER));
    let hover = resp.hover_pos();
    for (i, (label, v, c)) in bars.iter().enumerate() {
        let cx = plot.left() + slot * (i as f32 + 0.5);
        let h = (v / max) * plot.height();
        let r = Rect::from_min_max(Pos2::new(cx - bw / 2.0, plot.bottom() - h), Pos2::new(cx + bw / 2.0, plot.bottom()));
        painter.rect_filled(r, CornerRadius { nw: 4, ne: 4, sw: 0, se: 0 }, *c);
        painter.text(Pos2::new(cx, r.top() - 8.0), Align2::CENTER_CENTER, format!("{}", *v as i64), FontId::proportional(11.0), TEXT);
        painter.text(Pos2::new(cx, plot.bottom() + 12.0), Align2::CENTER_CENTER, label, FontId::proportional(10.5), MUTED);
        if let Some(h) = hover {
            if (h.x - cx).abs() < slot / 2.0 {
                painter.rect_stroke(r.expand(1.0), CornerRadius::same(4), Stroke::new(1.0, TEXT), StrokeKind::Outside);
            }
        }
    }
}

/// A thin horizontal bar split in coloured segments.
pub fn stacked_bar(ui: &mut egui::Ui, parts: &[(f32, Color32)], height: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
    let total: f32 = parts.iter().map(|p| p.0).sum();
    ui.painter().rect_filled(rect, CornerRadius::same((height / 2.0) as u8), Color32::from_rgb(232, 234, 242));
    if total <= 0.0 {
        return;
    }
    let mut x = rect.left();
    for (v, c) in parts {
        let w = rect.width() * v / total;
        if w > 0.0 {
            ui.painter().rect_filled(Rect::from_min_max(Pos2::new(x, rect.top()), Pos2::new(x + w, rect.bottom())), CornerRadius::same(2), *c);
        }
        x += w;
    }
}

/// A small meter from 0 to 100.
pub fn meter(ui: &mut egui::Ui, value: u32, width: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 8.0), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(4), Color32::from_rgb(232, 234, 242));
    let w = rect.width() * (value.min(100) as f32 / 100.0);
    ui.painter().rect_filled(Rect::from_min_size(rect.min, Vec2::new(w, rect.height())), CornerRadius::same(4), color);
}

/// A tiny line for a table row (rankings: lower is better, drawn higher).
pub fn sparkline(ui: &mut egui::Ui, values: &[u32], width: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 20.0), Sense::hover());
    let vals: Vec<f32> = values.iter().map(|v| if *v == 0 { 101.0 } else { *v as f32 }).collect();
    if vals.len() < 2 {
        return;
    }
    let lo = vals.iter().cloned().fold(f32::MAX, f32::min);
    let hi = vals.iter().cloned().fold(f32::MIN, f32::max).max(lo + 1.0);
    let pts: Vec<Pos2> = vals
        .iter()
        .enumerate()
        .map(|(i, v)| Pos2::new(rect.left() + rect.width() * i as f32 / (vals.len() - 1) as f32, rect.top() + 2.0 + (v - lo) / (hi - lo) * (rect.height() - 4.0)))
        .collect();
    let improving = vals.last() < vals.first();
    ui.painter().add(egui::Shape::line(pts, Stroke::new(1.6, if improving { GREEN } else { MUTED })));
}

pub fn difficulty_color(d: u32) -> Color32 {
    match d {
        0..=29 => GREEN,
        30..=49 => Color32::from_rgb(150, 190, 40),
        50..=69 => ORANGE,
        70..=84 => Color32::from_rgb(230, 90, 50),
        _ => RED,
    }
}

pub fn intent_color(i: crate::keywords::Intent) -> Color32 {
    use crate::keywords::Intent::*;
    match i {
        Informational => BLUE,
        Navigational => ACCENT_2,
        Commercial => ORANGE,
        Transactional => GREEN,
    }
}

pub fn primary_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.add(egui::Button::new(RichText::new(text).color(Color32::WHITE).strong()).fill(ACCENT).min_size(Vec2::new(0.0, 30.0)))
}

pub fn muted(text: impl Into<String>) -> RichText {
    RichText::new(text.into()).color(MUTED).size(12.5)
}

pub fn shorten(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        format!("{}…", s.chars().take(n.saturating_sub(1)).collect::<String>())
    }
}

pub fn path_of(url: &str) -> String {
    match url::Url::parse(url) {
        Ok(u) => {
            let mut p = u.path().to_string();
            if let Some(q) = u.query() {
                p.push('?');
                p.push_str(q);
            }
            p
        }
        Err(_) => url.to_string(),
    }
}

/// A preferred width that never runs past the space left in the row (or the card).
pub fn fitw(ui: &egui::Ui, want: f32) -> f32 {
    let row_left = ui.available_width() - 8.0;
    let full = ui.max_rect().width() - 8.0;
    // In a wrapping row, an item that doesn't fit moves to the next line, which has the full width.
    let room = if row_left < want.min(full) * 0.6 { full } else { row_left };
    want.min(room.max(60.0))
}
