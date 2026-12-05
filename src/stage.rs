//! Fullscreen "stage": a turntable whose tonearm tracks the song like a real
//! one, with a record-swap animation between tracks, in five scenes:
//!
//! - Café:    clean and simple, a photographic oak turntable beside the lyrics.
//! - Karaoke: an elegant lounge stage, a black-and-gold deck, guided
//!   sing-along lyrics and a waveform of the song.
//! - Home:    a cosy room at night in 8-bit pixel art (starry window,
//!   crackling fire) with a pixel-art turntable on the table.
//! - Night:   a forest beneath a starry sky and tonight's Moon in its real
//!   phase, with a moonlit turntable, clock, calendar, and quote for the music.
//! - Minimalist: a cream drafting sheet with red and black details.
//!
//! Turntable geometry is in "record units" (the record's radius is 1.0) and
//! projected to the screen, optionally squashed vertically for a 3/4 view.

use std::f32::consts::{PI, TAU};

use eframe::egui::{
    epaint::{Mesh, Vertex},
    pos2, vec2, Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, TextureHandle, TextureId, Vec2,
};
use serde::{Deserialize, Serialize};

use crate::draw;
use crate::theme::Look;

// ---------------------------------------------------------------- scenes

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Scene {
    #[default]
    Cafe,
    Karaoke,
    Home,
    Night,
    Minimalist,
}

impl Scene {
    pub const ALL: [Scene; 5] = [Scene::Cafe, Scene::Karaoke, Scene::Home, Scene::Night, Scene::Minimalist];

    pub fn name(self, es: bool) -> &'static str {
        match (self, es) {
            (Scene::Cafe, true) => "Cafetería",
            (Scene::Cafe, false) => "Café",
            (Scene::Karaoke, _) => "Karaoke",
            (Scene::Home, true) => "Hogar",
            (Scene::Home, false) => "Home",
            (Scene::Night, true) => "Noche",
            (Scene::Night, false) => "Night",
            (Scene::Minimalist, true) => "Minimalista",
            (Scene::Minimalist, false) => "Minimalist",
        }
    }

    pub fn next(self) -> Self {
        let i = Self::ALL.iter().position(|s| *s == self).unwrap_or(0);
        Self::ALL[(i + 1) % Self::ALL.len()]
    }

    /// Colors for the lyrics drawn over this scene.
    pub fn look(self, minimalist_dark: bool) -> Look {
        let (top, bottom, fg, accent, accent2, light) = match self {
            Scene::Cafe => (0xF3ECE2, 0xE7DCCB, 0x3B2A20, 0xC8643B, 0x8C5A3C, 1.0),
            Scene::Karaoke => (0x0B0F1E, 0x141A2E, 0xFBF6EC, 0xE6C27A, 0xE8A9A0, 0.0),
            Scene::Home => (0x2B1D24, 0x1E141A, 0xFFF4E2, 0xFFC35C, 0xFF7A45, 0.0),
            // Low, warm light for dark rooms: soft white and a dim yellow.
            Scene::Night => (0x04060D, 0x0A0E1A, 0xEDE9DF, 0xCDB66E, 0x9C8C5E, 0.0),
            Scene::Minimalist if minimalist_dark => (0x201E1D, 0x151414, 0xF2E8DB, 0xEF787B, 0xAD9990, 0.0),
            Scene::Minimalist => (0xFAF6ED, 0xF0E8DB, 0x24211E, 0xA62227, 0x8C7770, 1.0),
        };
        Look {
            bg_top: hex(top),
            bg_bottom: hex(bottom),
            fg: hex(fg),
            accent: hex(accent),
            accent2: hex(accent2),
            light,
            glow: 0.0,
            lava: 0.0,
            blobs: [hex(accent); 4],
        }
    }

    /// A turntable built for the scene.
    pub fn deck_style(self) -> DeckStyle {
        match self {
            // Light oak with a cream top and a copper arm.
            Scene::Cafe => DeckStyle {
                plinth: hex(0xD2A877),
                plinth_side: hex(0x9C6E43),
                metal: hex(0xE2D6C4),
                mat: hex(0x2A2420),
                accent: hex(0xC8643B),
                finish: Finish::Wood,
                label_font: draw::bold(),
            },
            // Piano-black lacquer with gold.
            Scene::Karaoke => DeckStyle {
                plinth: hex(0x101219),
                plinth_side: hex(0x050609),
                metal: hex(0xD9B873),
                mat: hex(0x0C0D12),
                accent: hex(0xE6C27A),
                finish: Finish::Lacquer,
                label_font: draw::bold(),
            },
            // A cream retro console in big pixels, like the room around it.
            Scene::Home => DeckStyle {
                plinth: hex(0xE6D6B0),
                plinth_side: hex(0x8E7A58),
                metal: hex(0xC9CED6),
                mat: hex(0x3A3036),
                accent: hex(0xE0483C),
                finish: Finish::Pixel,
                label_font: draw::bold(),
            },
            // A dim silhouette caught by moonlight.
            Scene::Night => DeckStyle {
                plinth: hex(0x0E111A),
                plinth_side: hex(0x07080D),
                metal: hex(0x4F5670),
                mat: hex(0x090B11),
                accent: hex(0xB8A363),
                finish: Finish::Night,
                label_font: draw::bold(),
            },
            Scene::Minimalist => DeckStyle::draft(&self.look(false)),
        }
    }
}

pub fn hex(c: u32) -> [f32; 3] {
    [((c >> 16) & 255) as f32 / 255.0, ((c >> 8) & 255) as f32 / 255.0, (c & 255) as f32 / 255.0]
}

// ---------------------------------------------------------------- deck physics

/// 33⅓ rpm in radians per second.
const OMEGA: f32 = 100.0 / 3.0 * TAU / 60.0;
/// Lead-in and run-out groove radii.
const R_OUT: f32 = 0.95;
const R_IN: f32 = 0.40;
const PIVOT: [f32; 2] = [1.38, -0.82];
const ARM_LEN: f32 = 1.5;
/// Arm parked on its rest, pointing straight down.
const REST: f32 = PI / 2.0;

// Record-change timeline (seconds).
const LIFT_END: f32 = 0.55;
const OUT_END: f32 = 1.25;
const IN_END: f32 = 1.95;
const SWAP_END: f32 = 2.7;

pub struct DeckInput {
    pub has_track: bool,
    pub playing: bool,
    /// How far through the song, 0..1.
    pub progress: f32,
}

pub struct Deck {
    /// Platter rotation, radians.
    spin: f32,
    omega: f32,
    /// Tonearm angle around its pivot, radians.
    arm: f32,
    /// 0 = stylus in the groove, 1 = cued up.
    lift: f32,
    swap: Option<f32>,
    has_record: bool,
    last_label: Option<Label>,
    old_label: Option<Label>,
}

/// What's printed on the record: the album cover, and a tiny copy of it for
/// the pixel-art deck.
#[derive(Clone)]
pub struct Label {
    pub tex: TextureHandle,
    pub mini: std::sync::Arc<Mini>,
}

/// The cover shrunk to MINI×MINI colors.
pub struct Mini(pub Vec<[f32; 3]>);
pub const MINI: usize = 12;

impl Mini {
    pub fn from_image(img: &eframe::egui::ColorImage) -> Self {
        let [w, h] = img.resolution();
        let pixels = img.pixels();
        let mut out = vec![[0.0; 3]; MINI * MINI];
        if w == 0 || h == 0 {
            return Self(out);
        }
        for (k, px) in out.iter_mut().enumerate() {
            let (cx, cy) = (k % MINI, k / MINI);
            let (x0, x1) = (cx * w / MINI, ((cx + 1) * w / MINI).max(cx * w / MINI + 1));
            let (y0, y1) = (cy * h / MINI, ((cy + 1) * h / MINI).max(cy * h / MINI + 1));
            let mut sum = [0.0f32; 3];
            let mut n = 0.0f32;
            // Every second pixel is plenty for an average.
            for y in (y0..y1.min(h)).step_by(2) {
                for x in (x0..x1.min(w)).step_by(2) {
                    let c = pixels[y * w + x];
                    sum[0] += c.r() as f32;
                    sum[1] += c.g() as f32;
                    sum[2] += c.b() as f32;
                    n += 1.0;
                }
            }
            let n = n.max(1.0) * 255.0;
            *px = [sum[0] / n, sum[1] / n, sum[2] / n];
        }
        Self(out)
    }
}

impl Default for Deck {
    fn default() -> Self {
        Self { spin: 0.0, omega: 0.0, arm: REST, lift: 1.0, swap: None, has_record: false, last_label: None, old_label: None }
    }
}

/// The arm angle that puts the stylus on the groove of radius `r`: where the
/// arm's circle around its pivot crosses that groove.
fn groove_angle(r: f32) -> f32 {
    arm_angle_for(r, vec2(PIVOT[0], PIVOT[1]), ARM_LEN)
}

/// The same for any arm: pivot relative to the spindle, and its length.
fn arm_angle_for(r: f32, p: Vec2, len: f32) -> f32 {
    let d = p.length();
    let dir = -p / d;
    let a = (len * len - r * r + d * d) / (2.0 * d);
    let h = (len * len - a * a).max(0.0).sqrt();
    let base = p + dir * a;
    let perp = vec2(-dir.y, dir.x);
    let (s1, s2) = (base + perp * h, base - perp * h);
    // The crossing on the near (lower right) side of the record.
    let s = if s1.y > s2.y { s1 } else { s2 };
    let v = s - p;
    v.y.atan2(v.x)
}

fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Deck {
    /// Call when the song changes. With `animate`, the old record is lifted
    /// off and the new one dropped on; otherwise it just swaps.
    pub fn track_changed(&mut self, has_track: bool, animate: bool) {
        if !has_track {
            return; // Player stopped: the record stays, the arm parks.
        }
        if animate {
            self.old_label = self.last_label.take();
            self.swap = Some(if self.has_record { 0.0 } else { OUT_END });
        } else {
            self.swap = None;
            self.last_label = None;
            self.arm = REST;
            self.lift = 1.0;
        }
        self.has_record = true;
    }

    pub fn update(&mut self, dt: f32, input: &DeckInput, label: Option<&Label>) {
        let ended = input.progress >= 0.997;
        let mut want = if input.has_track && !ended {
            Some(groove_angle(R_OUT - (R_OUT - R_IN) * input.progress.clamp(0.0, 1.0)))
        } else {
            None
        };
        let mut motor = input.has_track && input.playing && !ended;

        if let Some(t) = self.swap.as_mut() {
            *t += dt;
            let t = *t;
            if t < IN_END {
                want = None;
            }
            if t > LIFT_END && t < IN_END {
                motor = false;
            }
            if t >= OUT_END {
                self.old_label = None;
            }
            if t >= SWAP_END {
                self.swap = None;
            }
        }
        if self.swap.is_none_or(|t| t >= OUT_END) && label.is_some() {
            self.last_label = label.cloned();
        }

        // Like a cue lever: lift before any real move, lower once there.
        let target = want.unwrap_or(REST);
        let far = (target - self.arm).abs() > 0.012;
        let down = want.is_some() && input.playing && !far;
        let lift_to = if down { 0.0 } else { 1.0 };
        let step = dt / 0.45;
        self.lift = if self.lift < lift_to { (self.lift + step).min(lift_to) } else { (self.lift - step).max(lift_to) };
        if self.lift > 0.85 || !far {
            let max = 0.9 * dt;
            let delta = (target - self.arm) * (1.0 - (-dt * 4.0).exp());
            self.arm += delta.clamp(-max, max);
        }

        let w = if motor { OMEGA } else { 0.0 };
        let k = if w > self.omega { 2.5 } else { 0.9 };
        self.omega += (w - self.omega) * (1.0 - (-dt * k).exp());
        if self.omega < 0.002 && w == 0.0 {
            self.omega = 0.0;
        }
        self.spin = (self.spin + self.omega * dt) % TAU;
    }

    /// Record position during a swap: (vertical offset in record units, alpha, scale, showing the old record).
    fn record_pose(&self) -> (f32, f32, f32, bool) {
        let Some(t) = self.swap else { return (0.0, if self.has_record { 1.0 } else { 0.0 }, 1.0, false) };
        if t < LIFT_END {
            (0.0, 1.0, 1.0, true)
        } else if t < OUT_END {
            let k = ease((t - LIFT_END) / (OUT_END - LIFT_END));
            (-2.6 * k, 1.0 - k, 1.0 + 0.07 * k, true)
        } else if t < IN_END {
            let k = ease((t - OUT_END) / (IN_END - OUT_END));
            (-2.6 * (1.0 - k), k, 1.0 + 0.07 * (1.0 - k), false)
        } else {
            (0.0, 1.0, 1.0, false)
        }
    }
}

// ---------------------------------------------------------------- deck drawing

pub struct DeckStyle {
    pub plinth: [f32; 3],
    pub plinth_side: [f32; 3],
    pub metal: [f32; 3],
    pub mat: [f32; 3],
    pub accent: [f32; 3],
    pub finish: Finish,
    pub label_font: eframe::egui::FontFamily,
}

