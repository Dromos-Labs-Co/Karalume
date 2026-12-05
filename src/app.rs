use std::hash::{Hash, Hasher};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, pos2, vec2, Color32, CursorIcon, Id, Key, Painter, Pos2, Rect, ResizeDirection, Sense,
    Stroke, StrokeKind, TextureHandle, TextureOptions, Ui, ViewportCommand, WindowLevel,
};
use serde::{Deserialize, Serialize};

use crate::art::{self, Art};
use crate::draw::{self, Icon, Text};
use crate::karaoke;
use crate::lyrics::{self, LyricLine, Lyrics};
use crate::media::{Command, MediaWatcher, NowPlaying, Track};
use crate::meta::{self, Meta};
use crate::theme::{self, AlbumColors, FontMood, KStyle, Lava, Look, ThemeId};

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum Mode {
    Player,
    Widget,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    mode: Mode,
    /// Added to the playback position, for lyrics that are early/late.
    offset_ms: i64,
    /// Background opacity of the floating widget (0 = fully transparent).
    widget_opacity: f32,
    font_scale: f32,
    always_on_top: bool,
    theme: ThemeId,
    font: FontMood,
    karaoke: KStyle,
    /// Show a pronunciation subtitle under lyrics in non-Latin scripts.
    romanize: bool,
    player_size: [f32; 2],
    widget_size: [f32; 2],
    /// The first-run guide has been seen (or skipped).
    guide_done: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            mode: Mode::Player,
            offset_ms: 0,
            widget_opacity: 0.0,
            font_scale: 1.0,
            always_on_top: true,
            theme: ThemeId::Karalume,
            font: FontMood::Auto,
            karaoke: KStyle::Sweep,
            romanize: true,
            player_size: [400.0, 640.0],
            widget_size: [680.0, 190.0],
            guide_done: false,
        }
    }
}

enum LyricsState {
    NoTrack,
    Loading,
    Ready(Lyrics),
    Failed(String),
}

/// Our own steady playback clock; only resyncs to the player on real jumps,
/// so lyrics don't jitter with every poll.
struct Clock {
    key: String,
    base: f64,
    at: Instant,
    playing: bool,
}

impl Clock {
    fn now(&self) -> f64 {
        if self.playing {
            self.base + self.at.elapsed().as_secs_f64() * 1000.0
        } else {
            self.base
        }
    }

    fn sync(&mut self, key: &str, np: &NowPlaying) {
        let reported = np.position_now();
        if self.key != key || self.playing != np.playing || (reported - self.now()).abs() > 400.0 {
            self.key = key.to_string();
            self.base = reported;
            self.at = Instant::now();
            self.playing = np.playing;
        }
    }
}

struct Cover {
    id: u64,
    tex: TextureHandle,
    colors: AlbumColors,
}

/// Lyrics plus a pronunciation subtitle per line (None for Latin-script lines).
type LyricsMsg = (String, Result<(Lyrics, Vec<Option<String>>), String>);
type Channel<T> = (mpsc::Sender<T>, mpsc::Receiver<T>);

pub struct LyricApp {
    settings: Settings,
    media: MediaWatcher,
    now: Option<NowPlaying>,
    last_seen: Instant,
    track_key: String,
    lyrics: LyricsState,
    lyrics_ch: Channel<LyricsMsg>,
    meta_ch: Channel<(String, Meta)>,
    art_ch: Channel<(u64, Option<Art>)>,
    genre: Option<String>,
    roman: Vec<Option<String>>,
    meta_art: Option<(u64, Arc<Vec<u8>>)>,
    cover: Option<Cover>,
    art_pending: u64,
    clock: Clock,
    scroll: f32,
    look: Look,
    lava: Lava,
    show_panel: bool,
    demo: Option<NowPlaying>,
    toast: Option<(String, Instant)>,
    /// Clicks pass through the window while a game has the mouse.
    passthrough: bool,
    /// Last time another app had the mouse captured.
    captured_at: Option<Instant>,
    guide: Option<crate::guide::Guide>,
}

const OPACITY_STEPS: [f32; 4] = [0.0, 0.3, 0.55, 0.8];

