//! Small painting helpers: gradient panels, text layout, shadows, icons.

use std::sync::Arc;

use eframe::egui::{
    self, epaint::Mesh, pos2, text::LayoutJob, text::TextWrapping, vec2, Align, Color32, FontFamily,
    FontId, Galley, Painter, Pos2, Rect, Shape, Stroke, TextFormat,
};

pub fn white(a: f32) -> Color32 {
    Color32::from_white_alpha((a.clamp(0.0, 1.0) * 255.0) as u8)
}

pub fn black(a: f32) -> Color32 {
    Color32::from_black_alpha((a.clamp(0.0, 1.0) * 255.0) as u8)
}

pub fn rgb(c: [f32; 3], a: f32) -> Color32 {
    let u = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgba_unmultiplied(u(c[0]), u(c[1]), u(c[2]), u(a))
}

pub fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

pub fn rounded_path(rect: Rect, r: f32) -> Vec<Pos2> {
    let r = r.min(rect.width() / 2.0).min(rect.height() / 2.0);
    let corners = [
        (rect.right_bottom() + vec2(-r, -r), 0.0_f32),
        (rect.left_bottom() + vec2(r, -r), 90.0),
        (rect.left_top() + vec2(r, r), 180.0),
        (rect.right_top() + vec2(-r, r), 270.0),
    ];
    let mut pts = Vec::with_capacity(4 * 10);
    for (c, start) in corners {
        for i in 0..=9 {
            let a = (start + 90.0 * i as f32 / 9.0).to_radians();
            pts.push(c + vec2(a.cos(), a.sin()) * r);
        }
    }
    pts
}

/// Fills a rounded rectangle where every point's color comes from `color_at`,
/// which allows smooth multi-stop / radial gradients.
pub fn fill_rounded(painter: &Painter, rect: Rect, radius: f32, color_at: impl Fn(Pos2) -> Color32) {
    const RINGS: u32 = 14;
    let path = rounded_path(rect, radius);
    let n = path.len() as u32;
    let c = rect.center();
    let mut mesh = Mesh::default();
    mesh.colored_vertex(c, color_at(c));
    for k in 1..=RINGS {
        let t = k as f32 / RINGS as f32;
        for p in &path {
            let q = c + (*p - c) * t;
            mesh.colored_vertex(q, color_at(q));
        }
    }
    let idx = |k: u32, i: u32| 1 + (k - 1) * n + (i % n);
    for i in 0..n {
        mesh.add_triangle(0, idx(1, i), idx(1, i + 1));
    }
    for k in 1..RINGS {
        for i in 0..n {
            let (a, b, c2, d) = (idx(k, i), idx(k, i + 1), idx(k + 1, i), idx(k + 1, i + 1));
            mesh.add_triangle(a, b, c2);
            mesh.add_triangle(b, d, c2);
        }
    }
    painter.add(Shape::mesh(mesh));
}

/// The Karalume mark (three lyric lines being sung, plus the "light"),
/// drawn in a square `rect` with the theme's colors.
pub fn logo_mark(painter: &Painter, rect: Rect, look: &crate::theme::Look) {
    // Coordinates from the 512-unit logo artwork; the mark spans x 96..416, y 97..405.
    let k = rect.width() / 320.0;
    let at = |x: f32, y: f32| rect.left_top() + egui::vec2((x - 96.0) * k, (y - 97.0) * k + (rect.height() - 308.0 * k) / 2.0);
    let pill = |x: f32, y: f32, w: f32, h: f32, c: Color32| {
        painter.rect_filled(Rect::from_min_size(at(x, y), egui::vec2(w * k, h * k)), h * k / 2.0, c);
    };
    let (dim, track, lit) = (rgb(look.fg, 0.38), rgb(look.fg, 0.2), rgb(look.accent, 1.0));
    pill(96.0, 121.0, 140.0, 56.0, dim);
    painter.circle_filled(at(326.0, 143.0), 46.0 * k, lit);
    pill(96.0, 221.0, 320.0, 84.0, track);
    pill(96.0, 221.0, 258.0, 84.0, lit);
    pill(96.0, 349.0, 220.0, 56.0, dim);
}

pub fn bold() -> FontFamily {
    FontFamily::Name("bold".into())
}