impl DeckStyle {
    pub fn draft(look: &Look) -> Self {
        let (plinth, side, metal, mat) = if look.is_light() {
            (0xF8F1E4, 0xD8CDBA, 0x302A26, 0x262221)
        } else {
            (0x2A2725, 0x191716, 0xA19688, 0x151413)
        };
        Self { plinth: hex(plinth), plinth_side: hex(side), metal: hex(metal), mat: hex(mat), accent: look.accent, finish: Finish::Draft, label_font: draw::bold() }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Finish {
    /// Oak grain and a cream top panel.
    Wood,
    /// Black lacquer with a long reflection and a gold edge.
    Lacquer,
    /// Pixel art.
    Pixel,
    /// Dark, outlined by moonlight, nothing bright.
    Night,
    /// A cream chassis with a fine drafting line around the edge.
    Draft,
}

/// Where a deck fits inside `rect`: (platter center, pixels per record unit).
pub fn deck_fit(rect: Rect, sy: f32) -> (Pos2, f32) {
    let scale = (rect.width() / 3.15).min(rect.height() / (2.6 * sy + 0.3));
    (rect.center() - vec2(0.225 * scale, 0.05 * scale), scale)
}

/// Like `deck_fit`, but standing on a table: the front of the plinth rests
/// on the bottom of `rect`.
pub fn deck_on(rect: Rect, sy: f32) -> (Pos2, f32) {
    let (c, s) = deck_fit(rect, sy);
    if sy >= 0.99 {
        return (c, s);
    }
    let up = (1.0 - sy * sy).max(0.0).sqrt();
    (pos2(c.x, rect.bottom() - 1.25 * sy * s - 0.16 * s * up - 2.0), s)
}

struct Proj {
    c: Pos2,
    s: f32,
    sy: f32,
    /// How much height lifts things up the screen (0 in a top view).
    up: f32,
}

impl Proj {
    fn p(&self, x: f32, y: f32) -> Pos2 {
        pos2(self.c.x + x * self.s, self.c.y + y * self.s * self.sy)
    }
    /// A point `z` units above the deck.
    fn pz(&self, x: f32, y: f32, z: f32) -> Pos2 {
        self.p(x, y) - vec2(0.0, z * self.s * self.up)
    }
    fn ring(&self, cx: f32, cy: f32, r: f32, n: usize) -> Vec<Pos2> {
        (0..n).map(|i| {
            let a = i as f32 / n as f32 * TAU;
            self.p(cx + r * a.cos(), cy + r * a.sin())
        })
        .collect()
    }
    fn rounded(&self, x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> Vec<Pos2> {
        let mut pts = Vec::with_capacity(40);
        let corners = [(x1 - r, y0 + r, -PI / 2.0), (x1 - r, y1 - r, 0.0), (x0 + r, y1 - r, PI / 2.0), (x0 + r, y0 + r, PI)];
        for (cx, cy, a0) in corners {
            for k in 0..=8 {
                let a = a0 + k as f32 / 8.0 * PI / 2.0;
                pts.push(self.p(cx + r * a.cos(), cy + r * a.sin()));
            }
        }
        pts
    }
}

fn shifted(pts: &[Pos2], d: Vec2) -> Vec<Pos2> {
    pts.iter().map(|p| *p + d).collect()
}

/// A pixel grid to snap the pixel-art deck to: cell size and an origin on it.
#[derive(Clone, Copy)]
pub struct PixelGrid {
    pub cell: f32,
    pub origin: Pos2,
}

#[allow(clippy::too_many_arguments)]
pub fn draw_deck(
    painter: &Painter,
    center: Pos2,
    scale: f32,
    sy: f32,
    deck: &Deck,
    st: &DeckStyle,
    label: Option<&Label>,
    time: f32,
    grid: Option<PixelGrid>,
    plinth_texture: Option<TextureId>,
) {
    let pr = Proj { c: center, s: scale, sy, up: (1.0 - sy * sy).max(0.0).sqrt() };
    if st.finish == Finish::Pixel {
        let grid = grid.unwrap_or(PixelGrid { cell: (scale * 0.045).max(3.0), origin: center });
        draw_deck_pixel(painter, &pr, deck, st, label, time, grid);
        return;
    }
    let thick = 0.16 * scale * pr.up + 2.0;
    let night = st.finish == Finish::Night;

    // Plinth with a soft contact shadow and (in 3/4 view) a visible side.
    let plinth = pr.rounded(-1.3, -1.25, 1.75, 1.25, 0.14);
    for i in (1..=6).rev() {
        let d = i as f32 * scale * 0.025;
        painter.add(Shape::convex_polygon(shifted(&plinth, vec2(d * 0.3, d * 0.9 + thick)), draw::black(0.05), Stroke::NONE));
    }
    if thick > 2.5 {
        for i in 0..=4 {
            let d = thick * i as f32 / 4.0;
            painter.add(Shape::convex_polygon(shifted(&plinth, vec2(0.0, d)), draw::rgb(st.plinth_side, 1.0), Stroke::NONE));
        }
    }
    if let Some(texture) = plinth_texture {
        let chassis = Rect::from_min_max(pr.p(-1.3, -1.25), pr.p(1.75, 1.25));
        let uv = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
        painter.image(texture, chassis, uv, Color32::from_gray(204));
    } else {
        painter.add(Shape::convex_polygon(plinth.clone(), draw::rgb(st.plinth, 1.0), Stroke::new(1.0, draw::rgb(draw::mix(st.plinth, [1.0; 3], 0.25), 0.8))));
    }
    match st.finish {
        Finish::Wood => {
            // Oak grain running along the plinth, and a soft sheen.
            let dark = draw::mix(st.plinth, st.plinth_side, 0.7);
            for k in 0..15 {
                let y0 = -1.13 + k as f32 * 0.161;
                let ph = rnd(k, 31) * TAU;
                let amp = 0.012 + rnd(k, 32) * 0.03;
                let pts: Vec<Pos2> = (0..=24)
                    .map(|i| {
                        let x = -1.2 + i as f32 / 24.0 * 2.85;
                        pr.p(x, y0 + amp * (x * 2.1 + ph).sin() + 0.01 * (x * 7.0 + ph).sin())
                    })
                    .collect();
                painter.add(Shape::line(pts, Stroke::new((scale * 0.006).max(1.0), draw::rgb(dark, 0.18 + 0.12 * rnd(k, 33)))));
            }
            painter.add(Shape::convex_polygon(pr.rounded(-1.24, -1.19, 1.69, -0.2, 0.1), draw::white(0.14), Stroke::NONE));
        }
        Finish::Lacquer => {
            // A long reflection across the lacquer, and a gold edge.
            for (x0, w, a) in [(-0.35_f32, 0.42_f32, 0.06_f32), (0.35, 0.12, 0.045)] {
                let band = vec![pr.p(x0, -1.2), pr.p(x0 + w, -1.2), pr.p(x0 + w - 0.5, 1.2), pr.p(x0 - 0.5, 1.2)];
                painter.add(Shape::convex_polygon(band, draw::white(a), Stroke::NONE));
            }
            painter.add(Shape::closed_line(plinth.clone(), Stroke::new((scale * 0.009).max(1.2), draw::rgb(st.metal, 0.85))));
        }
        Finish::Night if plinth_texture.is_none() => {
            // Only an edge of moonlight.
            painter.add(Shape::closed_line(plinth.clone(), Stroke::new((scale * 0.006).max(1.0), draw::rgb(hex(0x8E9AC4), 0.22))));
        }
        Finish::Draft => {
            painter.add(Shape::closed_line(plinth.clone(), Stroke::new(1.0, draw::rgb(st.metal, 0.55))));
            let line = Stroke::new(0.9, draw::rgb(st.accent, 0.76));
            painter.line_segment([pr.p(1.12, -1.10), pr.p(1.60, -1.10)], line);
        }
        Finish::Night | Finish::Pixel => {}
    }

    // Controls: power LED, start button, 33/45 speed, pitch slider.
    let playing = deck.omega > 0.5;
    let led = pr.p(-1.12, -1.05);
    let dim = if night { 0.45 } else { 1.0 };
    if playing {
        painter.circle_filled(led, scale * 0.06, draw::rgb(st.accent, 0.25 * dim));
    }
    painter.circle_filled(led, scale * 0.022, draw::rgb(if playing { st.accent } else { st.plinth_side }, dim));
    painter.add(Shape::ellipse_filled(pr.p(-1.08, 1.02), vec2(scale * 0.085, scale * 0.085 * sy), draw::rgb(st.metal, 1.0)));
    painter.add(Shape::ellipse_filled(pr.p(-1.08, 1.02), vec2(scale * 0.06, scale * 0.06 * sy), draw::rgb(draw::mix(st.metal, [0.0; 3], 0.15), 1.0)));
    for (i, label) in ["33", "45"].iter().enumerate() {
        let c = pr.p(-0.83 + i as f32 * 0.2, 1.03);
        let on = i == 0;
        let r = Rect::from_center_size(c, vec2(scale * 0.16, scale * 0.08 * sy.max(0.6)));
        painter.rect_filled(r, scale * 0.02, draw::rgb(if on { st.accent } else { draw::mix(st.plinth, [0.0; 3], 0.2) }, (if on && playing { 1.0 } else { 0.85 }) * dim));
        if scale * 0.06 >= 7.0 {
            painter.text(c, Align2::CENTER_CENTER, *label, FontId::new(scale * 0.06, st.label_font.clone()), draw::rgb(if on { [0.08; 3] } else { st.metal }, 0.9));
        }
    }
    painter.add(Shape::line_segment([pr.p(1.58, 0.45), pr.p(1.58, 1.05)], Stroke::new(scale * 0.025, draw::black(0.35))));
    let knob = pr.p(1.58, 0.75);
    painter.rect_filled(Rect::from_center_size(knob, vec2(scale * 0.11, scale * 0.05 * sy.max(0.6))), scale * 0.01, draw::rgb(st.metal, 1.0));

    // Platter: side, rim with strobe dots that turn with it, then the mat.
    if thick > 2.5 {
        let side = pr.ring(0.0, 0.0, 1.06, 96);
        painter.add(Shape::convex_polygon(shifted(&side, vec2(0.0, thick * 0.45)), draw::rgb(draw::mix(st.metal, [0.0; 3], 0.45), 1.0), Stroke::NONE));
    }
    painter.add(Shape::convex_polygon(pr.ring(0.0, 0.0, 1.06, 96), draw::rgb(st.metal, 1.0), Stroke::NONE));
    for i in 0..48 {
        let a = deck.spin + i as f32 / 48.0 * TAU;
        painter.circle_filled(pr.p(1.035 * a.cos(), 1.035 * a.sin()), (scale * 0.009).max(0.8), draw::black(0.45));
    }
    painter.add(Shape::convex_polygon(pr.ring(0.0, 0.0, 1.015, 96), draw::rgb(st.mat, 1.0), Stroke::NONE));

    // The record, lifted off / dropped on during a swap.
    let (oy, alpha, rs, old) = deck.record_pose();
    if alpha > 0.01 {
        let lifted = (-oy / 2.6).clamp(0.0, 1.0);
        let rp = Proj { c: pr.p(0.0, oy) - vec2(0.0, lifted * scale * 0.12), s: scale * rs, sy, up: pr.up };
        if lifted > 0.0 {
            painter.add(Shape::ellipse_filled(pr.p(0.0, oy * 0.3), vec2(scale, scale * sy), draw::black(0.25 * alpha * (1.0 - lifted))));
        }
        let lbl = if old { deck.old_label.as_ref().map(|l| l.tex.id()) } else { label.map(|l| l.tex.id()) };
        draw_record(painter, &rp, deck.spin, alpha, lbl, st);
    }

    // Spindle
    painter.circle_filled(pr.pz(0.0, 0.0, 0.03), scale * 0.022, draw::rgb(st.metal, 1.0));

    draw_arm(painter, &pr, deck, st, time);
}

/// Is (x, y) inside the rounded rect?
fn in_rrect(x: f32, y: f32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> bool {
    if x < x0 || x > x1 || y < y0 || y > y1 {
        return false;
    }
    let cx = x.clamp(x0 + r, x1 - r);
    let cy = y.clamp(y0 + r, y1 - r);
    (x - cx).powi(2) + (y - cy).powi(2) <= r * r
}

fn seg_dist(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_sq().max(1e-6)).clamp(0.0, 1.0);
    (p - (a + ab * t)).length()
}

/// The same turntable as pixel art: every part is worked out per cell of a
/// coarse grid (aligned with the painting's own pixels) and drawn as square
/// blocks, so the needle, the spin and the record swap still animate.
fn draw_deck_pixel(painter: &Painter, pr: &Proj, deck: &Deck, st: &DeckStyle, label: Option<&Label>, time: f32, grid: PixelGrid) {
    let (s, sy, c) = (pr.s, pr.sy, pr.c);
    let cell = grid.cell.max(2.0);
    let thick = 0.16 * s * pr.up + cell;
    let thick_u = thick / (s * sy);
    let playing = deck.omega > 0.5;

    // Tonearm geometry, on screen.
    let (px, py) = (PIVOT[0], PIVOT[1]);
    let u = vec2(deck.arm.cos(), deck.arm.sin());
    let z = 0.1 + 0.09 * deck.lift + 0.004 * (time * 1.7).sin() * deck.lift;
    let head = vec2(px, py) + u * ARM_LEN;
    let tail = vec2(px, py) - u * 0.2;
    let hv = vec2((deck.arm + 0.36).cos(), (deck.arm + 0.36).sin());
    let tip = head + hv * 0.17;
    let cw = (vec2(px, py) - u * 0.2, vec2(px, py) - u * 0.4);
    let at = |v: Vec2, z: f32| pr.pz(v.x, v.y, z);
    let arm_w = (s * 0.026).max(cell * 0.75);
    let rest = vec2(px, py + ARM_LEN * 0.74);

    // The record during a swap.
    let (oy, alpha, rs, old) = deck.record_pose();
    let lifted = (-oy / 2.6).clamp(0.0, 1.0);
    let rc = pr.p(0.0, oy) - vec2(0.0, lifted * s * 0.12);
    let rec_label = if old { deck.old_label.as_ref() } else { label };
    let mini = rec_label.map(|l| l.mini.clone());

    let accent = st.accent;
    let dark_metal = draw::mix(st.metal, [0.0; 3], 0.5);
    let vinyl = [hex(0x15151B), hex(0x1D1D26)];

    let pick = |p: Pos2, i: i32, j: i32| -> Option<Color32> {
        let x = (p.x - c.x) / s;
        let y = (p.y - c.y) / (s * sy);
        // Tonearm, on top of everything.
        let cap = at(vec2(px, py), z + 0.02);
        if (p - cap).length() < (s * 0.075).max(cell) {
            return Some(draw::rgb(draw::mix(st.metal, [1.0; 3], 0.25), 1.0));
        }
        if seg_dist(p, at(head, z), at(tip, z)) < (s * 0.045).max(cell * 0.9) {
            let near_tip = (p - at(tip, z)).length() < (at(tip, z) - at(head, z)).length() * 0.55;
            return Some(draw::rgb(if near_tip { accent } else { hex(0x2A2522) }, 1.0));
        }
        if seg_dist(p, at(cw.0, z), at(cw.1, z)) < (s * 0.07).max(cell) {
            return Some(draw::rgb(dark_metal, 1.0));
        }
        if seg_dist(p, at(tail, z), at(head, z)) < arm_w {
            return Some(draw::rgb(st.metal, 1.0));
        }
        if seg_dist(p, at(rest, 0.0), at(rest, 0.1)) < (s * 0.02).max(cell * 0.6) {
            return Some(draw::rgb(dark_metal, 1.0));
        }
        let base = pr.pz(px, py, 0.04);
        let e = vec2((p.x - base.x) / (s * 0.17), (p.y - base.y) / (s * 0.17 * sy));
        if e.length() < 1.0 {
            return Some(draw::rgb(if e.y < -0.3 { st.metal } else { dark_metal }, 1.0));
        }
        // Spindle.
        if (p - pr.pz(0.0, 0.0, 0.03)).length() < (s * 0.024).max(cell * 0.6) {
            return Some(draw::rgb([0.92; 3], 1.0));
        }
        // Record: dissolves in and out pixel by pixel.
        if alpha > 0.01 {
            let rx = (p.x - rc.x) / (s * rs);
            let ry = (p.y - rc.y) / (s * rs * sy);
            let r = (rx * rx + ry * ry).sqrt();
            let show = alpha >= 0.99 || rnd((i * 7919 + j * 104_729) as u32, 5) < alpha;
            if r < 1.0 && show {
                let a = ry.atan2(rx);
                if r < 0.34 {
                    let la = a - deck.spin;
                    if let Some(m) = &mini {
                        let k = r / 0.34 * 0.5;
                        let ux = ((0.5 + k * la.cos()) * MINI as f32).clamp(0.0, MINI as f32 - 1.0) as usize;
                        let uy = ((0.5 + k * la.sin()) * MINI as f32).clamp(0.0, MINI as f32 - 1.0) as usize;
                        return Some(draw::rgb(m.0[uy * MINI + ux], 1.0));
                    }
                    let mark = (la.rem_euclid(TAU / 3.0)) < 0.35 && r > 0.08;
                    return Some(draw::rgb(if mark { draw::mix(accent, [0.0; 3], 0.4) } else { accent }, 1.0));
                }
                if r > 0.975 {
                    return Some(draw::rgb(hex(0x0B0B0F), 1.0));
                }
                // The light catches the grooves in one fixed spot.
                let da = (a - (-2.3)).rem_euclid(TAU);
                let da = da.min(TAU - da);
                if r > 0.42 && da < 0.14 {
                    return Some(draw::rgb(hex(0x44445A), 1.0));
                }
                if [0.82_f32, 0.69, 0.56].iter().any(|g| (r - g).abs() < 0.014) {
                    return Some(draw::rgb(hex(0x0A0A0D), 1.0));
                }
                return Some(draw::rgb(vinyl[((r * 18.0) as usize) % 2], 1.0));
            }
        }
        // Platter: rim with turning strobe marks, then the mat.
        let r = (x * x + y * y).sqrt();
        if r < 1.06 {
            if r > 1.0 {
                let a = y.atan2(x) - deck.spin;
                let dot = ((a / TAU * 24.0).rem_euclid(1.0)) < 0.45;
                return Some(draw::rgb(if dot { dark_metal } else { st.metal }, 1.0));
            }
            return Some(draw::rgb(st.mat, 1.0));
        }
        let ys = y - thick_u * 0.45;
        if (x * x + ys * ys).sqrt() < 1.06 && y > 0.0 {
            return Some(draw::rgb(dark_metal, 1.0));
        }
        // Plinth top: controls, a lit back edge, wood grain.
        if in_rrect(x, y, -1.3, -1.25, 1.75, 1.25, 0.14) {
            if (vec2(x + 1.12, y + 1.05)).length() < 0.06 {
                return Some(draw::rgb(if playing { accent } else { st.plinth_side }, 1.0));
            }
            if (vec2(x + 1.08, y - 1.02)).length() < 0.09 {
                return Some(draw::rgb(st.metal, 1.0));
            }
            if (y - 1.03).abs() < 0.05 && (x + 0.83).abs() < 0.08 {
                return Some(draw::rgb(accent, 1.0));
            }
            if (y - 1.03).abs() < 0.05 && (x + 0.63).abs() < 0.08 {
                return Some(draw::rgb(st.plinth_side, 1.0));
            }
            if (x - 1.58).abs() < 0.03 && (0.45..1.05).contains(&y) {
                return Some(draw::rgb(st.plinth_side, 1.0));
            }
            if (x - 1.58).abs() < 0.07 && (y - 0.75).abs() < 0.05 {
                return Some(draw::rgb(st.metal, 1.0));
            }
            let cell_u = cell / (s * sy);
            if y < -1.25 + cell_u {
                return Some(draw::rgb(draw::mix(st.plinth, [1.0; 3], 0.3), 1.0));
            }
            // A darker trim band along the front, like an old console.
            if y > 0.82 {
                return Some(draw::rgb(draw::mix(st.plinth, st.plinth_side, 0.45), 1.0));
            }
            return Some(draw::rgb(st.plinth, 1.0));
        }
        // Plinth front and shadow.
        if in_rrect(x, y - thick_u, -1.3, -1.25, 1.75, 1.25, 0.14) {
            return Some(draw::rgb(st.plinth_side, 1.0));
        }
        if in_rrect(x - 0.04, y - thick_u - 0.1, -1.3, -1.25, 1.75, 1.25, 0.14) {
            return Some(draw::black(0.35));
        }
        None
    };

    // Cells covering the deck, the lifted arm and a record in the air.
    let lift_top = if deck.swap.is_some() { 3.0 } else { 0.0 };
    let x0 = c.x - 1.4 * s;
    let x1 = c.x + 1.85 * s;
    let y0 = c.y - (1.35 + lift_top) * s * sy - 0.35 * s * pr.up;
    let y1 = c.y + 1.45 * s * sy + thick + 0.15 * s * sy;
    let i0 = ((x0 - grid.origin.x) / cell).floor() as i32;
    let i1 = ((x1 - grid.origin.x) / cell).ceil() as i32;
    let j0 = ((y0 - grid.origin.y) / cell).floor() as i32;
    let j1 = ((y1 - grid.origin.y) / cell).ceil() as i32;
    for j in j0..j1 {
        let top = grid.origin.y + j as f32 * cell;
        let mut run: Option<(i32, Color32)> = None;
        for i in i0..=i1 {
            let col = if i < i1 { pick(pos2(grid.origin.x + (i as f32 + 0.5) * cell, top + cell * 0.5), i, j) } else { None };
            match (run, col) {
                (Some((_, rc)), Some(cc)) if rc == cc => {}
                _ => {
                    if let Some((start, rc)) = run {
                        let r = Rect::from_min_max(pos2(grid.origin.x + start as f32 * cell, top), pos2(grid.origin.x + i as f32 * cell, top + cell));
                        painter.rect_filled(r, 0.0, rc);
                    }
                    run = col.map(|cc| (i, cc));
                }
            }
        }
    }
}

fn draw_record(painter: &Painter, pr: &Proj, spin: f32, alpha: f32, label: Option<TextureId>, st: &DeckStyle) {
    let vinyl = [0.045, 0.04, 0.045];
    painter.add(Shape::convex_polygon(pr.ring(0.0, 0.0, 1.0, 120), draw::rgb(vinyl, alpha), Stroke::new(1.0, draw::black(0.6 * alpha))));
    // Grooves, with darker gaps between tracks (skipped while fading: thin
    // translucent rings shimmer).
    let mut r: f32 = 0.97;
    let mut i = 0;
    while r > 0.37 && alpha > 0.97 {
        let gap = [0.82_f32, 0.69, 0.56].iter().any(|g| (r - g).abs() < 0.006);
        let stroke = if gap {
            Stroke::new(1.6, draw::black(0.7 * alpha))
        } else {
            Stroke::new(0.7, draw::white((if i % 2 == 0 { 0.035 } else { 0.02 }) * alpha))
        };
        painter.add(Shape::closed_line(pr.ring(0.0, 0.0, r, 96), stroke));
        r -= 0.013;
        i += 1;
    }
    // Light catching the grooves: two fixed wedges (the light doesn't turn).
    for (a0, strength) in [(-2.3_f32, 0.16_f32), (0.84, 0.09)] {
        let mut mesh = Mesh::default();
        let n = 14;
        for k in 0..=n {
            let u = k as f32 / n as f32;
            let a = a0 + (u - 0.5) * 0.7;
            let w = (PI * u).sin().powf(1.5) * strength * alpha;
            let c = Color32::from_white_alpha((w * 255.0) as u8);
            mesh.colored_vertex(pr.p(0.38 * a.cos(), 0.38 * a.sin()), c);
            mesh.colored_vertex(pr.p(0.98 * a.cos(), 0.98 * a.sin()), c);
        }
        for k in 0..n as u32 {
            let b = k * 2;
            mesh.add_triangle(b, b + 1, b + 2);
            mesh.add_triangle(b + 1, b + 3, b + 2);
        }
        painter.add(Shape::mesh(mesh));
    }

    // Label: the album cover, turning with the record.
    let lr = 0.34;
    match label {
        Some(tex) => {
            let k = if st.finish == Finish::Night { 0.55 } else { 1.0 };
            let v = (k * alpha * 255.0) as u8;
            let tint = Color32::from_rgba_premultiplied(v, v, v, (alpha * 255.0) as u8);
            let mut mesh = Mesh::with_texture(tex);
            mesh.vertices.push(Vertex { pos: pr.p(0.0, 0.0), uv: pos2(0.5, 0.5), color: tint });
            let n = 64;
            for k in 0..n {
                let a = k as f32 / n as f32 * TAU;
                let ua = a - spin;
                // Crop the square cover to a circle a little inside its edges.
                let uv = pos2(0.5 + 0.48 * ua.cos(), 0.5 + 0.48 * ua.sin());
                mesh.vertices.push(Vertex { pos: pr.p(lr * a.cos(), lr * a.sin()), uv, color: tint });
            }
            for k in 0..n as u32 {
                mesh.add_triangle(0, 1 + k, 1 + (k + 1) % n as u32);
            }
            painter.add(Shape::mesh(mesh));
        }
        None => {
            painter.add(Shape::convex_polygon(pr.ring(0.0, 0.0, lr, 64), draw::rgb(st.accent, alpha), Stroke::NONE));
            painter.add(Shape::closed_line(pr.ring(0.0, 0.0, lr * 0.72, 48), Stroke::new(1.2, draw::black(0.25 * alpha))));
            // Printed marks so you can see it turn.
            for k in 0..3 {
                let a = spin + k as f32 * TAU / 3.0;
                let (c, s) = (a.cos(), a.sin());
                painter.add(Shape::line_segment(
                    [pr.p(0.1 * c, 0.1 * s), pr.p(0.22 * c, 0.22 * s)],
                    Stroke::new((pr.s * 0.03).max(1.5), draw::black(0.35 * alpha)),
                ));
            }
        }
    }
    painter.add(Shape::closed_line(pr.ring(0.0, 0.0, lr, 64), Stroke::new(1.0, draw::black(0.4 * alpha))));
}

fn draw_arm(painter: &Painter, pr: &Proj, deck: &Deck, st: &DeckStyle, time: f32) {
    let s = pr.s;
    let (px, py) = (PIVOT[0], PIVOT[1]);
    let u = vec2(deck.arm.cos(), deck.arm.sin());
    let z = 0.1 + 0.09 * deck.lift + 0.004 * (time * 1.7).sin() * deck.lift;
    let metal = st.metal;
    let dark = draw::mix(metal, [0.0; 3], 0.55);

    // Arm rest post and pivot base.
    let rest = (px, py + ARM_LEN * 0.74);
    painter.add(Shape::ellipse_filled(pr.p(rest.0, rest.1), vec2(s * 0.05, s * 0.05 * pr.sy), draw::rgb(dark, 1.0)));
    painter.add(Shape::line_segment([pr.p(rest.0, rest.1), pr.pz(rest.0, rest.1, 0.1)], Stroke::new(s * 0.03, draw::rgb(metal, 1.0))));
    painter.add(Shape::ellipse_filled(pr.p(px, py), vec2(s * 0.2, s * 0.2 * pr.sy), draw::rgb(dark, 1.0)));
    painter.add(Shape::ellipse_filled(pr.pz(px, py, 0.04), vec2(s * 0.15, s * 0.15 * pr.sy), draw::rgb(metal, 1.0)));

    let head = vec2(px, py) + u * ARM_LEN;
    let tail = vec2(px, py) - u * 0.26;
    let hv = vec2((deck.arm + 0.36).cos(), (deck.arm + 0.36).sin());
    let tip = head + hv * 0.16;

    // Shadow on the deck, further away the higher the arm is.
    let sh = vec2(0.5, 0.8) * z;
    let shadow_w = s * 0.04;
    painter.add(Shape::line(
        vec![pr.p(tail.x + sh.x, tail.y + sh.y), pr.p(head.x + sh.x, head.y + sh.y), pr.p(tip.x + sh.x, tip.y + sh.y)],
        Stroke::new(shadow_w, draw::black(0.28 - 0.1 * deck.lift)),
    ));

    let grow = 1.0 + 0.06 * deck.lift * (1.0 - pr.up);
    // Tube
    let a = pr.pz(tail.x, tail.y, z);
    let b = pr.pz(head.x, head.y, z);
    painter.add(Shape::line_segment([a, b], Stroke::new(s * 0.036 * grow, draw::rgb(draw::mix(metal, [0.0; 3], 0.12), 1.0))));
    let n = vec2(-(b - a).y, (b - a).x).normalized() * s * 0.008;
    painter.add(Shape::line_segment([a - n, b - n], Stroke::new(s * 0.01 * grow, draw::white(0.55))));
    // Counterweight
    let cw0 = vec2(px, py) - u * 0.2;
    let cw1 = vec2(px, py) - u * 0.38;
    painter.add(Shape::line_segment([pr.pz(cw0.x, cw0.y, z), pr.pz(cw1.x, cw1.y, z)], Stroke::new(s * 0.13 * grow, draw::rgb(dark, 1.0))));
    painter.add(Shape::line_segment([pr.pz(cw0.x, cw0.y, z), pr.pz(cw1.x, cw1.y, z)], Stroke::new(s * 0.09 * grow, draw::rgb(draw::mix(metal, dark, 0.4), 1.0))));
    // Headshell + cartridge, angled in toward the spindle, with a finger lift.
    let hp = pr.pz(head.x, head.y, z);
    let tp = pr.pz(tip.x, tip.y, z);
    painter.add(Shape::line_segment([hp, tp], Stroke::new(s * 0.085 * grow, draw::rgb(draw::mix(dark, [0.0; 3], 0.3), 1.0))));
    let c0 = head + hv * 0.07;
    painter.add(Shape::line_segment([pr.pz(c0.x, c0.y, z), tp], Stroke::new(s * 0.06 * grow, draw::rgb(st.accent, 0.95))));
    let side = vec2(-hv.y, hv.x);
    let f0 = head + hv * 0.05 + side * 0.04;
    let f1 = f0 + side * 0.09;
    painter.add(Shape::line_segment([pr.pz(f0.x, f0.y, z), pr.pz(f1.x, f1.y, z)], Stroke::new(s * 0.014, draw::rgb(metal, 1.0))));
    // Pivot cap
    painter.add(Shape::ellipse_filled(pr.pz(px, py, z + 0.02), vec2(s * 0.07, s * 0.07 * pr.sy.max(0.5)), draw::rgb(draw::mix(metal, [1.0; 3], 0.2), 1.0)));
}

// ---------------------------------------------------------------- photographic deck

/// The café's turntable as a photograph (made with ElevenLabs, Seedream):
/// the deck without its tonearm, the tonearm on its own (cut from the same
/// shot so it lines up) and the arm's soft shadow. The cover is laid over
/// the blank label and turns; the arm swings over the record as the song
/// plays. Coordinates are pixels of `deck-real.webp`.
mod real {
    pub const SIZE: [f32; 2] = [1671.0, 1324.0];
    pub const RECORD: [f32; 2] = [696.0, 644.0];
    pub const RECORD_R: f32 = 466.0;
    pub const LABEL: [f32; 2] = [694.0, 634.0];
    pub const LABEL_R: [f32; 2] = [166.0, 159.0];
    pub const PIVOT: [f32; 2] = [1388.0, 264.0];
    pub const STYLUS: [f32; 2] = [1308.0, 1099.0];
    /// Where `arm-real.webp` (and its shadow) sits on the deck.
    pub const ARM_AT: [f32; 2] = [1240.0, 52.0];
    pub const ARM_SIZE: [f32; 2] = [268.0, 1097.0];
}

/// Pictures decoded on a worker thread the first time they're needed.
pub struct LazyArt {
    files: &'static [&'static [u8]],
    tex: Option<Vec<TextureHandle>>,
    pending: Option<std::sync::mpsc::Receiver<Vec<eframe::egui::ColorImage>>>,
}

impl LazyArt {
    pub const fn new(files: &'static [&'static [u8]]) -> Self {
        Self { files, tex: None, pending: None }
    }

    pub fn get(&mut self, ctx: &eframe::egui::Context) -> Option<Vec<TextureHandle>> {
        if let Some(t) = &self.tex {
            return Some(t.clone());
        }
        if let Some(rx) = &self.pending {
            let imgs = rx.try_recv().ok()?;
            let opts = eframe::egui::TextureOptions {
                mipmap_mode: Some(eframe::egui::TextureFilter::Linear),
                ..eframe::egui::TextureOptions::LINEAR
            };
            let t: Vec<_> = imgs.into_iter().enumerate().map(|(i, img)| ctx.load_texture(format!("lazy-art-{i}"), img, opts)).collect();
            self.tex = Some(t.clone());
            self.pending = None;
            return Some(t);
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        let files = self.files;
        std::thread::spawn(move || {
            let imgs: Vec<_> = files
                .iter()
                .filter_map(|b| image::load_from_memory(b).ok())
                .map(|img| {
                    let rgba = img.into_rgba8();
                    eframe::egui::ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], &rgba)
                })
                .collect();
            if imgs.len() == files.len() {
                let _ = tx.send(imgs);
                ctx.request_repaint();
            }
        });
        self.pending = Some(rx);
        None
    }
}