impl LyricApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        crate::fonts::install(&cc.egui_ctx);
        cc.egui_ctx.set_visuals(egui::Visuals::dark());

        let mut settings: Settings = cc
            .storage
            .and_then(|s| eframe::get_value(s, "settings"))
            .unwrap_or_default();
        let args: Vec<String> = std::env::args().skip(1).collect();
        let mut open_panel = false;
        let mut open_guide = !settings.guide_done;
        let mut guide_step = 0;
        let mut demo = None;
        for (i, arg) in args.iter().enumerate() {
            let value = args.get(i + 1).map(|v| v.to_lowercase()).unwrap_or_default();
            match arg.as_str() {
                "--widget" => settings.mode = Mode::Widget,
                "--player" => settings.mode = Mode::Player,
                "--panel" => open_panel = true,
                "--guide" => {
                    open_guide = true;
                    guide_step = value.parse::<usize>().map_or(0, |n| n.saturating_sub(1));
                }
                // --demo "Artist" "Title" <start second> [duration]: simulate a track, no player needed.
                "--demo" => {
                    let artist = args.get(i + 1).cloned().unwrap_or_default();
                    let title = args.get(i + 2).cloned().unwrap_or_default();
                    let start: f64 = args.get(i + 3).and_then(|s| s.parse().ok()).unwrap_or(0.0);
                    let dur: u64 = args.get(i + 4).and_then(|s| s.parse().ok()).unwrap_or(300);
                    demo = Some(NowPlaying::demo(&title, &artist, dur * 1000, start * 1000.0));
                }
                "--romanize" => settings.romanize = value != "off",
                "--theme" => {
                    if let Some(t) = ThemeId::ALL.iter().find(|t| t.name().to_lowercase() == value) {
                        settings.theme = *t;
                    }
                }
                "--font" => {
                    if let Some(m) = FontMood::ALL.iter().find(|m| m.name().to_lowercase() == value) {
                        settings.font = *m;
                    }
                }
                "--karaoke" => {
                    if let Some(k) = KStyle::ALL.iter().find(|k| k.name().to_lowercase() == value) {
                        settings.karaoke = *k;
                    }
                }
                "--opacity" => {
                    if let Ok(v) = value.parse::<f32>() {
                        settings.widget_opacity = v.clamp(0.0, 1.0);
                    }
                }
                _ => {}
            }
        }
        if !settings.always_on_top {
            cc.egui_ctx.send_viewport_cmd(ViewportCommand::WindowLevel(WindowLevel::Normal));
        }
        if open_guide {
            // The guide is laid out for the player card.
            settings.mode = Mode::Player;
            settings.player_size = guide_size(settings.player_size);
        }
        let size = match settings.mode {
            Mode::Player => settings.player_size,
            Mode::Widget => settings.widget_size,
        };
        cc.egui_ctx.send_viewport_cmd(ViewportCommand::InnerSize(size.into()));

        Self {
            media: MediaWatcher::spawn(cc.egui_ctx.clone()),
            look: theme::target(settings.theme, "", None),
            settings,
            now: None,
            last_seen: Instant::now(),
            track_key: String::new(),
            lyrics: LyricsState::NoTrack,
            lyrics_ch: mpsc::channel(),
            meta_ch: mpsc::channel(),
            art_ch: mpsc::channel(),
            genre: None,
            roman: Vec::new(),
            meta_art: None,
            cover: None,
            art_pending: 0,
            clock: Clock { key: String::new(), base: 0.0, at: Instant::now(), playing: false },
            scroll: f32::NAN,
            lava: Lava::default(),
            show_panel: open_panel,
            demo,
            toast: None,
            passthrough: false,
            captured_at: None,
            guide: open_guide.then(|| crate::guide::Guide::at(guide_step)),
        }
    }

    fn request_lyrics(&mut self, track: Track, ctx: &egui::Context) {
        self.lyrics = LyricsState::Loading;
        let tx = self.lyrics_ch.0.clone();
        let ctx = ctx.clone();
        let key = track.key();
        std::thread::spawn(move || {
            let res = lyrics::fetch(&track).map(|l| {
                let roman = match &l {
                    Lyrics::Synced(lines) => {
                        crate::romanize::lines(&lines.iter().map(|x| x.text.as_str()).collect::<Vec<_>>())
                    }
                    Lyrics::Plain(lines) => crate::romanize::lines(lines),
                    _ => Vec::new(),
                };
                (l, roman)
            });
            let _ = tx.send((key, res));
            ctx.request_repaint();
        });
    }

    fn request_meta(&mut self, track: Track, ctx: &egui::Context) {
        let tx = self.meta_ch.0.clone();
        let ctx = ctx.clone();
        let key = track.key();
        std::thread::spawn(move || {
            let m = meta::fetch(&track);
            let _ = tx.send((key, m));
            ctx.request_repaint();
        });
    }

    fn decode_art(&mut self, id: u64, bytes: Arc<Vec<u8>>, ctx: &egui::Context) {
        self.art_pending = id;
        let tx = self.art_ch.0.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send((id, art::analyze(&bytes)));
            ctx.request_repaint();
        });
    }

    fn set_mode(&mut self, ctx: &egui::Context, mode: Mode) {
        if mode == self.settings.mode {
            return;
        }
        if let Some(r) = ctx.input(|i| i.viewport().inner_rect) {
            let s = [r.width(), r.height()];
            match self.settings.mode {
                Mode::Player => self.settings.player_size = s,
                Mode::Widget => self.settings.widget_size = s,
            }
        }
        self.settings.mode = mode;
        self.show_panel = false;
        let size = match mode {
            Mode::Player => self.settings.player_size,
            Mode::Widget => self.settings.widget_size,
        };
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(size.into()));
        self.scroll = f32::NAN;
    }

    fn open_guide(&mut self, ctx: &egui::Context) {
        self.set_mode(ctx, Mode::Player);
        let size = guide_size(ctx.input(|i| i.viewport().inner_rect).map_or(self.settings.player_size, |r| [r.width(), r.height()]));
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(size.into()));
        self.show_panel = false;
        self.guide = Some(crate::guide::Guide::new());
    }

    fn toggle_pin(&mut self, ctx: &egui::Context) {
        self.settings.always_on_top = !self.settings.always_on_top;
        let level = if self.settings.always_on_top { WindowLevel::AlwaysOnTop } else { WindowLevel::Normal };
        ctx.send_viewport_cmd(ViewportCommand::WindowLevel(level));
        self.show_toast(if self.settings.always_on_top { "Always on top" } else { "Not on top" });
    }

    fn nudge_offset(&mut self, delta: i64) {
        self.settings.offset_ms += delta;
        self.show_toast(&format!("Lyrics offset {:+.2}s", self.settings.offset_ms as f64 / 1000.0));
    }

    fn nudge_font(&mut self, delta: f32) {
        self.settings.font_scale = (self.settings.font_scale + delta).clamp(0.6, 2.0);
        self.show_toast(&format!("Text size {:.0}%", self.settings.font_scale * 100.0));
    }

    fn cycle_opacity(&mut self) {
        let cur = self.settings.widget_opacity;
        let idx = OPACITY_STEPS.iter().position(|v| (*v - cur).abs() < 0.01).unwrap_or(0);
        self.settings.widget_opacity = OPACITY_STEPS[(idx + 1) % OPACITY_STEPS.len()];
        self.show_toast(&format!("Background {:.0}%", self.settings.widget_opacity * 100.0));
    }

    fn cycle_theme(&mut self) {
        self.settings.theme = self.settings.theme.next();
        self.show_toast(&format!("Theme · {}", self.settings.theme.name()));
    }

    fn cycle_font(&mut self) {
        self.settings.font = self.settings.font.next();
        let label = self.font_label(self.settings.font);
        self.show_toast(&format!("Font · {label}"));
    }

    fn cycle_karaoke(&mut self) {
        self.settings.karaoke = self.settings.karaoke.next();
        self.show_toast(&format!("Karaoke · {}", self.settings.karaoke.name()));
    }

    fn toggle_romanize(&mut self) {
        self.settings.romanize = !self.settings.romanize;
        self.show_toast(if self.settings.romanize { "Pronunciation shown" } else { "Pronunciation hidden" });
    }

    fn font_label(&self, m: FontMood) -> String {
        match m {
            FontMood::Auto => format!("Auto · {}", m.resolve(self.genre.as_deref()).name()),
            m => m.name().to_string(),
        }
    }

    fn mood(&self) -> FontMood {
        self.settings.font.resolve(self.genre.as_deref())
    }

    fn show_toast(&mut self, text: &str) {
        self.toast = Some((text.to_string(), Instant::now()));
    }

    fn position_ms(&self) -> f64 {
        self.clock.now() + self.settings.offset_ms as f64
    }

    fn lava_texture(&mut self, ctx: &egui::Context, size: egui::Vec2) -> Option<TextureHandle> {
        if self.look.lava < 0.01 {
            return None;
        }
        let time = ctx.input(|i| i.time);
        Some(self.lava.render(ctx, size, &self.look, time).clone())
    }

    // ------------------------------------------------------------ shared

    /// Draws lyrics or a status message into `area`. Returns true while animating.
    fn lyrics_area(&mut self, ui: &Ui, area: Rect, style: &LyricsStyle) -> bool {
        let dt = ui.input(|i| i.stable_dt).min(0.1);
        let (big, small): (String, String) = match &self.lyrics {
            LyricsState::NoTrack => (
                "Play something".into(),
                "Spotify, YouTube, Apple Music… any app with media controls".into(),
            ),
            LyricsState::Loading => ("Finding lyrics…".into(), String::new()),
            LyricsState::Failed(e) => ("Couldn't reach the lyrics service".into(), short(e)),
            LyricsState::Ready(Lyrics::NotFound) => ("No lyrics found".into(), "for this track".into()),
            LyricsState::Ready(Lyrics::Instrumental) => ("♪  Instrumental  ♪".into(), String::new()),
            LyricsState::Ready(Lyrics::Synced(lines)) => {
                let mut lines = lines.clone();
                let mut roman = if self.settings.romanize { self.roman.clone() } else { Vec::new() };
                // A countdown line during long intros.
                if lines.first().is_some_and(|l| l.time_ms > 2500) {
                    lines.insert(0, LyricLine { time_ms: 0, text: String::new() });
                    if !roman.is_empty() {
                        roman.insert(0, None);
                    }
                }
                let pos = self.position_ms();
                let view = View { lines: &lines, roman: &roman, pos_ms: pos, plain_progress: None, key: &self.track_key };
                return draw_lyrics(ui, area, &view, style, &self.look, &mut self.scroll, dt);
            }
            LyricsState::Ready(Lyrics::Plain(lines)) => {
                let dur = self.now.as_ref().map(|n| n.track.duration_ms).unwrap_or(0);
                let progress = if dur > 0 { (self.position_ms() / dur as f64) as f32 } else { 0.0 };
                let lines: Vec<LyricLine> = lines.iter().map(|t| LyricLine { time_ms: 0, text: t.clone() }).collect();
                let roman = if self.settings.romanize { self.roman.clone() } else { Vec::new() };
                let view = View { lines: &lines, roman: &roman, pos_ms: 0.0, plain_progress: Some(progress), key: &self.track_key };
                return draw_lyrics(ui, area, &view, style, &self.look, &mut self.scroll, dt);
            }
        };
        let painter = ui.painter();
        let look = &self.look;
        let pulse = if matches!(self.lyrics, LyricsState::Loading) {
            0.55 + 0.45 * (ui.input(|i| i.time) as f32 * 3.0).sin().abs()
        } else {
            1.0
        };
        let mood = style.mood;
        let g1 = Text::new(style.font_size * 0.85 * mood.scale(), mood.family())
            .wrap(area.width())
            .center()
            .layout(painter, mood.transform(&big));
        let g2 = Text::new((style.font_size * 0.5).max(12.0), draw::semibold()).wrap(area.width()).center().layout(painter, small);
        let total = g1.size().y + if g2.is_empty() { 0.0 } else { g2.size().y + 6.0 };
        let mut y = area.center().y - total / 2.0;
        let x = area.center().x;
        if style.shadow {
            draw::shadow(painter, pos2(x, y), &g1, 1.0, look.shadow_color());
        }
        draw::paint(painter, pos2(x, y), &g1, look.ink(0.92 * pulse));
        y += g1.size().y + 6.0;
        if !g2.is_empty() {
            if style.shadow {
                draw::shadow(painter, pos2(x, y), &g2, 0.8, look.shadow_color());
            }
            draw::paint(painter, pos2(x, y), &g2, look.ink(0.55));
        }
        matches!(self.lyrics, LyricsState::Loading)
    }

    fn draw_toast(&self, ui: &Ui, rect: Rect) {
        let Some((text, at)) = &self.toast else { return };
        let age = at.elapsed().as_secs_f32();
        if age > 1.6 {
            return;
        }
        let a = if age > 1.2 { 1.0 - (age - 1.2) / 0.4 } else { (age / 0.15).min(1.0) };
        let painter = ui.painter();
        let g = Text::new(13.0, draw::semibold()).layout(painter, text.clone());
        let size = g.size() + vec2(24.0, 12.0);
        let r = Rect::from_center_size(pos2(rect.center().x, rect.bottom() - size.y / 2.0 - 12.0), size);
        painter.rect_filled(r, size.y / 2.0, draw::black(0.8 * a));
        painter.rect_stroke(r, size.y / 2.0, Stroke::new(1.0, draw::white(0.12 * a)), StrokeKind::Inside);
        draw::paint(painter, r.min + vec2(12.0, 6.0), &g, draw::white(a));
    }

    // ------------------------------------------------------------ player

    fn ui_player(&mut self, ui: &mut Ui, rect: Rect) -> bool {
        let ctx = ui.ctx().clone();
        let painter = ui.painter().clone();
        let lava = self.lava_texture(&ctx, rect.size());
        let look = self.look;
        let ink = look.fg;
        theme::paint_background(&painter, rect, 22.0, &look, lava.as_ref(), 0.97);
        painter.rect_stroke(rect.shrink(0.5), 22.0, Stroke::new(1.0, look.ink(0.1)), StrokeKind::Inside);

        let bg = ui.interact(rect, Id::unique("drag-bg"), Sense::click_and_drag());
        if bg.drag_started() {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }
        if bg.double_clicked() {
            self.set_mode(&ctx, Mode::Widget);
        }

        let inner = rect.shrink2(vec2(24.0, 20.0));

        // Header: caption + window buttons
        let bs = 28.0;
        let mut bx = inner.right() - bs + 6.0;
        let by = inner.top() - 4.0;
        let header_btn = |ui: &mut Ui, x: f32, id: &str, tip: &str, icon: Icon| {
            icon_button(ui, Rect::from_min_size(pos2(x, by), vec2(bs, bs)), id, tip, icon, ink, 1.0).clicked()
        };
        if header_btn(ui, bx, "close", "Close", Icon::Close) {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        bx -= bs + 2.0;
        if header_btn(ui, bx, "pin", "Always on top (P)", Icon::Pin(self.settings.always_on_top)) {
            self.toggle_pin(&ctx);
        }
        bx -= bs + 2.0;
        if header_btn(ui, bx, "mode", "Floating lyrics widget (W)", Icon::ToWidget) {
            self.set_mode(&ctx, Mode::Widget);
        }
        bx -= bs + 2.0;
        if header_btn(ui, bx, "panel", "Themes, fonts & karaoke", Icon::Palette) {
            self.show_panel = !self.show_panel;
        }
        bx -= bs + 2.0;
        if text_button(ui, Rect::from_min_size(pos2(bx + 3.0, by + 3.0), vec2(bs - 6.0, bs - 6.0)), "guide", "?", "Quick guide (F1)", ink, 1.0).clicked() {
            self.open_guide(&ctx);
        }

        let source = self.now.as_ref().map(|n| n.track.source.to_uppercase()).unwrap_or_default();
        let mut caption = if source.is_empty() { "KARALUME".to_string() } else { format!("NOW PLAYING  ·  {source}") };
        if let Some(g) = &self.genre {
            caption.push_str(&format!("  ·  {}", g.to_uppercase()));
        }
        let cap = Text::new(10.5, draw::semibold()).spacing(1.4).truncate(bx - inner.left() - 30.0).layout(&painter, caption);
        draw::logo_mark(&painter, Rect::from_center_size(pos2(inner.left() + 8.0, inner.top() + 10.0), vec2(20.0, 20.0)), &look);
        draw::paint(&painter, pos2(inner.left() + 22.0, inner.top() + 10.0 - cap.size().y / 2.0), &cap, look.ink(0.6));

        // Cover + title / artist
        let mood = self.mood();
        let top = inner.top() + 32.0;
        let cover_size = 60.0;
        let mut text_left = inner.left();
        if let Some(cover) = &self.cover {
            let r = Rect::from_min_size(pos2(inner.left(), top), vec2(cover_size, cover_size));
            painter.rect_filled(r.translate(vec2(0.0, 3.0)).expand(1.0), 10.0, draw::black(0.25));
            theme::textured_rounded(&painter, r, 10.0, cover.tex.id(), Color32::WHITE);
            text_left = r.right() + 14.0;
        }
        let (title, artist) = match &self.now {
            Some(n) => (n.track.title.clone(), n.track.artist.clone()),
            None => ("Nothing playing".to_string(), "Waiting for music…".to_string()),
        };
        let tw = inner.right() - text_left;
        let tg = Text::new(23.0 * mood.scale(), mood.family())
            .spacing(mood.spacing() * 0.5)
            .truncate(tw)
            .layout(&painter, mood.transform(&title));
        let ag = Text::new(14.5, draw::semibold()).truncate(tw).layout(&painter, artist);
        let block = tg.size().y + 2.0 + ag.size().y;
        let mut y = if self.cover.is_some() { top + (cover_size - block) / 2.0 } else { top };
        draw::paint(&painter, pos2(text_left, y), &tg, look.ink(0.97));
        y += tg.size().y + 2.0;
        draw::paint(&painter, pos2(text_left, y), &ag, look.ink(0.6));
        let header_bottom = if self.cover.is_some() { top + cover_size } else { y + ag.size().y };

        // Lyrics (or the settings panel)
        let area = Rect::from_min_max(pos2(inner.left(), header_bottom + 16.0), pos2(inner.right(), inner.bottom() - 96.0));
        let mut animating = if self.show_panel {
            self.settings_panel(ui, area);
            false
        } else {
            let style = LyricsStyle {
                font_size: 25.0 * self.settings.font_scale,
                gap: 14.0,
                center: false,
                anchor: 0.32,
                shadow: false,
                halo: true,
                karaoke: self.settings.karaoke,
                mood,
            };
            self.lyrics_area(ui, area, &style)
        };

        // Progress bar
        let bar_y = inner.bottom() - 74.0;
        let (pos, dur, playing) = match &self.now {
            Some(n) => (self.clock.now(), n.track.duration_ms as f64, n.playing),
            None => (0.0, 0.0, false),
        };
        let frac = if dur > 0.0 { (pos / dur).clamp(0.0, 1.0) as f32 } else { 0.0 };
        let bar = Rect::from_min_max(pos2(inner.left(), bar_y), pos2(inner.right(), bar_y + 4.0));
        painter.rect_filled(bar, 2.0, look.ink(0.14));
        let filled = Rect::from_min_max(bar.min, pos2(bar.left() + bar.width() * frac, bar.bottom()));
        painter.rect_filled(filled, 2.0, draw::rgb(draw::mix(look.fg, look.accent, 0.45), 0.95));
        painter.circle_filled(pos2(filled.right(), bar.center().y), 5.0, look.ink(1.0));
        let tl = Text::new(11.5, draw::semibold()).layout(&painter, fmt_time(pos));
        let tr = Text::new(11.5, draw::semibold()).layout(&painter, fmt_time(dur));
        draw::paint(&painter, pos2(inner.left(), bar_y + 10.0), &tl, look.ink(0.5));
        draw::paint(&painter, pos2(inner.right() - tr.size().x, bar_y + 10.0), &tr, look.ink(0.5));

        // Transport controls
        let cy = inner.bottom() - 18.0;
        let cx = inner.center().x;
        if icon_button(ui, Rect::from_center_size(pos2(cx - 56.0, cy), vec2(34.0, 34.0)), "prev", "Previous", Icon::Prev, ink, 1.0).clicked() {
            self.media.send(Command::Previous);
        }
        let play_rect = Rect::from_center_size(pos2(cx, cy), vec2(46.0, 46.0));
        let pr = ui.interact(play_rect, Id::unique("play"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        let hv = ctx.animate_bool(pr.id, pr.hovered());
        painter.circle_filled(play_rect.center(), 23.0 + hv * 1.5, look.ink(1.0));
        let icon_r = Rect::from_center_size(play_rect.center() + vec2(if playing { 0.0 } else { 1.5 }, 0.0), vec2(15.0, 16.0));
        draw::icon(&painter, icon_r, if playing { Icon::Pause } else { Icon::Play }, draw::rgb(look.bg_bottom, 1.0));
        if pr.clicked() {
            self.media.send(Command::TogglePlay);
        }
        if icon_button(ui, Rect::from_center_size(pos2(cx + 56.0, cy), vec2(34.0, 34.0)), "next", "Next", Icon::Next, ink, 1.0).clicked() {
            self.media.send(Command::Next);
        }

        // Offset control (left)
        let ox = inner.left();
        if text_button(ui, Rect::from_min_size(pos2(ox, cy - 12.0), vec2(24.0, 24.0)), "off-", "−", "Lyrics earlier ( [ )", ink, 1.0).clicked() {
            self.nudge_offset(-250);
        }
        let og = Text::new(11.5, draw::semibold()).layout(&painter, format!("{:+.2}s", self.settings.offset_ms as f64 / 1000.0));
        draw::paint(&painter, pos2(ox + 28.0, cy - og.size().y / 2.0), &og, look.ink(0.5));
        if text_button(ui, Rect::from_min_size(pos2(ox + 32.0 + og.size().x, cy - 12.0), vec2(24.0, 24.0)), "off+", "+", "Lyrics later ( ] )", ink, 1.0).clicked() {
            self.nudge_offset(250);
        }

        // Text size (right)
        let rx = inner.right();
        if text_button(ui, Rect::from_min_size(pos2(rx - 24.0, cy - 12.0), vec2(24.0, 24.0)), "font+", "A+", "Bigger text", ink, 1.0).clicked() {
            self.nudge_font(0.1);
        }
        if text_button(ui, Rect::from_min_size(pos2(rx - 52.0, cy - 12.0), vec2(24.0, 24.0)), "font-", "A−", "Smaller text", ink, 1.0).clicked() {
            self.nudge_font(-0.1);
        }

        resize_grip(ui, rect, ink, 1.0);
        animating |= self.toast.is_some();
        self.draw_toast(ui, rect);
        animating
    }

    /// Theme swatches, font moods and karaoke styles, drawn over the lyrics.
    fn settings_panel(&mut self, ui: &mut Ui, area: Rect) {
        let painter = ui.painter().clone();
        let look = self.look;
        let ink = look.fg;
        let mut y = area.top();
        let label = |y: f32, text: &str| {
            let g = Text::new(10.5, draw::semibold()).spacing(1.4).layout(&painter, text.to_string());
            draw::paint(&painter, pos2(area.left(), y), &g, look.ink(0.55));
            g.size().y + 8.0
        };

        // Themes
        y += label(y, "THEME");
        let cols = 5;
        let gap = 8.0;
        let sw = (area.width() - gap * (cols as f32 - 1.0)) / cols as f32;
        let sh = 42.0;
        let album_colors = self.cover.as_ref().map(|c| &c.colors);
        let mut picked_theme = None;
        for (i, id) in ThemeId::ALL.iter().enumerate() {
            let (c, r) = (i % cols, i / cols);
            let x = area.left() + c as f32 * (sw + gap);
            let yy = y + r as f32 * (sh + 22.0);
            let rect = Rect::from_min_size(pos2(x, yy), vec2(sw, sh));
            let resp = ui
                .interact(rect.expand2(vec2(0.0, 18.0)), Id::unique(("theme", i)), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            let tl = theme::target(*id, &self.track_key, album_colors);
            match (id, &self.cover) {
                (ThemeId::Album, Some(cover)) => {
                    theme::textured_rounded(&painter, rect, 9.0, cover.tex.id(), Color32::WHITE);
                }
                _ => {
                    draw::fill_rounded(&painter, rect, 9.0, |p| {
                        let t = ((p.y - rect.top()) / rect.height()).clamp(0.0, 1.0);
                        draw::rgb(draw::mix(tl.bg_top, tl.bg_bottom, t), 1.0)
                    });
                    if *id == ThemeId::Album {
                        for (k, b) in tl.blobs.iter().take(3).enumerate() {
                            let p = rect.center() + vec2((k as f32 - 1.0) * 11.0, ((k as f32) * 2.0).sin() * 5.0);
                            painter.circle_filled(p, 8.0, draw::rgb(*b, 0.95));
                        }
                    } else {
                        painter.circle_filled(rect.center() + vec2(-6.0, 0.0), 6.0, draw::rgb(tl.accent, 1.0));
                        painter.circle_filled(rect.center() + vec2(7.0, 0.0), 6.0, draw::rgb(tl.accent2, 1.0));
                    }
                }
            }
            let selected = self.settings.theme == *id;
            let hv = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.12);
            let stroke = if selected {
                Stroke::new(2.0, draw::rgb(look.accent, 1.0))
            } else {
                Stroke::new(1.0, look.ink(0.12 + 0.25 * hv))
            };
            painter.rect_stroke(rect, 9.0, stroke, StrokeKind::Outside);
            let name = Text::new(11.0, draw::semibold()).layout(&painter, id.name().to_string());
            draw::paint(&painter, pos2(rect.center().x - name.size().x / 2.0, rect.bottom() + 4.0), &name, look.ink(if selected { 0.95 } else { 0.55 }));
            if resp.clicked() {
                picked_theme = Some(*id);
            }
        }
        if let Some(t) = picked_theme {
            self.settings.theme = t;
        }
        let rows = ThemeId::ALL.len().div_ceil(cols);
        y += rows as f32 * (sh + 22.0) + 8.0;

        // Font moods, each chip in its own font
        y += label(y, "LYRICS FONT");
        let fonts: Vec<(String, FontMood)> = FontMood::ALL.iter().map(|m| (self.font_label(*m), *m)).collect();
        let resolved = self.mood();
        let current_font = self.settings.font;
        let mut picked_font = None;
        y = chips(
            ui,
            &painter,
            area,
            y,
            &look,
            fonts.iter().map(|(l, m)| {
                let fam_mood = if *m == FontMood::Auto { resolved } else { *m };
                (l.clone(), fam_mood, current_font == *m)
            }),
            |i| picked_font = Some(fonts[i].1),
            ink,
            "font",
        );
        if let Some(m) = picked_font {
            self.settings.font = m;
        }
        y += 14.0;

        // Karaoke styles
        y += label(y, "KARAOKE STYLE");
        let current_k = self.settings.karaoke;
        let mut picked_k = None;
        y = chips(
            ui,
            &painter,
            area,
            y,
            &look,
            KStyle::ALL.iter().map(|k| (k.name().to_string(), FontMood::Clean, current_k == *k)),
            |i| picked_k = Some(KStyle::ALL[i]),
            ink,
            "kstyle",
        );
        if let Some(k) = picked_k {
            self.settings.karaoke = k;
        }
        y += 14.0;

        // Pronunciation subtitles
        y += label(y, "PRONUNCIATION (JAPANESE, KOREAN, CHINESE…)");
        let on = self.settings.romanize;
        let mut picked_r = None;
        chips(
            ui,
            &painter,
            area,
            y,
            &look,
            [("Show", true), ("Hide", false)].iter().map(|(l, v)| (l.to_string(), FontMood::Clean, on == *v)),
            |i| picked_r = Some(i == 0),
            ink,
            "romanize",
        );
        if let Some(r) = picked_r {
            self.settings.romanize = r;
        }
    }

    // ------------------------------------------------------------ widget

    fn ui_widget(&mut self, ui: &mut Ui, rect: Rect) -> bool {
        let ctx = ui.ctx().clone();
        let painter = ui.painter().clone();
        let hovered = ctx.input(|i| i.pointer.hover_pos()).is_some_and(|p| rect.contains(p));
        let hv = ctx.animate_bool_with_time(Id::unique("widget-hover"), hovered, 0.2);

        let bg = self.settings.widget_opacity.max(0.45 * hv);
        if bg > 0.005 {
            let lava = self.lava_texture(&ctx, rect.size());
            theme::paint_background(&painter, rect, 18.0, &self.look, lava.as_ref(), bg);
        }
        let look = self.look;
        let ink = look.fg;
        if hv > 0.01 {
            painter.rect_stroke(rect.shrink(0.5), 18.0, Stroke::new(1.0, look.ink(0.16 * hv)), StrokeKind::Inside);
        }

        let drag = ui.interact(rect, Id::unique("drag-bg"), Sense::click_and_drag());
        if drag.drag_started() {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }
        if drag.double_clicked() {
            self.set_mode(&ctx, Mode::Player);
        }

        let area = rect.shrink2(vec2(20.0, 14.0));
        let style = LyricsStyle {
            font_size: 28.0 * self.settings.font_scale,
            gap: 8.0,
            center: true,
            anchor: 0.5,
            shadow: true,
            halo: false,
            karaoke: self.settings.karaoke,
            mood: self.mood(),
        };
        let mut animating = self.lyrics_area(ui, area, &style);

        // Hover controls
        if hv > 0.01 {
            let a = hv;
            let bs = 24.0;
            let top = rect.top() + 8.0;
            let mut x = rect.right() - 10.0 - bs;
            let active = hv > 0.6;
            let b = |ui: &mut Ui, x: f32, id: &str, tip: &str, icon: Icon| {
                active && icon_button(ui, Rect::from_min_size(pos2(x, top), vec2(bs, bs)), id, tip, icon, ink, a).clicked()
            };
            let t = |ui: &mut Ui, x: f32, id: &str, label: &str, tip: &str| {
                active && text_button(ui, Rect::from_min_size(pos2(x, top), vec2(bs, bs)), id, label, tip, ink, a).clicked()
            };
            if b(ui, x, "w-close", "Close", Icon::Close) {
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            x -= bs + 2.0;
            if b(ui, x, "w-mode", "Full player (W)", Icon::ToPlayer) {
                self.set_mode(&ctx, Mode::Player);
            }
            x -= bs + 2.0;
            if b(ui, x, "w-pin", "Always on top (P)", Icon::Pin(self.settings.always_on_top)) {
                self.toggle_pin(&ctx);
            }
            x -= bs + 2.0;
            if b(ui, x, "w-opacity", "Background opacity (O)", Icon::Opacity) {
                self.cycle_opacity();
            }
            x -= bs + 6.0;
            if b(ui, x, "w-theme", "Next theme (T)", Icon::Palette) {
                self.cycle_theme();
            }
            x -= bs + 2.0;
            if t(ui, x, "w-font", "Aa", "Next lyrics font (F)") {
                self.cycle_font();
            }
            x -= bs + 2.0;
            if b(ui, x, "w-karaoke", "Next karaoke style (K)", Icon::Sparkle) {
                self.cycle_karaoke();
            }
            x -= bs + 2.0;
            if t(ui, x, "w-romanize", "あ", "Pronunciation subtitles (L)") {
                self.toggle_romanize();
            }
            x -= bs + 6.0;
            if t(ui, x, "w-font+", "A+", "Bigger text") {
                self.nudge_font(0.1);
            }
            x -= bs + 2.0;
            if t(ui, x, "w-font-", "A−", "Smaller text") {
                self.nudge_font(-0.1);
            }
            x -= bs + 2.0;
            if t(ui, x, "w-off+", "+", "Lyrics later ( ] )") {
                self.nudge_offset(250);
            }
            x -= bs + 2.0;
            if t(ui, x, "w-off-", "−", "Lyrics earlier ( [ )") {
                self.nudge_offset(-250);
            }
            x -= 8.0;

            let mut left = rect.left() + 14.0;
            if let Some(cover) = &self.cover {
                let r = Rect::from_min_size(pos2(left, top), vec2(bs, bs));
                theme::textured_rounded(&painter, r, 5.0, cover.tex.id(), Color32::from_white_alpha((a * 255.0) as u8));
                left += bs + 8.0;
            }
            if let Some(n) = &self.now {
                let label = format!("{}  —  {}", n.track.title, n.track.artist);
                let g = Text::new(12.0, draw::semibold()).truncate((x - left).max(10.0)).layout(&painter, label);
                draw::paint(&painter, pos2(left, top + bs / 2.0 - g.size().y / 2.0), &g, look.ink(0.75 * a));
            }
            resize_grip(ui, rect, ink, a);
            animating |= hv < 0.99;
        }
        animating |= self.toast.is_some();
        self.draw_toast(ui, rect);
        animating
    }
}

impl LyricApp {
    /// While a game hides or locks the mouse, let clicks go straight through
    /// the window; it becomes clickable again once the game releases the
    /// mouse (paused, menu open, alt-tab). A short grace period avoids
    /// flickering when a game briefly shows the cursor.
    fn update_passthrough(&mut self, ctx: &egui::Context) {
        if crate::capture::mouse_captured() {
            self.captured_at = Some(Instant::now());
        }
        let want = self.captured_at.is_some_and(|t| t.elapsed() < Duration::from_millis(400));
        if want != self.passthrough {
            self.passthrough = want;
            ctx.send_viewport_cmd(ViewportCommand::MousePassthrough(want));
        }
        if self.passthrough {
            // Keep polling so the window wakes up quickly when the game lets go.
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }
}

impl eframe::App for LyricApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, "settings", &self.settings);
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.update_passthrough(ctx);

        // Players briefly drop their session between tracks; don't flicker.
        let snapshot = self.demo.clone().or_else(|| self.media.snapshot());
        match snapshot {
            Some(np) => {
                self.now = Some(np);
                self.last_seen = Instant::now();
            }
            None if self.last_seen.elapsed() < Duration::from_millis(2500) => {}
            None => self.now = None,
        }
        let key = self.now.as_ref().map(|n| n.track.key()).unwrap_or_default();
        if key != self.track_key {
            self.track_key = key.clone();
            self.scroll = f32::NAN;
            self.genre = None;
            self.roman.clear();
            self.meta_art = None;
            self.cover = None;
            self.art_pending = 0;
            if let Some(n) = self.now.clone() {
                self.request_lyrics(n.track.clone(), ctx);
                self.request_meta(n.track, ctx);
            } else {
                self.lyrics = LyricsState::NoTrack;
            }
        }
        while let Ok((k, res)) = self.lyrics_ch.1.try_recv() {
            if k == self.track_key {
                self.lyrics = match res {
                    Ok((l, roman)) => {
                        self.roman = roman;
                        LyricsState::Ready(l)
                    }
                    Err(e) => LyricsState::Failed(e),
                };
            }
        }
        while let Ok((k, m)) = self.meta_ch.1.try_recv() {
            if k == self.track_key {
                self.genre = m.genre;
                self.meta_art = m.art.map(|b| (hash_bytes(&b), Arc::new(b)));
            }
        }

        // Album art: prefer what the player shares, fall back to iTunes.
        let source = self
            .now
            .as_ref()
            .and_then(|n| n.art.clone().map(|a| (n.art_id, a)))
            .or_else(|| self.meta_art.clone());
        if let Some((id, bytes)) = source {
            let have = self.cover.as_ref().map(|c| c.id);
            if have != Some(id) && self.art_pending != id {
                self.decode_art(id, bytes, ctx);
            }
        }
        while let Ok((id, art)) = self.art_ch.1.try_recv() {
            if id != self.art_pending {
                continue;
            }
            if let Some(art) = art {
                let colors = AlbumColors { palette: art.palette, accent: art.accent, accent2: art.accent2 };
                let tex = match self.cover.take() {
                    Some(mut c) => {
                        c.tex.set(art.image, TextureOptions::LINEAR);
                        c.tex
                    }
                    None => ctx.load_texture("cover", art.image, TextureOptions::LINEAR),
                };
                self.cover = Some(Cover { id, tex, colors });
            }
        }

        if let Some(np) = self.now.clone() {
            self.clock.sync(&key, &np);
        } else {
            self.clock.playing = false;
        }

        // Ease colors toward the current theme/track.
        let dt = ctx.input(|i| i.stable_dt).min(0.1);
        let target = theme::target(self.settings.theme, &self.track_key, self.cover.as_ref().map(|c| &c.colors));
        self.look.approach(&target, 1.0 - (-dt * 2.5).exp());

        if self.toast.as_ref().is_some_and(|(_, at)| at.elapsed() > Duration::from_millis(1700)) {
            self.toast = None;
        }

        if ctx.input(|i| i.key_pressed(Key::F1)) && self.guide.is_none() {
            self.open_guide(ctx);
        }
        if self.guide.is_some() {
            return;
        }
        let keys = ctx.input(|i| {
            [Key::W, Key::P, Key::O, Key::OpenBracket, Key::CloseBracket, Key::Equals, Key::Minus, Key::K, Key::R, Key::T, Key::F, Key::Escape, Key::L]
                .map(|k| i.key_pressed(k))
        });
        let [w, p, o, l, r, plus, minus, k, retry, t, f, esc, roman] = keys;
        if roman {
            self.toggle_romanize();
        }
        if w {
            let next = if self.settings.mode == Mode::Player { Mode::Widget } else { Mode::Player };
            self.set_mode(ctx, next);
        }
        if p {
            self.toggle_pin(ctx);
        }
        if o {
            self.cycle_opacity();
        }
        if l {
            self.nudge_offset(-250);
        }
        if r {
            self.nudge_offset(250);
        }
        if plus {
            self.nudge_font(0.1);
        }
        if minus {
            self.nudge_font(-0.1);
        }
        if k {
            self.cycle_karaoke();
        }
        if t {
            self.cycle_theme();
        }
        if f {
            self.cycle_font();
        }
        if esc {
            self.show_panel = false;
        }
        if retry
            && let Some(n) = self.now.clone() {
                self.request_lyrics(n.track, ctx);
            }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let rect = ui.max_rect();
        if self.guide.is_some() {
            let lava = self.lava_texture(ui.ctx(), rect.size());
            let look = self.look;
            if self.guide.as_mut().is_some_and(|g| g.ui(ui, rect, &look, lava.as_ref())) {
                self.guide = None;
                self.settings.guide_done = true;
            }
            ui.ctx().request_repaint_after(Duration::from_millis(33));
            return;
        }
        let animating = match self.settings.mode {
            Mode::Player => self.ui_player(ui, rect),
            Mode::Widget => self.ui_widget(ui, rect),
        };
        let lava_visible = self.look.lava > 0.01
            && (self.settings.mode == Mode::Player || self.settings.widget_opacity > 0.0);
        let ctx = ui.ctx();
        if animating || self.clock.playing || lava_visible {
            ctx.request_repaint_after(Duration::from_millis(16));
        } else {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }
}

// ---------------------------------------------------------------- lyrics view

struct LyricsStyle {
    font_size: f32,
    gap: f32,
    center: bool,
    /// Where the active line sits, as a fraction of the area height.
    anchor: f32,
    shadow: bool,
    halo: bool,
    karaoke: KStyle,
    mood: FontMood,
}

struct View<'a> {
    lines: &'a [LyricLine],
    /// Pronunciation subtitles, parallel to `lines` (may be empty).
    roman: &'a [Option<String>],
    pos_ms: f64,
    /// Set for unsynced lyrics: scroll proportionally, no highlight.
    plain_progress: Option<f32>,
    key: &'a str,
}

fn draw_lyrics(ui: &Ui, area: Rect, v: &View, style: &LyricsStyle, look: &Look, scroll: &mut f32, dt: f32) -> bool {
    let lines = v.lines;
    if lines.is_empty() {
        return false;
    }
    let clip = Rect::from_x_y_ranges(area.left() - 30.0..=area.right() + 30.0, area.top()..=area.bottom());
    let painter = ui.painter().with_clip_rect(clip);
    let synced = v.plain_progress.is_none();
    let time = ui.input(|i| i.time) as f32;

    let mood = style.mood;
    let size = style.font_size * mood.scale();
    let family = mood.family();
    let texts: Vec<String> = lines
        .iter()
        .map(|l| if l.text.is_empty() { "●  ●  ●".to_string() } else { mood.transform(&l.text) })
        .collect();
    let galleys: Vec<_> = texts
        .iter()
        .map(|text| {
            let mut t = Text::new(size, family.clone()).wrap(area.width()).spacing(mood.spacing());
            if style.center {
                t = t.center();
            }
            t.layout(&painter, text.clone())
        })
        .collect();
    // Pronunciation subtitles sit under their line in a small, plain font.
    let sub_size = (size * 0.5).max(11.0);
    let subs: Vec<Option<Arc<egui::Galley>>> = (0..lines.len())
        .map(|i| {
            let text = v.roman.get(i)?.as_ref()?;
            let mut t = Text::new(sub_size, draw::semibold()).wrap(area.width());
            if style.center {
                t = t.center();
            }
            Some(t.layout(&painter, text.clone()))
        })
        .collect();
    const SUB_GAP: f32 = 2.0;
    let block_h = |i: usize| galleys[i].size().y + subs[i].as_ref().map_or(0.0, |s| SUB_GAP + s.size().y);
    let mut tops = Vec::with_capacity(galleys.len());
    let mut y = 0.0;
    for i in 0..galleys.len() {
        tops.push(y);
        y += block_h(i) + style.gap;
    }
    let total = y;

    let active = if synced { lines.iter().rposition(|l| l.time_ms as f64 <= v.pos_ms) } else { None };
    let focus = match (active, v.plain_progress) {
        (Some(i), _) => tops[i] + block_h(i) / 2.0,
        (None, Some(p)) => p.clamp(0.0, 1.0) * total,
        (None, None) => galleys[0].size().y / 2.0,
    };
    let target = focus - area.height() * style.anchor;
    let diff = target - *scroll;
    if scroll.is_nan() || diff.abs() > area.height() * 2.5 {
        *scroll = target;
    } else {
        *scroll += diff * (1.0 - (-dt * 9.0).exp());
    }
    let animating = (target - *scroll).abs() > 0.3;

    let fade = (area.height() * 0.22).clamp(14.0, 70.0);
    let x = if style.center { area.center().x } else { area.left() };
    for (i, g) in galleys.iter().enumerate() {
        let top = area.top() + tops[i] - *scroll;
        let h = block_h(i);
        if top + h < area.top() - 2.0 || top > area.bottom() + 2.0 {
            continue;
        }
        let pos = pos2(x, top);
        let is_active = active == Some(i);
        let t = ui.ctx().animate_value_with_time(Id::unique((v.key, i, "act")), if is_active { 1.0 } else { 0.0 }, 0.3);

        let base = if synced {
            let dist = active.map_or(1.0, |a| (i as f32 - a as f32).abs());
            (0.46 - 0.08 * (dist - 1.0).max(0.0)).max(0.16)
        } else {
            0.8
        };
        let mut alpha = base + (1.0 - base) * t;
        if lines[i].text.is_empty() && is_active {
            alpha *= 0.8 + 0.2 * (time * 2.5).sin().abs();
        }
        // Soft fade at the top/bottom edges instead of a hard cut.
        let cy = top + h / 2.0;
        let edge = ((cy - area.top()) / fade).min((area.bottom() - cy) / fade).clamp(0.0, 1.0);
        alpha *= edge * edge * (3.0 - 2.0 * edge);
        if alpha < 0.01 {
            continue;
        }

        let start = lines[i].time_ms as f64;
        let progress = match lines.get(i + 1).map(|l| l.time_ms as f64) {
            Some(end) if end > start => {
                // Fill over the line's duration, capped so long held notes don't crawl.
                let cap = if lines[i].text.is_empty() { f64::MAX } else { 6000.0 };
                ((v.pos_ms - start) / (end - start).min(cap).max(1.0)) as f32
            }
            _ => 1.0,
        };
        if is_active {
            // Intro/break dots always count down, even with karaoke off.
            let kstyle = if lines[i].text.is_empty() && style.karaoke == KStyle::Off { KStyle::Sweep } else { style.karaoke };
            karaoke::draw(
                kstyle,
                &karaoke::Line {
                    painter: &painter,
                    pos,
                    galley: g,
                    text: &texts[i],
                    font: egui::FontId::new(size, family.clone()),
                    spacing: mood.spacing(),
                    wrap: area.width(),
                    center: style.center,
                    progress,
                    alpha,
                    look,
                    time,
                    shadow: style.shadow,
                    halo: style.halo,
                },
            );
        } else {
            if style.shadow {
                draw::shadow(&painter, pos, g, alpha, look.shadow_color());
            }
            draw::paint(&painter, pos, g, look.ink(alpha));
        }

        if let Some(sub) = &subs[i] {
            let sub_pos = pos + vec2(0.0, g.size().y + SUB_GAP);
            let sub_alpha = alpha * 0.8;
            if is_active && style.karaoke != KStyle::Off {
                // The subtitle fills along with the line so it's easy to sing along.
                karaoke::draw(
                    KStyle::Sweep,
                    &karaoke::Line {
                        painter: &painter,
                        pos: sub_pos,
                        galley: sub,
                        text: "",
                        font: egui::FontId::new(sub_size, draw::semibold()),
                        spacing: 0.0,
                        wrap: area.width(),
                        center: style.center,
                        progress,
                        alpha: sub_alpha,
                        look,
                        time,
                        shadow: style.shadow,
                        halo: false,
                    },
                );
            } else {
                if style.shadow {
                    draw::shadow(&painter, sub_pos, sub, sub_alpha, look.shadow_color());
                }
                draw::paint(&painter, sub_pos, sub, look.ink(sub_alpha));
            }
        }
    }
    animating
}

// ---------------------------------------------------------------- widgets

/// A wrapping row of pill buttons. Returns the y below the last row.
#[allow(clippy::too_many_arguments)]
fn chips(
    ui: &mut Ui,
    painter: &Painter,
    area: Rect,
    y: f32,
    look: &Look,
    items: impl Iterator<Item = (String, FontMood, bool)>,
    mut on_click: impl FnMut(usize),
    ink: [f32; 3],
    id: &str,
) -> f32 {
    let (h, gap) = (32.0, 8.0);
    let mut x = area.left();
    let mut y = y;
    for (i, (label, mood, selected)) in items.enumerate() {
        let g = Text::new(15.0 * mood.scale(), mood.family())
            .spacing(mood.spacing() * 0.5)
            .layout(painter, mood.transform(&label));
        let w = g.size().x + 26.0;
        if x + w > area.right() && x > area.left() {
            x = area.left();
            y += h + gap;
        }
        let r = Rect::from_min_size(pos2(x, y), vec2(w, h));
        let resp = ui.interact(r, Id::unique((id, i)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        let hv = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.12);
        let (fill, text) = if selected {
            (draw::rgb(look.accent, 0.95), draw::rgb(if look.is_light() { [1.0; 3] } else { look.bg_bottom }, 1.0))
        } else {
            (draw::rgb(ink, 0.07 + 0.08 * hv), draw::rgb(ink, 0.8))
        };
        painter.rect_filled(r, h / 2.0, fill);
        draw::paint(painter, r.center() - g.size() / 2.0, &g, text);
        if resp.clicked() {
            on_click(i);
        }
        x += w + gap;
    }
    y + h
}

fn icon_button(ui: &mut Ui, rect: Rect, id: &str, tip: &str, icon: Icon, ink: [f32; 3], alpha: f32) -> egui::Response {
    let resp = ui
        .interact(rect, Id::unique(id), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(tip);
    let hv = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.12);
    let painter = ui.painter();
    if hv > 0.0 {
        painter.circle_filled(rect.center(), rect.width() / 2.0, draw::rgb(ink, 0.14 * hv * alpha));
    }
    let inner = Rect::from_center_size(rect.center(), rect.size() * 0.42);
    draw::icon(painter, inner, icon, draw::rgb(ink, (0.62 + 0.38 * hv) * alpha));
    resp
}

fn text_button(ui: &mut Ui, rect: Rect, id: &str, label: &str, tip: &str, ink: [f32; 3], alpha: f32) -> egui::Response {
    let resp = ui
        .interact(rect, Id::unique(id), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(tip);
    let hv = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.12);
    let painter = ui.painter();
    painter.rect_filled(rect, 7.0, draw::rgb(ink, (0.06 + 0.12 * hv) * alpha));
    let g = Text::new(12.5, draw::bold()).layout(painter, label.to_string());
    draw::paint(painter, rect.center() - g.size() / 2.0, &g, draw::rgb(ink, (0.7 + 0.3 * hv) * alpha));
    resp
}

fn resize_grip(ui: &mut Ui, rect: Rect, ink: [f32; 3], alpha: f32) {
    let grip = Rect::from_min_max(rect.right_bottom() - vec2(20.0, 20.0), rect.right_bottom());
    let resp = ui
        .interact(grip, Id::unique("resize-grip"), Sense::drag())
        .on_hover_cursor(CursorIcon::ResizeNwSe);
    if resp.drag_started() {
        ui.ctx().send_viewport_cmd(ViewportCommand::BeginResize(ResizeDirection::SouthEast));
    }
    let p: &Painter = ui.painter();
    let c = draw::rgb(ink, 0.3 * alpha);
    let corner: Pos2 = rect.right_bottom() - vec2(7.0, 7.0);
    for d in [5.0, 9.0] {
        p.line_segment([corner - vec2(d, 0.0), corner - vec2(0.0, d)], Stroke::new(1.3, c));
    }
}

// ---------------------------------------------------------------- utils

/// At least big enough for the guide's cards.
fn guide_size(s: [f32; 2]) -> [f32; 2] {
    [s[0].max(380.0), s[1].max(600.0)]
}

fn hash_bytes(b: &[u8]) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    b.hash(&mut h);
    h.finish().max(1)
}

fn fmt_time(ms: f64) -> String {
    let s = (ms / 1000.0).max(0.0) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

fn short(e: &str) -> String {
    let mut s: String = e.chars().take(80).collect();
    if e.chars().count() > 80 {
        s.push('…');
    }
    s + "  ·  press R to retry"
}