pub fn semibold() -> FontFamily {
    FontFamily::Name("semibold".into())
}

/// Segoe UI Light where available (the night clock's digits).
pub fn thin() -> FontFamily {
    FontFamily::Name("thin".into())
}

pub struct Text {
    pub size: f32,
    pub family: FontFamily,
    pub wrap: f32,
    pub halign: Align,
    pub spacing: f32,
    pub truncate: bool,
}

impl Text {
    pub fn new(size: f32, family: FontFamily) -> Self {
        Self { size, family, wrap: f32::INFINITY, halign: Align::LEFT, spacing: 0.0, truncate: false }
    }
    pub fn wrap(mut self, w: f32) -> Self {
        self.wrap = w;
        self
    }
    pub fn truncate(mut self, w: f32) -> Self {
        self.wrap = w;
        self.truncate = true;
        self
    }
    pub fn center(mut self) -> Self {
        self.halign = Align::Center;
        self
    }
    pub fn spacing(mut self, s: f32) -> Self {
        self.spacing = s;
        self
    }
    pub fn layout(self, painter: &Painter, text: impl Into<String>) -> Arc<Galley> {
        let mut job = LayoutJob::single_section(
            text.into(),
            TextFormat {
                font_id: FontId::new(self.size, self.family),
                color: Color32::PLACEHOLDER,
                extra_letter_spacing: self.spacing,
                ..Default::default()
            },
        );
        job.wrap = if self.truncate {
            TextWrapping::truncate_at_width(self.wrap)
        } else {
            TextWrapping { max_width: self.wrap, ..Default::default() }
        };
        job.halign = self.halign;
        painter.layout_job(job)
    }
}

pub fn paint(painter: &Painter, pos: Pos2, g: &Arc<Galley>, color: Color32) {
    painter.galley_with_override_text_color(pos, g.clone(), color);
}

/// Soft dark outline so text stays readable on any desktop background.
pub fn shadow(painter: &Painter, pos: Pos2, g: &Arc<Galley>, strength: f32, color: [f32; 3]) {
    let col = rgb(color, 0.22 * strength);
    let offsets = [
        (0.0, 2.5), (1.8, 1.8), (-1.8, 1.8), (2.2, 0.0), (-2.2, 0.0), (1.4, -1.4), (-1.4, -1.4),
        (0.0, -1.6), (0.0, 4.0),
    ];
    for (dx, dy) in offsets {
        paint(painter, pos + vec2(dx, dy), g, col);
    }
}

pub fn glow(painter: &Painter, pos: Pos2, g: &Arc<Galley>, color: Color32) {
    for (dx, dy) in [(0.0, 0.0), (2.0, 0.0), (-2.0, 0.0), (0.0, 2.0), (0.0, -2.0)] {
        paint(painter, pos + vec2(dx, dy), g, color);
    }
}

// ---------------------------------------------------------------- icons

pub enum Icon {
    Close,
    Pin(bool),
    ToWidget,
    ToPlayer,
    Play,
    Pause,
    Next,
    Prev,
    Opacity,
    Palette,
    Sparkle,
    /// A vinyl record: opens the fullscreen turntable.
    Record,
}