/// The photographic deck: deck, tonearm, tonearm shadow.
pub const REAL_DECK: &[&[u8]] = &[
    include_bytes!("../assets/scenes/deck-real.webp"),
    include_bytes!("../assets/scenes/arm-real.webp"),
    include_bytes!("../assets/scenes/arm-real-shadow.webp"),
];

/// The full Moon (made with ElevenLabs, Seedream); its phase is drawn over it.
pub const MOON: &[&[u8]] = &[include_bytes!("../assets/scenes/moon.webp")];
const NIGHT_CANOPY: &[&[u8]] = &[include_bytes!("../assets/scenes/night-canopy.webp")];
const NIGHT_TURNTABLE: &[&[u8]] = &[include_bytes!("../assets/scenes/night-turntable.webp")];

/// Where the photographic deck goes in `rect`: (top-left, screen px per photo px).
pub fn real_deck_fit(rect: Rect) -> (Pos2, f32) {
    let k = (rect.width() / real::SIZE[0]).min(rect.height() / real::SIZE[1]);
    (rect.center() - vec2(real::SIZE[0], real::SIZE[1]) * k / 2.0, k)
}

/// A texture drawn as a quad turned by `angle` around `pivot` (screen).
fn turned_image(painter: &Painter, tex: TextureId, rect: Rect, pivot: Pos2, angle: f32, tint: Color32) {
    let (s, c) = angle.sin_cos();
    let turn = |p: Pos2| {
        let v = p - pivot;
        pivot + vec2(v.x * c - v.y * s, v.x * s + v.y * c)
    };
    let mut mesh = Mesh::with_texture(tex);
    for (p, uv) in [(rect.left_top(), pos2(0.0, 0.0)), (rect.right_top(), pos2(1.0, 0.0)), (rect.left_bottom(), pos2(0.0, 1.0)), (rect.right_bottom(), pos2(1.0, 1.0))] {
        mesh.vertices.push(Vertex { pos: turn(p), uv, color: tint });
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 3, 2);
    painter.add(Shape::mesh(mesh));
}

pub fn draw_real_deck(painter: &Painter, rect: Rect, deck: &Deck, tex: &[TextureHandle], label: Option<&Label>, accent: [f32; 3]) {
    let (o, k) = real_deck_fit(rect);
    let at = |p: [f32; 2]| o + vec2(p[0], p[1]) * k;
    let full = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    painter.image(tex[0].id(), Rect::from_min_size(o, vec2(real::SIZE[0], real::SIZE[1]) * k), full, Color32::WHITE);

    // The label: the cover, turning with the record. During a record swap
    // the old cover fades out and the new one in over the blank label.
    let (_, alpha, _, old) = deck.record_pose();
    let lbl = if old { deck.old_label.as_ref() } else { label };
    let lc = at(real::LABEL);
    let (lrx, lry) = (real::LABEL_R[0] * k, real::LABEL_R[1] * k);
    let ring = |r: f32, a: f32| lc + vec2(a.cos() * lrx * r, a.sin() * lry * r);
    let n = 72;
    match lbl {
        Some(l) if alpha > 0.01 => {
            let tint = Color32::from_white_alpha((alpha * 255.0) as u8);
            let mut mesh = Mesh::with_texture(l.tex.id());
            mesh.vertices.push(Vertex { pos: lc, uv: pos2(0.5, 0.5), color: tint });
            for i in 0..n {
                let a = i as f32 / n as f32 * TAU;
                let ua = a - deck.spin;
                mesh.vertices.push(Vertex { pos: ring(1.0, a), uv: pos2(0.5 + 0.48 * ua.cos(), 0.5 + 0.48 * ua.sin()), color: tint });
            }
            for i in 0..n as u32 {
                mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n as u32);
            }
            painter.add(Shape::mesh(mesh));
        }
        _ => {
            // No cover: the blank label gets a printed ring and a mark that turns.
            painter.add(Shape::closed_line((0..n).map(|i| ring(0.78, i as f32 / n as f32 * TAU)).collect(), Stroke::new((1.6 * k * 2.0).max(1.0), draw::rgb(accent, 0.55))));
            let arc: Vec<Pos2> = (0..=16).map(|i| ring(0.62, deck.spin + i as f32 / 16.0 * 1.2)).collect();
            painter.add(Shape::line(arc, Stroke::new((6.0 * k).max(1.5), draw::rgb(accent, 0.7))));
        }
    }
    // Paper edge and a soft darkening toward it, so the label sits in the photo.
    let mut shade = Mesh::default();
    for i in 0..=n {
        let a = i as f32 / n as f32 * TAU;
        shade.colored_vertex(ring(0.8, a), Color32::TRANSPARENT);
        shade.colored_vertex(ring(1.0, a), draw::black(0.18));
    }
    for i in 0..n as u32 {
        let b = i * 2;
        shade.add_triangle(b, b + 1, b + 2);
        shade.add_triangle(b + 1, b + 3, b + 2);
    }
    painter.add(Shape::mesh(shade));
    // The light's fixed sheen across the label.
    glow(painter, ring(0.45, -2.3), vec2(lrx * 0.7, lry * 0.45), draw::white(0.07));
    // Spindle.
    let sp = at(real::LABEL);
    painter.circle_filled(sp + vec2(2.0, 3.0) * k, 11.0 * k, draw::black(0.35));
    painter.circle_filled(sp, 10.0 * k, draw::rgb([0.72, 0.72, 0.74], 1.0));
    painter.circle_filled(sp - vec2(3.0, 3.0) * k, 4.0 * k, draw::white(0.8));

    // Tonearm: the deck's swing, mapped onto this arm.
    let rp = vec2(real::PIVOT[0] - real::RECORD[0], real::PIVOT[1] - real::RECORD[1]) / real::RECORD_R;
    let rest_v = vec2(real::STYLUS[0] - real::PIVOT[0], real::STYLUS[1] - real::PIVOT[1]);
    let len = rest_v.length() / real::RECORD_R;
    let rest = rest_v.y.atan2(rest_v.x);
    let out = arm_angle_for(R_OUT, rp, len);
    let inn = arm_angle_for(R_IN, rp, len);
    let (s_out, s_in) = (groove_angle(R_OUT), groove_angle(R_IN));
    let f = if deck.arm <= s_out { (deck.arm - REST) / (s_out - REST) } else { 1.0 + (deck.arm - s_out) / (s_in - s_out) };
    let angle = if f <= 1.0 { rest + (out - rest) * f } else { out + (inn - out) * (f - 1.0) };
    let turn = angle - rest;

    let pivot = at(real::PIVOT);
    // Lifted, the arm comes a touch closer and its shadow falls further away.
    let grow = 1.0 + 0.012 * deck.lift;
    let arm_rect = Rect::from_min_size(at(real::ARM_AT), vec2(real::ARM_SIZE[0], real::ARM_SIZE[1]) * k);
    let arm_rect = Rect::from_min_max(pivot + (arm_rect.min - pivot) * grow, pivot + (arm_rect.max - pivot) * grow);
    let off = vec2(14.0 + 22.0 * deck.lift, 20.0 + 30.0 * deck.lift) * k;
    turned_image(painter, tex[2].id(), arm_rect.translate(off), pivot + off, turn, Color32::from_black_alpha((150.0 - 50.0 * deck.lift) as u8));
    turned_image(painter, tex[1].id(), arm_rect, pivot, turn, Color32::WHITE);
}