pub fn icon(painter: &Painter, r: Rect, icon: Icon, c: Color32) {
    let s = Stroke::new(1.6, c);
    match icon {
        Icon::Close => {
            painter.line_segment([r.left_top(), r.right_bottom()], s);
            painter.line_segment([r.right_top(), r.left_bottom()], s);
        }
        Icon::Pin(on) => {
            let head = Rect::from_center_size(r.center() - vec2(0.0, r.height() * 0.18), vec2(r.width() * 0.62, r.height() * 0.5));
            if on {
                painter.rect_filled(head, 2.0, c);
            } else {
                painter.rect_stroke(head, 2.0, s, egui::StrokeKind::Inside);
            }
            painter.line_segment([pos2(r.center().x, head.bottom()), pos2(r.center().x, r.bottom() + 1.0)], s);
            painter.line_segment([pos2(r.left(), head.bottom()), pos2(r.right(), head.bottom())], s);
        }
        Icon::ToWidget => {
            painter.rect_stroke(r, 2.5, s, egui::StrokeKind::Inside);
            let small = Rect::from_min_max(r.center(), r.right_bottom()).shrink(2.0);
            painter.rect_filled(small, 1.5, c);
        }
        Icon::ToPlayer => {
            let d = r.width() * 0.38;
            for (corner, sx, sy) in [(r.left_top(), 1.0, 1.0), (r.right_bottom(), -1.0, -1.0)] {
                painter.line_segment([corner, corner + vec2(sx * d, 0.0)], s);
                painter.line_segment([corner, corner + vec2(0.0, sy * d)], s);
            }
            painter.line_segment([r.left_top() + vec2(2.0, 2.0), r.right_bottom() - vec2(2.0, 2.0)], s);
        }
        Icon::Play => {
            let pts = vec![r.left_top() + vec2(r.width() * 0.12, 0.0), pos2(r.right(), r.center().y), r.left_bottom() + vec2(r.width() * 0.12, 0.0)];
            painter.add(Shape::convex_polygon(pts, c, Stroke::NONE));
        }
        Icon::Pause => {
            let w = r.width() * 0.3;
            painter.rect_filled(Rect::from_min_size(r.left_top() + vec2(r.width() * 0.08, 0.0), vec2(w, r.height())), 1.5, c);
            painter.rect_filled(Rect::from_min_size(pos2(r.right() - r.width() * 0.08 - w, r.top()), vec2(w, r.height())), 1.5, c);
        }
        Icon::Next | Icon::Prev => {
            let next = matches!(icon, Icon::Next);
            let (x0, x1) = if next { (r.left(), r.right() - 3.0) } else { (r.right(), r.left() + 3.0) };
            let pts = vec![pos2(x0, r.top()), pos2(x1, r.center().y), pos2(x0, r.bottom())];
            painter.add(Shape::convex_polygon(pts, c, Stroke::NONE));
            let bx = if next { r.right() - 1.5 } else { r.left() + 1.5 };
            painter.line_segment([pos2(bx, r.top()), pos2(bx, r.bottom())], Stroke::new(2.4, c));
        }
        Icon::Record => {
            let rad = r.width() / 2.0 + 1.0;
            painter.circle_filled(r.center(), rad, c);
            painter.circle_stroke(r.center(), rad * 0.68, Stroke::new(0.8, Color32::from_black_alpha(140)));
            painter.circle_filled(r.center(), rad * 0.32, Color32::from_black_alpha(170));
            painter.circle_filled(r.center(), rad * 0.1, c);
        }
        Icon::Palette => {
            let rad = r.width() / 2.0;
            painter.circle_stroke(r.center(), rad, s);
            for (dx, dy) in [(-0.35, -0.2), (0.0, -0.45), (0.35, -0.2), (0.25, 0.25)] {
                painter.circle_filled(r.center() + vec2(dx * rad * 1.1, dy * rad * 1.1), rad * 0.17, c);
            }
        }
        Icon::Sparkle => {
            let (cx, cy, rr) = (r.center().x, r.center().y, r.width() / 2.0);
            let k = rr * 0.22;
            let pts = [pos2(cx, cy - rr),
                pos2(cx + k, cy - k),
                pos2(cx + rr, cy),
                pos2(cx + k, cy + k),
                pos2(cx, cy + rr),
                pos2(cx - k, cy + k),
                pos2(cx - rr, cy),
                pos2(cx - k, cy - k)];
            // The star is concave: fill it as four convex kites around the center.
            for i in 0..4 {
                let tri = vec![pts[i * 2], pts[i * 2 + 1], r.center(), pts[(i * 2 + 7) % 8]];
                painter.add(Shape::convex_polygon(tri, c, Stroke::NONE));
            }
        }
        Icon::Opacity => {
            let rad = r.width() / 2.0;
            painter.circle_stroke(r.center(), rad, s);
            let pts: Vec<Pos2> = (0..=12)
                .map(|i| {
                    let a = (-90.0 + 180.0 * i as f32 / 12.0_f32).to_radians();
                    r.center() + vec2(a.cos(), a.sin()) * rad
                })
                .collect();
            painter.add(Shape::convex_polygon(pts, c, Stroke::NONE));
        }
    }
}