// ---------------------------------------------------------------- painting helpers

/// A rect with a vertical gradient.
pub fn vgrad(painter: &Painter, r: Rect, top: Color32, bottom: Color32) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(r.left_top(), top);
    mesh.colored_vertex(r.right_top(), top);
    mesh.colored_vertex(r.left_bottom(), bottom);
    mesh.colored_vertex(r.right_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 3, 2);
    painter.add(Shape::mesh(mesh));
}

/// A faint drafting grid and registration marks around the cream sheet.
pub fn draft_paper(painter: &Painter, rect: Rect, look: &Look) {
    vgrad(painter, rect, draw::rgb(look.bg_top, 1.0), draw::rgb(look.bg_bottom, 1.0));
    let inset = (rect.height() * 0.048).min(rect.width() * 0.075);
    let frame = rect.shrink(inset);
    let step = (rect.height() * 0.032).max(rect.width() / 120.0).max(8.0);
    for i in 1..(frame.width() / step) as u32 {
        let x = frame.left() + i as f32 * step;
        let a = if i % 5 == 0 { 0.090 } else { 0.038 };
        painter.line_segment([pos2(x, frame.top()), pos2(x, frame.bottom())], Stroke::new(1.0, look.ink(a)));
    }
    for i in 1..(frame.height() / step) as u32 {
        let y = frame.top() + i as f32 * step;
        let a = if i % 5 == 0 { 0.090 } else { 0.038 };
        painter.line_segment([pos2(frame.left(), y), pos2(frame.right(), y)], Stroke::new(1.0, look.ink(a)));
    }
    painter.rect_stroke(frame, 0.0, Stroke::new(1.0, look.ink(0.29)), eframe::egui::StrokeKind::Inside);
    let mark = Stroke::new(1.2, draw::rgb(look.accent, 0.86));
    let lengths = [1.0, -1.0];
    for (x, sx) in [frame.left(), frame.right()].into_iter().zip(lengths) {
        for (y, sy) in [frame.top(), frame.bottom()].into_iter().zip(lengths) {
            let corner = pos2(x, y);
            painter.line_segment([corner, corner + vec2(sx * step * 0.7, 0.0)], mark);
            painter.line_segment([corner, corner + vec2(0.0, sy * step * 0.7)], mark);
        }
    }
}

/// A soft round light: `color` at the center fading to nothing at the edge.
pub fn glow(painter: &Painter, c: Pos2, radius: Vec2, color: Color32) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(c, color);
    let n = 48;
    for k in 0..n {
        let a = k as f32 / n as f32 * TAU;
        let inner = c + vec2(a.cos() * radius.x * 0.45, a.sin() * radius.y * 0.45);
        mesh.colored_vertex(inner, color.gamma_multiply(0.45));
    }
    for k in 0..n {
        let a = k as f32 / n as f32 * TAU;
        mesh.colored_vertex(c + vec2(a.cos() * radius.x, a.sin() * radius.y), Color32::TRANSPARENT);
    }
    let n = n as u32;
    for k in 0..n {
        let (i0, i1) = (1 + k, 1 + (k + 1) % n);
        let (o0, o1) = (1 + n + k, 1 + n + (k + 1) % n);
        mesh.add_triangle(0, i0, i1);
        mesh.add_triangle(i0, o0, o1);
        mesh.add_triangle(i0, o1, i1);
    }
    painter.add(Shape::mesh(mesh));
}

/// Deterministic pseudo-random number in 0..1.
fn rnd(i: u32, salt: u32) -> f32 {
    let mut x = i.wrapping_mul(0x9E37_79B9) ^ salt.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    (x & 0xFFFF) as f32 / 65535.0
}

// ---------------------------------------------------------------- night sky

const SKY_TOP: u32 = 0x04070E;
const SKY_BOTTOM: u32 = 0x0C1423;

/// A brief foreground pass across the turntable, with a pulse as it flies.
pub fn draw_firefly(painter: &Painter, center: Pos2, scale: f32, t: f32) {
    let flight = (t - 6.0).rem_euclid(24.0) / 3.6;
    if flight >= 1.0 {
        return;
    }

    let drift = (flight * TAU * 1.25).sin() * 0.42
        + (flight * TAU * 4.0).sin() * 0.06;
    let position = center + vec2(-1.6 + 3.7 * flight, drift) * scale;
    let pulse = 0.58 + 0.42 * (flight * TAU * 2.2).cos().powi(2);
    let opacity = (PI * flight).sin() * pulse;
    let radius = (scale * 0.023).clamp(1.1, 2.6);
    glow(painter, position, Vec2::splat(radius * 5.0), draw::rgb(hex(0xBFDB70), opacity * 0.34));
    painter.circle_filled(position, radius, draw::rgb(hex(0xE5F5A8), opacity * 0.92));
}

/// The night scene: a deep sky full of slowly twinkling stars, a faint
/// band of the Milky Way and shooting stars falling across the whole screen.
/// Everything stays dim so it's easy on the eyes in a dark room.
/// `moonlight` (0 new … 1 full) washes out the fainter stars and the Milky Way.
/// `moon` (center, radius) is where it hangs: stars fade in its glare.
pub fn night_sky(painter: &Painter, r: Rect, t: f32, moonlight: f32, moon: Option<(Pos2, f32)>) {
    let (w, h) = (r.width(), r.height());
    vgrad(painter, r, draw::rgb(hex(SKY_TOP), 1.0), draw::rgb(hex(SKY_BOTTOM), 1.0));
    // A faint diagonal band of the Milky Way.
    for k in 0..7 {
        let u = k as f32 / 6.0;
        let c = r.lerp_inside(vec2(0.65 - 0.23 * u, 0.08 + 0.87 * u));
        glow(painter, c, vec2(w * 0.19, h * 0.2), draw::rgb(hex(0x557AAA), 0.08 * (1.0 - 0.55 * moonlight)));
    }

    // Most stars are tiny; only the brighter ones get a halo.
    let n = ((w * h / 2500.0 * (1.0 - 0.45 * moonlight)) as u32).min(850);
    for i in 0..n {
        let p = pos2(r.left() + rnd(i, 201) * w, r.top() + rnd(i, 202) * h);
        let glare = moon.map_or(1.0, |(mc, mr)| (((p - mc).length() - mr) / (mr * (2.0 + 5.0 * moonlight))).clamp(0.0, 1.0));
        if glare <= 0.0 {
            continue;
        }
        let size = rnd(i, 203).powf(3.0);
        let tw = 0.55 + 0.45 * (t * (0.3 + rnd(i, 204) * 1.2) + rnd(i, 205) * TAU).sin();
        let warm = rnd(i, 206) > 0.8;
        let col = if warm { [1.0, 0.92, 0.75] } else { [0.85, 0.9, 1.0] };
        let tw = tw * glare;
        painter.circle_filled(p, 0.45 + size * 1.5, draw::rgb(col, (0.18 + 0.43 * size) * tw));
        if size > 0.65 {
            glow(painter, p, vec2(6.0, 6.0) * (1.0 + size), draw::rgb(col, 0.1 * tw));
        }
    }

    // Shooting stars: a few lanes, each with its own rhythm, falling down
    // and to the left across the screen.
    for lane in 0..4u32 {
        let period = 5.0 + rnd(lane, 211) * 6.0;
        let tt = t + rnd(lane, 212) * period;
        let n = (tt / period) as u32;
        let k = (tt % period) / 1.4; // 1.4 s to cross
        if k >= 1.0 {
            continue;
        }
        let seed = n.wrapping_mul(31).wrapping_add(lane * 977);
        let start = pos2(r.left() + w * (0.35 + rnd(seed, 213) * 0.7), r.top() - h * 0.05 + h * rnd(seed, 214) * 0.35);
        let dir = vec2(-1.0, 0.45 + rnd(seed, 215) * 0.35).normalized();
        let len = w * (0.35 + rnd(seed, 216) * 0.25);
        let ease_k = 1.0 - (1.0 - k).powi(2);
        let head = start + dir * len * ease_k;
        let fade = (PI * k).sin();
        let trail = w * 0.09 * (0.4 + 0.6 * fade);
        let segs = 10;
        for sgm in 0..segs {
            let a0 = sgm as f32 / segs as f32;
            let a1 = (sgm + 1) as f32 / segs as f32;
            let p0 = head - dir * trail * a0;
            let p1 = head - dir * trail * a1;
            painter.line_segment([p0, p1], Stroke::new(1.4 * (1.0 - a0), draw::rgb([1.0, 0.95, 0.82], 0.42 * fade * (1.0 - a0))));
        }
        glow(painter, head, vec2(8.0, 8.0), draw::rgb([1.0, 0.92, 0.7], 0.16 * fade));
        painter.circle_filled(head, 1.45, draw::rgb([1.0, 0.98, 0.9], 0.7 * fade));
    }
}

/// The sky's base color at height `y` in `r` (as `night_sky` paints it).
pub fn sky_color(r: Rect, y: f32) -> [f32; 3] {
    let k = ((y - r.top()) / r.height().max(1.0)).clamp(0.0, 1.0);
    draw::mix(hex(SKY_TOP), hex(SKY_BOTTOM), k)
}

/// The Moon at `c` (radius `r`) in its phase for `age` (0 new, 0.5 full):
/// the photo of the full Moon with the night side laid over it, a soft
/// terminator, a faint earthshine on the dark part and a halo that grows
/// with the light. Seen from the northern hemisphere (lit on the right
/// while waxing).
pub fn draw_moon(painter: &Painter, c: Pos2, r: f32, tex: Option<TextureId>, age: f32, sky: [f32; 3]) {
    let lit = crate::clock::moon_lit(age);
    let waxing = age < 0.5;
    // Seen through the air: a little dimmer and bluer than the photo.
    match tex {
        Some(t) => {
            painter.image(t, Rect::from_center_size(c, vec2(r, r) * 2.0), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::from_rgb(164, 171, 187));
        }
        None => {
            painter.circle_filled(c, r, draw::rgb(hex(0x929AAF), 1.0));
        }
    }
    painter.circle_filled(c, r * 1.005, draw::rgb([0.32, 0.4, 0.6], 0.07));

    // The night side takes the sky's own color (with a trace of earthshine),
    // so only the lit part shows; the terminator fades gently.
    let dark = draw::rgb(sky, 0.985);
    let k = (age * TAU).cos();
    let rows = 90;
    let soft = r * 0.12;
    let edge = r * 1.02;
    let mut mesh = Mesh::default();
    for i in 0..=rows {
        let y = -edge + 2.0 * edge * i as f32 / rows as f32;
        let half = (edge * edge - y * y).max(0.0).sqrt();
        let disc = (r * r - y * y).max(0.0).sqrt();
        let clamp = |x: f32| c.x + x.clamp(-half, half);
        let yy = c.y + y;
        if waxing {
            let t = k * disc;
            mesh.colored_vertex(pos2(clamp(-half), yy), dark);
            mesh.colored_vertex(pos2(clamp(t - soft), yy), dark);
            mesh.colored_vertex(pos2(clamp(t + soft), yy), Color32::TRANSPARENT);
        } else {
            let t = -k * disc;
            mesh.colored_vertex(pos2(clamp(t - soft), yy), Color32::TRANSPARENT);
            mesh.colored_vertex(pos2(clamp(t + soft), yy), dark);
            mesh.colored_vertex(pos2(clamp(half), yy), dark);
        }
    }
    for i in 0..rows as u32 {
        let (a, b) = (i * 3, (i + 1) * 3);
        for col in 0..2 {
            mesh.add_triangle(a + col, a + col + 1, b + col);
            mesh.add_triangle(a + col + 1, b + col + 1, b + col);
        }
    }
    painter.add(Shape::mesh(mesh));

    // A soft limb: the edge melts a little into the sky.
    let mut limb = Mesh::default();
    let n = 96;
    for i in 0..=n {
        let a = i as f32 / n as f32 * TAU;
        let d = vec2(a.cos(), a.sin());
        limb.colored_vertex(c + d * r * 0.965, Color32::TRANSPARENT);
        limb.colored_vertex(c + d * r * 1.012, draw::rgb(sky, 0.55));
    }
    for i in 0..n as u32 {
        let b = i * 2;
        limb.add_triangle(b, b + 1, b + 2);
        limb.add_triangle(b + 1, b + 3, b + 2);
    }
    painter.add(Shape::mesh(limb));

    // Moonlight scattered by the air, over everything, centered on the lit part.
    let side = if waxing { 1.0 } else { -1.0 };
    let lc = c + vec2(side * r * 0.45 * (1.0 - lit), 0.0);
    glow(painter, lc, vec2(r, r) * 1.35, draw::rgb([0.95, 0.93, 0.85], 0.03 + 0.07 * lit));
    glow(painter, lc, vec2(r, r) * 3.2, draw::rgb([0.7, 0.76, 0.92], 0.02 + 0.06 * lit));
    glow(painter, lc, vec2(r, r) * 8.0, draw::rgb([0.45, 0.52, 0.75], 0.006 + 0.028 * lit));
}

/// One flame: three nested tongues from orange to pale yellow.
fn flame(painter: &Painter, base: Pos2, height: f32, width: f32, sway: f32, alpha: f32) {
    let layers = [(1.0, 1.0, [1.0, 0.42, 0.08], 0.55), (0.72, 0.62, [1.0, 0.68, 0.2], 0.75), (0.42, 0.32, [1.0, 0.93, 0.62], 0.9)];
    for (hk, wk, col, a) in layers {
        let (hh, ww) = (height * hk, width * wk);
        let n = 14;
        let mut mesh = Mesh::default();
        for k in 0..=n {
            let u = k as f32 / n as f32;
            let half = ww * 0.5 * (1.0 - u).powf(0.9) * (0.55 + 0.45 * (u * PI).sin());
            let cx = base.x + sway * u * u * hk;
            let y = base.y - u * hh;
            let c = draw::rgb(col, a * alpha * (1.0 - u * 0.85));
            mesh.colored_vertex(pos2(cx - half, y), c);
            mesh.colored_vertex(pos2(cx + half, y), c);
        }
        for k in 0..n as u32 {
            let b = k * 2;
            mesh.add_triangle(b, b + 1, b + 2);
            mesh.add_triangle(b + 1, b + 3, b + 2);
        }
        painter.add(Shape::mesh(mesh));
    }
}

// ---------------------------------------------------------------- painted scenes

/// Painted backgrounds made with ElevenLabs (GPT Image), one 21:9 and one
/// 16:9 version per scene so they fit both ultrawide and regular screens.
/// Positions are fractions of the picture's width and height.
pub struct Art {
    pub bytes: &'static [u8],
    /// Where the turntable stands, and how tilted it is (1 = seen from above).
    /// On a table, the deck's front edge rests on the bottom of this rect.
    pub deck: [f32; 4],
    pub deck_sy: f32,
    /// Where the song title and lyrics go.
    pub text: [f32; 4],
    pub fx: Fx,
    /// Pixel art: how many of its pixels fit across the picture (0 if painted).
    pub pixels: f32,
}

/// Animated touches layered over a painting.
pub enum Fx {
    /// Steam rising from the latte.
    Steam { cup: [f32; 2] },
    /// One spotlight, breathing slowly, with dust drifting through it.
    Spot { light: [f32; 2], floor_y: f32 },
    /// Flickering fire and candle, embers, twinkling stars.
    Hearth { fire: [f32; 2], fire_w: f32, candle: [f32; 2], sky: [f32; 4] },
}

pub fn art(scene: Scene, wide: bool) -> Option<Art> {
    Some(match (scene, wide) {
        (Scene::Cafe, true) => Art {
            bytes: include_bytes!("../assets/scenes/cafe-wide.jpg"),
            deck: [0.1, 0.05, 0.44, 0.95],
            deck_sy: 1.0,
            text: [0.5, 0.13, 0.88, 0.9],
            fx: Fx::Steam { cup: [0.055, 0.57] },
            pixels: 0.0,
        },
        (Scene::Cafe, false) => Art {
            bytes: include_bytes!("../assets/scenes/cafe.jpg"),
            deck: [0.09, 0.06, 0.43, 0.93],
            deck_sy: 1.0,
            text: [0.5, 0.13, 0.9, 0.9],
            fx: Fx::Steam { cup: [0.075, 0.64] },
            pixels: 0.0,
        },
        (Scene::Karaoke, true) => Art {
            bytes: include_bytes!("../assets/scenes/karaoke-wide.jpg"),
            deck: [0.057, 0.57, 0.219, 0.747],
            deck_sy: 0.21,
            text: [0.33, 0.08, 0.84, 0.8],
            fx: Fx::Spot { light: [0.53, 0.0], floor_y: 0.86 },
            pixels: 0.0,
        },
        (Scene::Karaoke, false) => Art {
            bytes: include_bytes!("../assets/scenes/karaoke.jpg"),
            deck: [0.094, 0.53, 0.239, 0.690],
            deck_sy: 0.24,
            text: [0.33, 0.07, 0.84, 0.76],
            fx: Fx::Spot { light: [0.55, 0.0], floor_y: 0.82 },
            pixels: 0.0,
        },
        (Scene::Home, true) => Art {
            bytes: include_bytes!("../assets/scenes/home8-wide.png"),
            deck: [0.31, 0.62, 0.69, 0.965],
            deck_sy: 0.32,
            text: [0.33, 0.07, 0.7, 0.62],
            fx: Fx::Hearth { fire: [0.875, 0.66], fire_w: 0.12, candle: [0.828, 0.14], sky: [0.075, 0.01, 0.235, 0.44] },
            pixels: 216.0,
        },
        (Scene::Home, false) => Art {
            bytes: include_bytes!("../assets/scenes/home8.png"),
            deck: [0.29, 0.55, 0.71, 0.945],
            deck_sy: 0.32,
            text: [0.28, 0.06, 0.71, 0.58],
            fx: Fx::Hearth { fire: [0.86, 0.64], fire_w: 0.15, candle: [0.826, 0.235], sky: [0.055, 0.1, 0.215, 0.6] },
            pixels: 216.0,
        },
        (Scene::Night | Scene::Minimalist, _) => return None,
    })
}

/// Which version suits a screen: the 21:9 one from about 2:1 up.
pub fn wants_wide(screen: Rect) -> bool {
    screen.width() / screen.height().max(1.0) >= 2.05
}

/// The painting scaled to cover the screen (cropping evenly on the long side).
pub struct Fit {
    origin: Pos2,
    size: Vec2,
}

impl Fit {
    pub fn cover(screen: Rect, img: Vec2) -> Self {
        let s = (screen.width() / img.x).max(screen.height() / img.y);
        let size = img * s;
        Self { origin: screen.center() - size / 2.0, size }
    }
    pub fn p(&self, nx: f32, ny: f32) -> Pos2 {
        self.origin + vec2(nx * self.size.x, ny * self.size.y)
    }
    pub fn rect(&self, r: [f32; 4]) -> Rect {
        Rect::from_min_max(self.p(r[0], r[1]), self.p(r[2], r[3]))
    }
    pub fn h(&self, n: f32) -> f32 {
        n * self.size.y
    }
    /// The pixel grid of a pixel-art picture `pixels` wide (None if painted).
    pub fn grid(&self, pixels: f32) -> Option<PixelGrid> {
        (pixels > 0.0).then(|| PixelGrid { cell: self.size.x / pixels, origin: self.origin })
    }
    pub fn draw(&self, painter: &Painter, tex: TextureId) {
        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        painter.image(tex, Rect::from_min_size(self.origin, self.size), uv, Color32::WHITE);
    }
}

/// The part of `r` left on screen when the crop only trims it; when most
/// of it would be cut off, `r` moved inside instead. Keeps the deck on its
/// table or stage, just smaller, on very wide screens.
pub fn trim_inside(r: Rect, bounds: Rect) -> Rect {
    let i = r.intersect(bounds);
    if i.width() >= r.width() * 0.4 && i.height() >= r.height() * 0.4 { i } else { keep_inside(r, bounds) }
}

/// `r` moved (and if needed shrunk) to sit inside `bounds`, for screens
/// whose shape crops the painting more than its layout expects.
pub fn keep_inside(r: Rect, bounds: Rect) -> Rect {
    let size = vec2(r.width().min(bounds.width()), r.height().min(bounds.height()));
    let mut min = r.center() - size / 2.0;
    // max(): rounding can leave the upper bound a hair below the lower one.
    min.x = min.x.clamp(bounds.left(), (bounds.right() - size.x).max(bounds.left()));
    min.y = min.y.clamp(bounds.top(), (bounds.bottom() - size.y).max(bounds.top()));
    Rect::from_min_size(min, size)
}

/// Loads the current scene's painting on a worker thread and keeps only
/// that one texture in memory.
pub struct SceneArt {
    loaded: Option<((Scene, bool), TextureHandle)>,
    pending: Option<((Scene, bool), std::sync::mpsc::Receiver<eframe::egui::ColorImage>)>,
    /// The café's photographic turntable.
    pub real_deck: LazyArt,
    /// The night's Moon.
    pub moon: LazyArt,
    /// The stationary overhead chassis behind the Night scene's animated deck.
    pub night_turntable: LazyArt,
    night_canopy: LazyArt,
}

impl Default for SceneArt {
    fn default() -> Self {
        Self {
            loaded: None,
            pending: None,
            real_deck: LazyArt::new(REAL_DECK),
            moon: LazyArt::new(MOON),
            night_turntable: LazyArt::new(NIGHT_TURNTABLE),
            night_canopy: LazyArt::new(NIGHT_CANOPY),
        }
    }
}

impl SceneArt {
    pub fn draw_night_canopy(&mut self, painter: &Painter, rect: Rect) {
        if let Some(textures) = self.night_canopy.get(painter.ctx()) {
            let uv = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
            painter.image(textures[0].id(), rect, uv, Color32::from_gray(82));
        }
    }

    pub fn get(&mut self, ctx: &eframe::egui::Context, scene: Scene, wide: bool) -> Option<TextureHandle> {
        let key = (scene, wide);
        if let Some((k, tex)) = &self.loaded
            && *k == key
        {
            return Some(tex.clone());
        }
        if let Some((k, rx)) = &self.pending
            && *k == key
        {
            let img = rx.try_recv().ok()?;
            let opts = eframe::egui::TextureOptions {
                mipmap_mode: Some(eframe::egui::TextureFilter::Linear),
                ..eframe::egui::TextureOptions::LINEAR
            };
            let tex = ctx.load_texture(format!("scene-{scene:?}-{wide}"), img, opts);
            self.loaded = Some((key, tex.clone()));
            self.pending = None;
            return Some(tex);
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let bytes = art(scene, wide)?.bytes;
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            if let Ok(img) = image::load_from_memory(bytes) {
                let rgba = img.into_rgba8();
                let size = [rgba.width() as usize, rgba.height() as usize];
                let _ = tx.send(eframe::egui::ColorImage::from_rgba_unmultiplied(size, &rgba));
                ctx.request_repaint();
            }
        });
        self.pending = Some((key, rx));
        None
    }
}

/// Animated touches over the painting. On pixel art (`grid`) they're drawn
/// as square pixels too.
pub fn draw_fx(painter: &Painter, fit: &Fit, fx: &Fx, t: f32, grid: Option<PixelGrid>) {
    // A square pixel snapped to the grid, or a dot.
    let dot = |p: Pos2, r: f32, c: Color32| match grid {
        Some(g) => {
            let i = ((p.x - g.origin.x) / g.cell).floor();
            let j = ((p.y - g.origin.y) / g.cell).floor();
            let n = (r * 2.0 / g.cell).round().max(1.0);
            painter.rect_filled(Rect::from_min_size(g.origin + vec2(i, j) * g.cell, vec2(n, n) * g.cell), 0.0, c);
        }
        None => {
            painter.circle_filled(p, r, c);
        }
    };
    match fx {
        Fx::Steam { cup } => {
            // Three soft wisps curling up from the cup.
            let base = fit.p(cup[0], cup[1]);
            let rise = fit.h(0.22);
            for w in 0..3 {
                let ph = w as f32 * 2.1;
                for k in 0..14 {
                    let u = ((t * 0.18 + w as f32 / 3.0 + k as f32 / 14.0) % 1.0).max(0.0);
                    let x = base.x + (u * 5.0 + t * 0.9 + ph).sin() * fit.h(0.018) * (0.4 + u) + (w as f32 - 1.0) * fit.h(0.012);
                    let y = base.y - u * rise;
                    let a = (u * PI).sin().powf(1.5) * 0.09;
                    let r = fit.h(0.012) + u * fit.h(0.03);
                    glow(painter, pos2(x, y), vec2(r, r), Color32::from_white_alpha((a * 255.0) as u8));
                }
            }
        }
        Fx::Spot { light, floor_y } => {
            // The spotlight breathes very slowly; dust turns in its beam.
            let apex = fit.p(light[0], light[1]);
            let breathe = 0.5 + 0.5 * (t * 0.45).sin();
            let pool = fit.h(*floor_y - light[1]);
            glow(painter, apex + vec2(0.0, pool * 0.3), vec2(pool * 0.55, pool * 0.45), draw::rgb([1.0, 0.82, 0.62], 0.035 + 0.03 * breathe));
            for i in 0..34 {
                let k = (rnd(i, 61) + t * (0.006 + rnd(i, 63) * 0.012)).rem_euclid(1.0);
                let y = apex.y + k * pool;
                let spread = pool * 0.32 * (0.25 + k);
                let x = apex.x + (rnd(i, 62) - 0.5) * 2.0 * spread + (t * 0.3 + rnd(i, 65) * TAU).sin() * fit.h(0.01);
                let tw = 0.5 + 0.5 * (t * (0.7 + rnd(i, 64) * 1.4) + rnd(i, 66) * TAU).sin();
                let edge = (PI * k).sin();
                painter.circle_filled(pos2(x, y), 0.7 + rnd(i, 67) * 1.1, draw::rgb([1.0, 0.9, 0.75], 0.3 * tw * edge));
            }
        }
        Fx::Hearth { fire, fire_w, candle, sky } => {
            let flicker = 0.8 + 0.12 * (t * 7.3).sin() * (t * 3.1).cos() + 0.08 * (t * 13.0).sin();
            let fp = fit.p(fire[0], fire[1]);
            let fw = fit.h(*fire_w) * fit.size.x / fit.size.y;
            // Firelight breathing on the wall and table.
            glow(painter, fp - vec2(0.0, fit.h(0.08)), vec2(fw * 2.6, fit.h(0.5)), draw::rgb([1.0, 0.55, 0.2], 0.1 * flicker));
            glow(painter, fp - vec2(0.0, fit.h(0.04)), vec2(fw * 0.7, fit.h(0.12)), draw::rgb([1.0, 0.7, 0.3], 0.2 * flicker));
            if grid.is_none() {
                // Live tongues over the painted fire.
                for i in 0..6 {
                    let fx = (i as f32 / 5.0 - 0.5) * fw * 0.55 + (rnd(i, 71) - 0.5) * fw * 0.1;
                    let ph = rnd(i, 72) * TAU;
                    let wob = 0.5 + 0.3 * (t * (2.6 + rnd(i, 73) * 2.4) + ph).sin() + 0.2 * (t * 7.0 + ph * 2.0).sin();
                    let hh = fit.h(0.13) * (0.4 + 0.6 * wob) * (1.0 - (fx / fw).abs());
                    let sway = (t * 2.1 + ph).sin() * fw * 0.05;
                    flame(painter, fp + vec2(fx, 0.0), hh, fw * 0.16, sway, 0.35);
                }
            } else {
                // Pixel flames: columns of blocks that grow and shrink.
                let g = grid.unwrap_or(PixelGrid { cell: 4.0, origin: fp });
                let cols = (fw * 0.5 / g.cell).round().max(3.0) as i32;
                for k in 0..cols {
                    let u = (k as f32 + 0.5) / cols as f32 - 0.5;
                    let ph = rnd(k as u32, 74) * TAU;
                    let wob = 0.5 + 0.5 * (t * (5.0 + rnd(k as u32, 75) * 4.0) + ph).sin();
                    let hmax = fit.h(0.11) * (1.0 - u.abs() * 1.6).max(0.15);
                    let n = ((hmax * (0.35 + 0.65 * wob)) / g.cell).round() as i32;
                    for m in 0..n {
                        let f = m as f32 / n.max(1) as f32;
                        let col = if f < 0.35 { [1.0, 0.95, 0.55] } else if f < 0.7 { [1.0, 0.7, 0.2] } else { [0.95, 0.35, 0.1] };
                        dot(fp + vec2(u * fw * 0.5, -fit.h(0.02) - m as f32 * g.cell), g.cell * 0.5, draw::rgb(col, 0.55));
                    }
                }
            }
            for i in 0..18 {
                let speed = 0.22 + rnd(i, 81) * 0.3;
                let k = (t * speed + rnd(i, 82)) % 1.0;
                let x = fp.x + (rnd(i, 83) - 0.5) * fw * 0.6 + (t * 2.0 + i as f32).sin() * fw * 0.06 * k;
                let y = fp.y - fit.h(0.04) - k * fit.h(0.3);
                dot(pos2(x, y), 1.0 + rnd(i, 84) * 1.4, draw::rgb([1.0, 0.65, 0.25], (1.0 - k) * 0.85));
            }
            let cp = fit.p(candle[0], candle[1]);
            glow(painter, cp, vec2(fit.h(0.05), fit.h(0.06)), draw::rgb([1.0, 0.75, 0.35], 0.18 * flicker));
            // Stars twinkling and the odd shooting star in the window.
            let sky_r = fit.rect(*sky);
            let clip = painter.with_clip_rect(sky_r);
            let cdot = |p: Pos2, r: f32, c: Color32| match grid {
                Some(g) => {
                    let i = ((p.x - g.origin.x) / g.cell).floor();
                    let j = ((p.y - g.origin.y) / g.cell).floor();
                    clip.rect_filled(Rect::from_min_size(g.origin + vec2(i, j) * g.cell, vec2(g.cell, g.cell)), 0.0, c);
                }
                None => {
                    clip.circle_filled(p, r, c);
                }
            };
            for i in 0..26 {
                let p = pos2(sky_r.left() + rnd(i, 91) * sky_r.width(), sky_r.top() + rnd(i, 92) * sky_r.height());
                let tw = ((t * (0.5 + rnd(i, 93) * 1.5) + rnd(i, 94) * TAU).sin() * 0.5 + 0.5).powf(4.0);
                let s = 1.0 + rnd(i, 95) * 1.2;
                if grid.is_none() {
                    glow(&clip, p, vec2(s * 5.0, s * 5.0), draw::white(0.25 * tw));
                }
                cdot(p, s * 0.8, draw::rgb([1.0, 0.98, 0.9], 0.9 * tw));
            }
            let cycle = 11.0;
            let k = (t % cycle) / 1.0;
            if k < 1.0 {
                let n = (t / cycle) as u32;
                let s0 = pos2(sky_r.left() + sky_r.width() * (0.1 + rnd(n, 96) * 0.4), sky_r.top() + sky_r.height() * (0.05 + rnd(n, 97) * 0.25));
                let head = s0 + vec2(sky_r.width() * 0.5, sky_r.height() * 0.2) * k;
                let tail = head - vec2(sky_r.width() * 0.14, sky_r.height() * 0.056);
                let a = (PI * k).sin();
                match grid {
                    Some(g) => {
                        let steps = ((head - tail).length() / g.cell).ceil().max(1.0) as i32;
                        for m in 0..=steps {
                            let f = m as f32 / steps as f32;
                            cdot(tail + (head - tail) * f, 1.0, draw::white(a * (0.2 + 0.8 * f)));
                        }
                    }
                    None => {
                        clip.line_segment([tail, head], Stroke::new(1.6, draw::white(0.7 * a)));
                        clip.circle_filled(head, 1.8, draw::white(a));
                    }
                }
            }
        }
    }
}
