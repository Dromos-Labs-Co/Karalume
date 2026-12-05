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
use crate::stage::{self, Scene};
use crate::theme::{self, AlbumColors, FontMood, KStyle, Lava, Look, ThemeId};

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
enum Mode {
    Player,
    Widget,
}

impl Mode {
    fn window_bounds(self) -> (egui::Vec2, egui::Vec2) {
        match self {
            Self::Player => (vec2(260.0, 340.0), egui::Vec2::INFINITY),
            Self::Widget => (vec2(360.0, 118.0), vec2(16384.0, 210.0)),
        }
    }

    fn apply_window_bounds(self, ctx: &egui::Context) {
        let (min, max) = self.window_bounds();
        ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(min));
        ctx.send_viewport_cmd(ViewportCommand::MaxInnerSize(max));
    }

    fn fit_size(self, size: [f32; 2]) -> egui::Vec2 {
        let (min, max) = self.window_bounds();
        egui::Vec2::from(size).clamp(min, max)
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    mode: Mode,
    /// Added to the playback position, for lyrics that are early/late.
    offset_ms: i64,
    /// Background opacity of the translucent widget.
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
    /// Scene of the fullscreen turntable.
    scene: Scene,
    /// Dark drafting paper for the Minimalist scene.
    minimalist_dark: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            mode: Mode::Player,
            offset_ms: 0,
            widget_opacity: 0.84,
            font_scale: 1.0,
            always_on_top: true,
            theme: ThemeId::Karalume,
            font: FontMood::Auto,
            karaoke: KStyle::Sweep,
            romanize: true,
            player_size: [400.0, 640.0],
            widget_size: [680.0, 142.0],
            guide_done: false,
            scene: Scene::Cafe,
            minimalist_dark: false,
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
    /// A 12×12 copy for the pixel-art record label.
    mini: Arc<stage::Mini>,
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
    /// When the demo track reached its end (the demo then plays a "next" track).
    demo_ended: Option<Instant>,
    toast: Option<(String, Instant)>,
    /// Clicks pass through the window while a game has the mouse.
    passthrough: bool,
    /// Last time another app had the mouse captured.
    captured_at: Option<Instant>,
    guide: Option<crate::guide::Guide>,
    /// Fullscreen turntable stage.
    stage: bool,
    deck: stage::Deck,
    stage_moved: Instant,
    /// Smoothed index of the current line in the guided karaoke view.
    kara_pos: f32,
    /// The karaoke waveform: (song key, bars, levels).
    wave: Option<(u64, usize, Vec<f32>)>,
    scene_art: stage::SceneArt,
    updater: crate::update::Updater,
    /// A new version was found and the user hasn't answered yet.
    asking_update: bool,
    /// When the last frame was scheduled (for the frame-rate ceiling).
    frame_at: Instant,
    show_fps: bool,
    fps_frames: std::collections::VecDeque<Instant>,
}

const OPACITY_STEPS: [f32; 4] = [0.68, 0.76, 0.84, 0.92];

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
        let mut open_stage = false;
        let mut windowed: Option<egui::Vec2> = None;
        let mut open_guide = !settings.guide_done;
        let mut guide_step = 0;
        let mut demo = None;
        for (i, arg) in args.iter().enumerate() {
            let value = args.get(i + 1).map(|v| v.to_lowercase()).unwrap_or_default();
            match arg.as_str() {
                "--widget" => settings.mode = Mode::Widget,
                "--player" => settings.mode = Mode::Player,
                "--panel" => open_panel = true,
                // --windowed [WxH]: the stage in a window (1280x720 unless given).
                "--windowed" => {
                    let (w, h) = value.split_once('x').unwrap_or(("1280", "720"));
                    windowed = Some(vec2(w.parse().unwrap_or(1280.0), h.parse().unwrap_or(720.0)));
                }
                "--stage" => {
                    open_stage = true;
                    if let Some(sc) = Scene::ALL.iter().find(|s| [s.name(false), s.name(true)].iter().any(|name| name.to_lowercase() == value)) {
                        settings.scene = *sc;
                    }
                }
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
                    if let Ok(v) = value.parse::<f32>()
                        && v.is_finite()
                    {
                        settings.widget_opacity = v;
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
        settings.widget_opacity = if settings.widget_opacity.is_finite() {
            settings.widget_opacity.clamp(OPACITY_STEPS[0], OPACITY_STEPS[3])
        } else {
            Settings::default().widget_opacity
        };
        let size = match settings.mode {
            Mode::Player => settings.player_size,
            Mode::Widget => settings.widget_size,
        };
        let open_stage = open_stage && !open_guide;
        if !open_stage {
            settings.mode.apply_window_bounds(&cc.egui_ctx);
        }
        cc.egui_ctx.send_viewport_cmd(ViewportCommand::InnerSize(settings.mode.fit_size(size)));
        if open_stage {
            if let Some(size) = windowed {
                cc.egui_ctx.send_viewport_cmd(ViewportCommand::InnerSize(size));
            } else {
                cc.egui_ctx.send_viewport_cmd(ViewportCommand::Fullscreen(true));
            }
        }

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
            demo_ended: None,
            toast: None,
            passthrough: false,
            captured_at: None,
            guide: open_guide.then(|| crate::guide::Guide::at(guide_step)),
            stage: open_stage,
            deck: stage::Deck::default(),
            stage_moved: Instant::now(),
            kara_pos: f32::NAN,
            wave: None,
            scene_art: stage::SceneArt::default(),
            updater: crate::update::Updater::start(cc.egui_ctx.clone()),
            asking_update: false,
            frame_at: Instant::now(),
            show_fps: std::env::var_os("KARALUME_FPS").is_some(),
            fps_frames: std::collections::VecDeque::new(),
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
        mode.apply_window_bounds(ctx);
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(mode.fit_size(size)));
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
        self.settings.widget_opacity = OPACITY_STEPS.into_iter()
            .find(|v| *v > self.settings.widget_opacity + 0.005)
            .unwrap_or(OPACITY_STEPS[0]);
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
        let look = self.look;
        self.lyrics_area_in(ui, area, style, &look)
    }

    /// Lyrics in `area`, colored with `look` (the stage scenes have their own).
    fn lyrics_area_in(&mut self, ui: &Ui, area: Rect, style: &LyricsStyle, look: &Look) -> bool {
        let dt = ui.input(|i| i.stable_dt).min(0.1);
        let supporting_font = if self.stage && self.settings.scene == Scene::Night {
            style.mood.family()
        } else {
            draw::semibold()
        };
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
                return draw_lyrics(ui, area, &view, style, look, &mut self.scroll, dt, &supporting_font);
            }
            LyricsState::Ready(Lyrics::Plain(lines)) => {
                let dur = self.now.as_ref().map(|n| n.track.duration_ms).unwrap_or(0);
                let progress = if dur > 0 { (self.position_ms() / dur as f64) as f32 } else { 0.0 };
                let lines: Vec<LyricLine> = lines.iter().map(|t| LyricLine { time_ms: 0, text: t.clone() }).collect();
                let roman = if self.settings.romanize { self.roman.clone() } else { Vec::new() };
                let view = View { lines: &lines, roman: &roman, pos_ms: 0.0, plain_progress: Some(progress), key: &self.track_key };
                return draw_lyrics(ui, area, &view, style, look, &mut self.scroll, dt, &supporting_font);
            }
        };
        let painter = ui.painter();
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
        let g2 = Text::new((style.font_size * 0.5).max(12.0), supporting_font).wrap(area.width()).center().layout(painter, small);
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

        let narrow = rect.width() < 340.0;
        let inner = rect.shrink2(vec2(if narrow { 16.0 } else { 24.0 }, 20.0));

        // Header: local time, optional caption and window buttons.
        let bs = if narrow { 24.0 } else { 28.0 };
        let mut bx = inner.right() - bs;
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
        bx -= bs + 2.0;
        if header_btn(ui, bx, "stage", "Fullscreen turntable (F11)", Icon::Record) {
            self.set_stage(&ctx, true);
        }

        let time = Text::new(13.0, draw::bold()).layout(&painter, local_clock_text());
        let header_y = by + bs / 2.0;
        draw::paint(&painter, pos2(inner.left(), header_y - time.size().y / 2.0), &time, look.ink(0.9));
        let caption_left = inner.left() + time.size().x + 14.0;
        let caption_width = bx - caption_left - 30.0;
        if caption_width >= 48.0 {
            let source = self.now.as_ref().map(|n| n.track.source.to_uppercase()).unwrap_or_default();
            let mut caption = if source.is_empty() { "KARALUME".to_string() } else { format!("NOW PLAYING  ·  {source}") };
            if let Some(g) = &self.genre {
                caption.push_str(&format!("  ·  {}", g.to_uppercase()));
            }
            let cap = Text::new(10.5, draw::semibold()).spacing(1.4).truncate(caption_width).layout(&painter, caption);
            draw::logo_mark(&painter, Rect::from_center_size(pos2(caption_left + 8.0, header_y), vec2(18.0, 18.0)), &look);
            draw::paint(&painter, pos2(caption_left + 22.0, header_y - cap.size().y / 2.0), &cap, look.ink(0.6));
        }

        // Cover + title / artist
        let mood = self.mood();
        let top = inner.top() + 32.0;
        let cover_size = if narrow { 50.0 } else { 60.0 };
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

        // Give the secondary controls their own row when they cannot fit beside playback.
        let offset = Text::new(11.5, draw::semibold()).truncate((inner.width() - 116.0).max(0.0))
            .layout(&painter, format!("{:+.2}s", self.settings.offset_ms as f64 / 1000.0));
        let cx = inner.center().x;
        let transport_half = 56.0 + 34.0 / 2.0;
        let side_room = inner.width() / 2.0 - transport_half - 8.0;
        let split_controls = side_room < (56.0 + offset.size().x).max(52.0);
        let aux_y = inner.bottom() - 18.0;
        let cy = aux_y - if split_controls { 38.0 } else { 0.0 };
        let bar_y = cy - 56.0;
        let area = Rect::from_min_max(pos2(inner.left(), header_bottom + 16.0), pos2(inner.right(), bar_y - 22.0));
        let mut animating = if self.show_panel {
            let mut panel = ui.new_child(egui::UiBuilder::new().id_salt("player-options").max_rect(area));
            panel.set_clip_rect(painter.clip_rect().intersect(area));
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(&mut panel, |ui| {
                self.settings_panel(ui, ui.max_rect());
            });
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
                rest: None,
            };
            let mut lyrics_ui = ui.new_child(egui::UiBuilder::new().id_salt("player-lyrics").max_rect(area));
            lyrics_ui.set_clip_rect(painter.clip_rect().intersect(area));
            self.lyrics_area(&lyrics_ui, area, &style)
        };

        // Progress bar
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
        if text_button(ui, Rect::from_min_size(pos2(ox, aux_y - 12.0), vec2(24.0, 24.0)), "off-", "−", "Lyrics earlier ( [ )", ink, 1.0).clicked() {
            self.nudge_offset(-250);
        }
        draw::paint(&painter, pos2(ox + 28.0, aux_y - offset.size().y / 2.0), &offset, look.ink(0.5));
        if text_button(ui, Rect::from_min_size(pos2(ox + 32.0 + offset.size().x, aux_y - 12.0), vec2(24.0, 24.0)), "off+", "+", "Lyrics later ( ] )", ink, 1.0).clicked() {
            self.nudge_offset(250);
        }

        // Text size (right)
        let rx = inner.right();
        if text_button(ui, Rect::from_min_size(pos2(rx - 24.0, aux_y - 12.0), vec2(24.0, 24.0)), "font+", "A+", "Bigger text", ink, 1.0).clicked() {
            self.nudge_font(0.1);
        }
        if text_button(ui, Rect::from_min_size(pos2(rx - 52.0, aux_y - 12.0), vec2(24.0, 24.0)), "font-", "A−", "Smaller text", ink, 1.0).clicked() {
            self.nudge_font(-0.1);
        }

        resize_grip(ui, rect, ink, 1.0);
        if !self.show_panel && !self.asking_update {
            self.update_pill(ui, pos2(cx, bar_y - 38.0));
        }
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
        let cols = if area.width() < 305.0 { 3 } else { 5 };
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
            let name = Text::new(11.0, draw::semibold()).truncate(sw).layout(&painter, id.name().to_string());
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

        // Pronunciation subtitles.
        let left = area;
        y += label(y, "PRONUNCIATION (JAPANESE, KOREAN, CHINESE…)");
        let on = self.settings.romanize;
        let mut picked_r = None;
        y = chips(
            ui,
            &painter,
            left,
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
        ui.advance_cursor_after_rect(Rect::from_min_max(area.min, pos2(area.right(), y + 4.0)));
    }

    /// Asks whether to update now. Nothing installs unless the user says so;
    /// "Not now" leaves the small pill in the player for later.
    fn update_prompt(&mut self, ui: &mut Ui, rect: Rect) {
        if !self.asking_update {
            return;
        }
        let Some(found) = self.updater.found.clone() else { return };
        let es = crate::guide::system_is_spanish();
        let (version, ready) = match &found {
            crate::update::Update::Ready { version, .. } => (version.clone(), true),
            crate::update::Update::Available { version, .. } => (version.clone(), false),
        };
        let look = self.look;
        let painter = ui.painter().clone();

        // Dim everything behind and keep clicks from reaching it.
        ui.interact(rect, Id::unique("update-backdrop"), Sense::click());
        painter.rect_filled(rect, 0.0, draw::black(0.45));

        let w = (rect.width() - 24.0).min(380.0);
        let title = Text::new(16.0, draw::bold()).wrap(w - 40.0).layout(&painter, if es { format!("Karalume {version} está disponible") } else { format!("Karalume {version} is available") });
        let body_text = match (ready, es) {
            (true, true) => "¿Quieres actualizar ahora? Karalume se cerrará, se instalará la nueva versión y volverá a abrirse.",
            (true, false) => "Update now? Karalume will close, install the new version and open again.",
            (false, true) => "¿Quieres descargarla? Se abrirá la página de la nueva versión.",
            (false, false) => "Download it? The new version's page will open.",
        };
        let compact = rect.height() < 260.0;
        let body = Text::new(12.5, egui::FontFamily::Proportional).wrap(w - 40.0).layout(&painter, if compact { String::new() } else { body_text.to_string() });
        let bh = 34.0;
        let h = 20.0 + title.size().y + if compact { 0.0 } else { 8.0 + body.size().y } + 18.0 + bh + 20.0;
        let card = Rect::from_center_size(rect.center(), vec2(w, h));
        painter.rect_filled(card.translate(vec2(0.0, 6.0)), 16.0, draw::black(0.25));
        painter.rect_filled(card, 16.0, draw::rgb(draw::mix(look.bg_top, look.bg_bottom, 0.5), 1.0));
        painter.rect_stroke(card, 16.0, Stroke::new(1.0, draw::rgb(look.accent, 0.45)), StrokeKind::Inside);
        let mut y = card.top() + 20.0;
        draw::paint(&painter, pos2(card.left() + 20.0, y), &title, look.ink(0.95));
        y += title.size().y;
        if !compact {
            y += 8.0;
            draw::paint(&painter, pos2(card.left() + 20.0, y), &body, look.ink(0.7));
            y += body.size().y;
        }
        y += 18.0;

        let yes = if ready { if es { "Actualizar" } else { "Update" } } else if es { "Descargar" } else { "Download" };
        let no = if es { "Ahora no" } else { "Not now" };
        let bw = (w - 40.0 - 10.0) / 2.0;
        let r_no = Rect::from_min_size(pos2(card.left() + 20.0, y), vec2(bw, bh));
        let r_yes = Rect::from_min_size(pos2(card.right() - 20.0 - bw, y), vec2(bw, bh));
        let button = |r: Rect, text: &str, main: bool, key: &'static str| -> bool {
            let resp = ui.interact(r, Id::unique(key), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            let hv = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.12);
            if main {
                painter.rect_filled(r, bh / 2.0, draw::rgb(look.accent, 0.88 + 0.12 * hv));
            } else {
                painter.rect_filled(r, bh / 2.0, look.ink(0.06 + 0.06 * hv));
                painter.rect_stroke(r, bh / 2.0, Stroke::new(1.0, look.ink(0.25)), StrokeKind::Inside);
            }
            let g = Text::new(13.0, draw::bold()).center().layout(&painter, text.to_string());
            let col = if main { draw::rgb(look.bg_bottom, 1.0) } else { look.ink(0.85) };
            draw::paint(&painter, pos2(r.center().x, r.center().y - g.size().y / 2.0), &g, col);
            resp.clicked()
        };
        let said_no = button(r_no, no, false, "update-no");
        let said_yes = button(r_yes, yes, true, "update-yes");
        if said_no || ui.input(|i| i.key_pressed(Key::Escape)) {
            self.asking_update = false;
        }
        if said_yes {
            self.asking_update = false;
            match found {
                crate::update::Update::Ready { .. } => {
                    if self.updater.install(true) {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    } else {
                        self.show_toast(if es { "No se pudo iniciar la actualización" } else { "Couldn't start the update" });
                    }
                }
                crate::update::Update::Available { page, .. } => ui.ctx().open_url(egui::OpenUrl::new_tab(page)),
            }
        }
    }

    /// "Karalume X is ready · Update now" (or "… is out · Get it" for portable copies).
    fn update_pill(&mut self, ui: &mut Ui, center: Pos2) {
        let Some(found) = self.updater.found.clone() else { return };
        let es = crate::guide::system_is_spanish();
        let (text, action) = match &found {
            crate::update::Update::Ready { version, .. } => (
                if es { format!("Karalume {version} está lista") } else { format!("Karalume {version} is ready") },
                if es { "Actualizar ahora" } else { "Update now" },
            ),
            crate::update::Update::Available { version, .. } => (
                if es { format!("Salió Karalume {version}") } else { format!("Karalume {version} is out") },
                if es { "Descargar" } else { "Get it" },
            ),
        };
        let painter = ui.painter().clone();
        let look = self.look;
        let tg = Text::new(12.5, draw::semibold()).layout(&painter, text);
        let ag = Text::new(12.5, draw::bold()).layout(&painter, action.to_string());
        let h = 30.0;
        let w = tg.size().x + ag.size().x + 44.0;
        let r = Rect::from_center_size(center, vec2(w, h));
        let resp = ui.interact(r, Id::unique("update-pill"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        let hv = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.12);
        painter.rect_filled(r, h / 2.0, draw::rgb(draw::mix(look.bg_bottom, look.accent, 0.18 + 0.12 * hv), 0.97));
        painter.rect_stroke(r, h / 2.0, Stroke::new(1.0, draw::rgb(look.accent, 0.6)), StrokeKind::Inside);
        draw::paint(&painter, pos2(r.left() + 14.0, r.center().y - tg.size().y / 2.0), &tg, look.ink(0.85));
        draw::paint(&painter, pos2(r.right() - 14.0 - ag.size().x, r.center().y - ag.size().y / 2.0), &ag, draw::rgb(look.accent, 1.0));
        if resp.clicked() {
            match found {
                crate::update::Update::Ready { .. } => {
                    if self.updater.install(true) {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
                crate::update::Update::Available { page, .. } => ui.ctx().open_url(egui::OpenUrl::new_tab(page)),
            }
        }
    }

    // ------------------------------------------------------------ widget

    fn ui_widget(&mut self, ui: &mut Ui, rect: Rect) -> bool {
        let ctx = ui.ctx().clone();
        let painter = ui.painter().clone();
        let hovered = ctx.input(|i| i.pointer.hover_pos()).is_some_and(|p| rect.contains(p));
        let hv = ctx.animate_bool_with_time(Id::unique("widget-hover"), hovered, 0.2);

        let lava = self.lava_texture(&ctx, rect.size());
        let look = self.look;
        let ink = look.fg;
        theme::paint_background(&painter, rect, 18.0, &look, lava.as_ref(), self.settings.widget_opacity);
        painter.rect_stroke(rect.shrink(0.5), 18.0, Stroke::new(1.0, look.ink(0.14 + 0.1 * hv)), StrokeKind::Inside);

        let drag = ui.interact(rect, Id::unique("drag-bg"), Sense::click_and_drag());
        if drag.drag_started() {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }
        if drag.double_clicked() {
            self.set_mode(&ctx, Mode::Player);
        }

        let inner = rect.shrink2(vec2(14.0, 10.0));
        let footer = inner.bottom() - 24.0;
        let content_bottom = footer - 5.0;
        let details_width = (inner.width() * 0.32).clamp(106.0, 220.0);
        let details_left = inner.right() - details_width;
        let divider_x = details_left - 10.0;
        let area = Rect::from_min_max(inner.min, pos2(divider_x - 10.0, content_bottom));
        painter.line_segment(
            [pos2(divider_x, inner.top() + 4.0), pos2(divider_x, content_bottom - 4.0)],
            Stroke::new(1.0, look.ink(0.18)),
        );

        let clock = Text::new(13.0, draw::bold()).layout(&painter, local_clock_text());
        draw::paint(&painter, pos2(details_left, inner.top()), &clock, look.ink(0.9));
        let es = crate::guide::system_is_spanish();
        let (title, artist) = self.now.as_ref().map_or(
            (if es { "Nada sonando" } else { "Nothing playing" }, ""),
            |n| (n.track.title.as_str(), n.track.artist.as_str()),
        );
        let title = Text::new(15.0, draw::bold()).truncate(details_width).layout(&painter, title);
        let artist = Text::new(12.0, draw::semibold()).truncate(details_width).layout(&painter, artist);
        let title_top = inner.top() + clock.size().y + 5.0;
        draw::paint(&painter, pos2(details_left, title_top), &title, look.ink(0.94));
        draw::paint(&painter, pos2(details_left, title_top + title.size().y + 2.0), &artist, look.ink(0.72));

        let style = LyricsStyle {
            font_size: (area.height() * 0.32).clamp(16.0, 27.0) * self.settings.font_scale,
            gap: 8.0,
            center: false,
            anchor: 0.5,
            shadow: true,
            halo: false,
            karaoke: self.settings.karaoke,
            mood: self.mood(),
            rest: None,
        };
        let mut lyrics_ui = ui.new_child(egui::UiBuilder::new().id_salt("widget-lyrics").max_rect(area));
        lyrics_ui.set_clip_rect(painter.clip_rect().intersect(area));
        let mut animating = self.lyrics_area(&lyrics_ui, area, &style);

        // Hover controls
        if hv > 0.01 {
            let a = hv;
            let bs = 24.0;
            let top = footer;
            let mut x = inner.right() - 10.0 - bs;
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
            resize_grip(ui, rect, ink, a);
            animating |= hv < 0.99;
        }
        animating |= self.toast.is_some();
        self.draw_toast(ui, rect);
        animating
    }
}

impl LyricApp {
    /// Schedules the next frame. While something moves, frames follow the
    /// display (vsync paces them at 60, 120, 144, 240 Hz…), so motion is as
    /// smooth as the screen allows. Timed repaints aren't used for that:
    /// Windows' ~15.6 ms timer turns "in 16 ms" into ~31 ms, about 30 fps.
    /// While a game has the mouse, Karalume holds itself to 60 fps to leave
    /// the GPU to the game; at rest it wakes only a few times a second. A
    /// 250 fps ceiling guards against drivers that don't honor vsync.
    fn next_frame(&mut self, ctx: &egui::Context, moving: bool) {
        if !moving {
            ctx.request_repaint_after(Duration::from_millis(250));
            return;
        }
        let cap = if self.passthrough { 60.0 } else { 250.0 };
        let min = Duration::from_secs_f64(1.0 / cap);
        let spent = self.frame_at.elapsed();
        if spent < min {
            // std's sleep uses a high-resolution timer on Windows 10+.
            std::thread::sleep(min - spent);
        }
        self.frame_at = Instant::now();
        ctx.request_repaint();
    }

    /// With KARALUME_FPS set: frames per second in a corner, for testing.
    fn fps_readout(&mut self, ui: &Ui, rect: Rect) {
        if !self.show_fps {
            return;
        }
        let now = Instant::now();
        self.fps_frames.push_back(now);
        while self.fps_frames.front().is_some_and(|t| now - *t > Duration::from_secs(1)) {
            self.fps_frames.pop_front();
        }
        let painter = ui.painter();
        let g = Text::new(13.0, draw::bold()).layout(painter, format!("{} fps", self.fps_frames.len()));
        let r = Rect::from_min_size(rect.left_bottom() + vec2(10.0, -30.0), g.size() + vec2(12.0, 6.0));
        painter.rect_filled(r, 4.0, draw::black(0.6));
        draw::paint(painter, r.min + vec2(6.0, 3.0), &g, draw::white(0.9));
    }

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

// ---------------------------------------------------------------- fullscreen stage

impl LyricApp {
    fn set_stage(&mut self, ctx: &egui::Context, on: bool) {
        if on == self.stage {
            return;
        }
        self.stage = on;
        self.show_panel = false;
        self.stage_moved = Instant::now();
        self.kara_pos = f32::NAN;
        if on {
            // Start with the arm parked so it swings over and drops the needle.
            self.deck.track_changed(self.now.is_some(), false);
            ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(vec2(260.0, 110.0)));
            ctx.send_viewport_cmd(ViewportCommand::MaxInnerSize(egui::Vec2::INFINITY));
        } else {
            self.scene_art = stage::SceneArt::default(); // free the painting
        }
        ctx.send_viewport_cmd(ViewportCommand::Fullscreen(on));
        if !on {
            self.settings.mode.apply_window_bounds(ctx);
        }
    }

    fn song_progress(&self) -> f32 {
        match &self.now {
            Some(n) if n.track.duration_ms > 0 => (self.clock.now() / n.track.duration_ms as f64).clamp(0.0, 1.0) as f32,
            _ => 0.0,
        }
    }

    fn ui_stage(&mut self, ui: &mut Ui, rect: Rect) {
        let ctx = ui.ctx().clone();
        let t = ctx.input(|i| i.time) as f32;
        let dt = ctx.input(|i| i.stable_dt).min(0.1);
        let scene = self.settings.scene;
        let look = scene.look(self.settings.minimalist_dark);
        let es = crate::guide::system_is_spanish();

        let input = stage::DeckInput { has_track: self.now.is_some(), playing: self.clock.playing, progress: self.song_progress() };
        let label = self.cover.as_ref().map(|c| stage::Label { tex: c.tex.clone(), mini: c.mini.clone() });
        self.deck.update(dt, &input, label.as_ref());

        if ui.interact(rect, Id::unique("stage-bg"), Sense::click()).double_clicked() {
            self.set_stage(&ctx, false);
            return;
        }
        let (title, artist) = match &self.now {
            Some(n) => (n.track.title.clone(), n.track.artist.clone()),
            None => (if es { "Nada sonando" } else { "Nothing playing" }.to_string(), if es { "Pon música en cualquier app" } else { "Play music in any app" }.to_string()),
        };

        match scene {
            Scene::Night => self.ui_stage_night(ui, rect, &look, label.as_ref(), t, &title, &artist, es),
            Scene::Minimalist => self.ui_stage_minimalist(ui, rect, &look, label.as_ref(), t, &title, &artist, es),
            _ => {
                let wide = stage::wants_wide(rect);
                match self.scene_art.get(&ctx, scene, wide) {
                    Some(tex) => self.ui_stage_art(ui, rect, scene, wide, &tex, &look, label.as_ref(), t, &title, &artist, es),
                    None => stage::vgrad(ui.painter(), rect, draw::rgb(look.bg_top, 1.0), draw::rgb(look.bg_bottom, 1.0)),
                }
            }
        }
        self.stage_chrome(ui, rect, &look, es);
        self.draw_toast(ui, rect);
    }

    /// Night: a view up from the forest to tonight's Moon, with the clock,
    /// turntable, lyrics and a quote for the music.
    #[allow(clippy::too_many_arguments)]
    fn ui_stage_night(&mut self, ui: &mut Ui, rect: Rect, look: &Look, label: Option<&stage::Label>, t: f32, title: &str, artist: &str, es: bool) {
        let painter = ui.painter().clone();
        let mood = self.mood();
        let family = mood.family();
        let h = rect.height();
        let w = rect.width();
        let portrait = w < h * 1.2;

        // Tonight's Moon lights the sky: fewer faint stars when it's full.
        // KARALUME_MOON_AGE (0..1) shows another phase, for testing.
        let age = std::env::var("KARALUME_MOON_AGE").ok().and_then(|v| v.parse().ok()).unwrap_or_else(|| crate::clock::moon_age(&crate::clock::now()));
        let lit = crate::clock::moon_lit(age);
        let (mc, mr) = if portrait {
            (rect.lerp_inside(vec2(0.78, 0.18)), (h * 0.035).min(w * 0.055))
        } else {
            (rect.lerp_inside(vec2(0.80, 0.20)), h * 0.052)
        };
        stage::night_sky(&painter, rect, t, lit, Some((mc, mr)));
        let moon_tex = self.scene_art.moon.get(ui.ctx()).and_then(|t| t.first().map(|t| t.id()));
        stage::draw_moon(&painter, mc, mr, moon_tex, age, stage::sky_color(rect, mc.y));
        // Composite the trees over the entire sky, including the meteor trails.
        self.scene_art.draw_night_canopy(&painter, rect);

        let (clock_r, deck_r) = if portrait {
            (
                Rect::from_min_max(rect.lerp_inside(vec2(0.05, 0.075)), rect.lerp_inside(vec2(0.71, 0.255))),
                Rect::from_min_max(rect.lerp_inside(vec2(0.08, 0.78)), rect.lerp_inside(vec2(0.42, 0.94))),
            )
        } else {
            (
                Rect::from_min_max(rect.lerp_inside(vec2(0.045, 0.095)), rect.lerp_inside(vec2(0.315, 0.625))),
                Rect::from_min_max(rect.lerp_inside(vec2(0.075, 0.68)), rect.lerp_inside(vec2(0.285, 0.92))),
            )
        };
        self.stage_clock(&painter, clock_r, Scene::Night, look, es, portrait);
        let (center, scale) = stage::deck_fit(deck_r, 1.0);
        let chassis = self.scene_art.night_turntable.get(ui.ctx()).and_then(|t| t.first().map(|t| t.id()));
        let mut deck_style = Scene::Night.deck_style();
        deck_style.label_font = family.clone();
        stage::draw_deck(&painter, center, scale, 1.0, &self.deck, &deck_style, label, t, None, chassis);
        stage::draw_firefly(&painter, center, scale, t);

        let quote_r = if portrait {
            Rect::from_min_max(rect.lerp_inside(vec2(0.49, 0.76)), rect.lerp_inside(vec2(0.95, 0.96)))
        } else {
            Rect::from_min_max(rect.lerp_inside(vec2(0.42, 0.76)), rect.lerp_inside(vec2(0.88, 0.92)))
        };
        self.night_quote(&painter, quote_r, look, t, es, family.clone());
        if !portrait {
            // A hairline between the clock and the lyrics.
            let x = rect.left() + w * 0.325;
            painter.line_segment([pos2(x, rect.top() + h * 0.3), pos2(x, rect.bottom() - h * 0.3)], Stroke::new(1.0, draw::rgb(look.accent, 0.12)));
        }

        let col = if portrait {
            Rect::from_min_max(rect.lerp_inside(vec2(0.08, 0.27)), rect.lerp_inside(vec2(0.92, 0.68)))
        } else {
            Rect::from_min_max(rect.lerp_inside(vec2(0.36, 0.14)), rect.lerp_inside(vec2(0.94, 0.73)))
        };
        let head = Text::new(h * 0.018, family.clone()).spacing(1.5).truncate(col.width()).center().layout(&painter, format!("{title}  ·  {artist}"));
        draw::paint(&painter, pos2(col.center().x, col.top()), &head, draw::rgb(look.accent, 0.45));
        let area = Rect::from_min_max(pos2(col.left(), col.top() + h * 0.06), col.right_bottom());
        // The current line in soft white, the rest in a dim yellow.
        let style = LyricsStyle {
            font_size: h * 0.036 * self.settings.font_scale,
            gap: h * 0.018,
            center: true,
            anchor: 0.42,
            shadow: false,
            halo: false,
            karaoke: self.settings.karaoke,
            mood,
            rest: Some(look.accent),
        };
        self.lyrics_area_in(ui, area, &style, look);
        let progress_y = rect.top() + h * if portrait { 0.70 } else { 0.94 };
        let bar = Rect::from_min_max(pos2(col.left() + col.width() * 0.2, progress_y), pos2(col.right() - col.width() * 0.2, progress_y + h * 0.025));
        self.stage_progress(&painter, bar, look, h * 0.0075, family);
    }

    /// A quote that suits the music's mood (from its genre), changing every
    /// minute or so with a slow fade.
    fn night_quote(&self, painter: &Painter, r: Rect, look: &Look, t: f32, es: bool, family: egui::FontFamily) {
        const EVERY: f64 = 60.0;
        let mood = FontMood::Auto.resolve(self.genre.as_deref());
        let (seed, elapsed) = match &self.now {
            Some(n) => {
                let mut hs = std::collections::hash_map::DefaultHasher::new();
                n.track.title.hash(&mut hs);
                n.track.artist.hash(&mut hs);
                (hs.finish(), self.clock.now() / 1000.0)
            }
            None => (0, t as f64),
        };
        let (q, _) = crate::quotes::pick(mood, seed, elapsed, EVERY);
        // Fade in and out at the edges of each quote's minute.
        let into = elapsed.rem_euclid(EVERY) as f32;
        let fade = (into / 2.5).min((EVERY as f32 - into) / 2.5).clamp(0.0, 1.0);
        let fade = fade * fade * (3.0 - 2.0 * fade);
        let h = painter.clip_rect().height();
        let size = (h * 0.021).max(12.0).min(r.width() / 14.0);
        let body = Text::new(size, family.clone()).wrap(r.width()).center();
        let g = body.layout(painter, format!("“{}”", if es { q.es } else { q.en }));
        let author = Text::new(size * 0.62, family).spacing(size * 0.12).wrap(r.width()).center();
        let a = author.layout(painter, format!("— {}", q.author.to_uppercase()));
        let total = g.size().y + size * 0.6 + a.size().y;
        let y = r.top() + ((r.height() - total) / 2.0).max(0.0);
        let x = r.center().x;
        draw::paint(painter, pos2(x, y), &g, draw::rgb(look.fg, 0.55 * fade));
        draw::paint(painter, pos2(x, y + g.size().y + size * 0.6), &a, draw::rgb(look.accent, 0.5 * fade));
    }

    /// The local clock and calendar, with the scene's display and label fonts.
    fn stage_clock(&self, painter: &Painter, r: Rect, scene: Scene, look: &Look, es: bool, side_by_side: bool) {
        let now = crate::clock::now();
        let prefs = crate::clock::prefs(es);
        let h = painter.clip_rect().height();
        let ink = |a: f32| draw::rgb(look.fg, a);
        let accent = |a: f32| draw::rgb(look.accent, a);
        let (digits, labels) = match scene {
            Scene::Cafe => (self.mood().family(), draw::semibold()),
            Scene::Karaoke => (draw::semibold(), draw::semibold()),
            Scene::Home => (FontMood::Pixel.family(), FontMood::Pixel.family()),
            Scene::Night => {
                let family = self.mood().family();
                (family.clone(), family)
            }
            Scene::Minimalist => (egui::FontFamily::Monospace, egui::FontFamily::Monospace),
        };
        let (time_r, cal_r) = if side_by_side {
            let split = r.left() + r.width() * 0.54;
            let gap = r.width() * 0.035;
            (
                Rect::from_min_max(r.min, pos2(split - gap, r.bottom())),
                Rect::from_min_max(pos2(split + gap, r.top()), r.max),
            )
        } else {
            let split = r.top() + r.height() * 0.38;
            let gap = r.height() * 0.02;
            (
                Rect::from_min_max(r.min, pos2(r.right(), split - gap)),
                Rect::from_min_max(pos2(r.left(), split + gap), r.max),
            )
        };

        let (time, ampm) = crate::clock::time_text(&now, prefs.h24);
        let big = (time_r.height() * 0.69).min(time_r.width() * if ampm.is_empty() { 0.31 } else { 0.27 });
        let (hh, mm) = time.split_once(':').unwrap_or((&time, ""));
        let part = |s: &str| Text::new(big, digits.clone()).layout(painter, s.to_owned());
        let (hg, cg, mg) = (part(hh), part(":"), part(mm));
        let suffix = Text::new(big * 0.24, labels.clone()).layout(painter, ampm);
        let digits_w = hg.size().x + cg.size().x + mg.size().x;
        let suffix_gap = if ampm.is_empty() { 0.0 } else { big * 0.12 };
        let left = time_r.center().x - (digits_w + suffix_gap + suffix.size().x) / 2.0;
        let time_h = hg.size().y.max(mg.size().y);
        let date_size = (time_r.height() * 0.19).min(h * 0.027).min(time_r.width() * 0.095);
        let date = Text::new(date_size, labels.clone())
            .wrap(time_r.width()).center().layout(painter, crate::clock::long_date(&now, es));
        let date_gap = h * 0.005;
        let y = time_r.center().y - (time_h + date_gap + date.size().y) / 2.0;
        let pulse = if scene == Scene::Night {
            let t = painter.ctx().input(|i| i.time) as f32;
            0.55 + 0.23 * (t * std::f32::consts::PI).cos()
        } else {
            0.92
        };
        draw::paint(painter, pos2(left, y), &hg, ink(0.94));
        draw::paint(painter, pos2(left + hg.size().x, y), &cg, accent(pulse));
        draw::paint(painter, pos2(left + hg.size().x + cg.size().x, y), &mg, ink(0.94));
        if !ampm.is_empty() {
            draw::paint(painter, pos2(left + digits_w + suffix_gap, y + time_h * 0.62), &suffix, accent(0.82));
        }
        draw::paint(painter, pos2(time_r.center().x, y + time_h + date_gap), &date, ink(0.82));

        let month = format!("{} {}", crate::clock::month_name(now.month, es), now.year).to_uppercase();
        let month_size = (cal_r.height() * 0.095).min(h * 0.021).min(cal_r.width() * 0.078);
        let month = Text::new(month_size, labels.clone()).truncate(cal_r.width()).center().layout(painter, month);
        let grid_gap = cal_r.height() * 0.035;
        let header_h = month.size().y + grid_gap;
        // Fit six weeks so the time and calendar keep their positions every month.
        let cell_w = (cal_r.width() / 7.0).min(h * 0.065);
        let cell_h = ((cal_r.height() - header_h) / 7.0).min(h * 0.049);
        if cell_h <= 0.0 {
            return;
        }
        let cx = cal_r.center().x;
        let top = cal_r.center().y - (header_h + 7.0 * cell_h) / 2.0;
        draw::paint(painter, pos2(cx, top), &month, accent(0.9));
        let x0 = cx - cell_w * 3.5;
        let line_y = top + month.size().y + grid_gap * 0.5;
        painter.line_segment([pos2(x0, line_y), pos2(x0 + cell_w * 7.0, line_y)], Stroke::new(1.0, accent(0.30)));
        let cell = cell_h.min(cell_w);
        let fs = cell * 0.53;
        let at = |col: u32, row: f32| pos2(x0 + (col as f32 + 0.5) * cell_w, top + header_h + (row + 0.5) * cell_h);
        for c in 0..7 {
            let g = Text::new(fs * 0.85, labels.clone()).center().layout(painter, crate::clock::weekday_initial((c + prefs.first_day) % 7, es));
            let p = at(c, 0.0);
            draw::paint(painter, pos2(p.x, p.y - g.size().y / 2.0), &g, ink(0.58));
        }
        let offset = (crate::clock::first_weekday(&now) + 7 - prefs.first_day) % 7;
        for d in 1..=crate::clock::days_in_month(now.year, now.month) {
            let k = offset + d - 1;
            let p = at(k % 7, 1.0 + (k / 7) as f32);
            let today = d == now.day;
            if today {
                painter.circle_filled(p, cell * 0.43, accent(0.15));
                painter.circle_stroke(p, cell * 0.43, Stroke::new(1.0, accent(0.78)));
            }
            let g = Text::new(fs, labels.clone()).center().layout(painter, d.to_string());
            let a = if d < now.day { 0.49 } else { 0.81 };
            draw::paint(painter, pos2(p.x, p.y - g.size().y / 2.0), &g, if today { accent(1.0) } else { ink(a) });
        }
    }

    /// A scene over its painting: the deck and lyrics are placed where the
    /// picture has room for them (the table, the cloth, the stage).
    #[allow(clippy::too_many_arguments)]
    fn ui_stage_art(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        scene: Scene,
        wide: bool,
        tex: &TextureHandle,
        look: &Look,
        label: Option<&stage::Label>,
        t: f32,
        title: &str,
        artist: &str,
        es: bool,
    ) {
        let Some(art) = stage::art(scene, wide) else { return };
        let painter = ui.painter().clone();
        let fit = stage::Fit::cover(rect, tex.resolution_vec2());
        fit.draw(&painter, tex.id());
        let grid = fit.grid(art.pixels);
        stage::draw_fx(&painter, &fit, &art.fx, t, grid);

        // Screens shaped unlike the painting crop it; keep things on screen.
        let h = rect.height();
        let portrait = rect.width() < h * 1.2;
        let region = |x0, y0, x1, y1| Rect::from_min_max(rect.lerp_inside(vec2(x0, y0)), rect.lerp_inside(vec2(x1, y1)));
        let safe = rect.shrink2(vec2(rect.width() * 0.02, rect.height() * 0.03));
        let painted_deck = fit.rect(art.deck);
        let deck_r = if scene == Scene::Karaoke {
            painted_deck
        } else if portrait {
            region(0.13, 0.76, 0.87, 0.94)
        } else {
            stage::trim_inside(painted_deck, safe)
        };
        let (c, s) = stage::deck_on(deck_r, art.deck_sy);
        // Karaoke's deck belongs on the painted table. Cropping the table
        // away should not relocate the deck somewhere else in the room.
        let show_deck = scene != Scene::Karaoke || rect.contains_rect(deck_r);
        if show_deck {
            if scene == Scene::Karaoke {
                stage::glow(&painter, c + vec2(0.2 * s, 0.0), vec2(s * 1.7, s * 0.65), draw::rgb([1.0, 0.85, 0.6], 0.045));
            }
            let real = if scene == Scene::Cafe { self.scene_art.real_deck.get(ui.ctx()) } else { None };
            match real {
                Some(tex) if tex.len() == 3 => stage::draw_real_deck(&painter, deck_r, &self.deck, &tex, label, scene.deck_style().accent),
                _ => stage::draw_deck(&painter, c, s, art.deck_sy, &self.deck, &scene.deck_style(), label, t, grid, None),
            }
        }

        let mut col = if portrait { region(0.08, 0.32, 0.92, 0.72) } else { stage::keep_inside(fit.rect(art.text), safe) };
        // On cropped screens the lyrics stop above the deck instead of running into it.
        let deck_top = c.y - (1.3 * art.deck_sy + 0.35 * (1.0 - art.deck_sy * art.deck_sy).sqrt()) * s;
        if show_deck && !portrait && col.right() > c.x - 1.3 * s && col.left() < c.x + 1.75 * s {
            col.max.y = col.max.y.min(deck_top - h * 0.02).max(col.min.y + h * 0.2);
        }
        let clock_r = if portrait {
            region(0.10, 0.10, 0.90, 0.28)
        } else {
            match scene {
                Scene::Cafe => {
                    let clock = Rect::from_min_max(col.min, pos2(col.right(), col.top() + h * 0.21));
                    col.min.y = clock.bottom() + h * 0.036;
                    clock
                }
                Scene::Karaoke => region(0.062, 0.12, 0.264, 0.425),
                Scene::Home => {
                    col.min.x = col.left() + col.width() * 0.43;
                    let clock = region(0.286, 0.15, 0.452, 0.51);
                    stage::keep_inside(clock.translate(vec2(col.left() - clock.right() - h * 0.02, 0.0)), safe)
                }
                Scene::Night | Scene::Minimalist => unreachable!("procedural scene has no painting"),
            }
        };
        let clock_pad = h * 0.012;
        let panel = clock_r.expand(clock_pad);
        let fill = draw::rgb(look.bg_top, if scene == Scene::Cafe { 0.82 } else { 0.76 });
        let radius = if scene == Scene::Home { 0.0 } else { clock_pad * 0.65 };
        painter.rect_filled(panel, radius, fill);
        painter.rect_stroke(panel, radius, Stroke::new(1.0, draw::rgb(look.accent, 0.23)), egui::StrokeKind::Inside);
        self.stage_clock(&painter, clock_r, scene, look, es, portrait || scene == Scene::Cafe);

        let mood = if art.pixels > 0.0 { FontMood::Pixel } else { self.mood() };
        let fs = self.settings.font_scale;
        match scene {
            Scene::Cafe => {
                let mut y = col.top();
                let cap = Text::new(h * 0.015, draw::semibold()).spacing(2.5).layout(&painter, if es { "SONANDO AHORA" } else { "NOW PLAYING" });
                draw::paint(&painter, pos2(col.left(), y), &cap, draw::rgb(look.accent, 0.9));
                y += cap.size().y + h * 0.014;
                let tg = Text::new(h * 0.042 * mood.scale(), mood.family()).spacing(mood.spacing() * 0.5).truncate(col.width()).layout(&painter, mood.transform(title));
                draw::paint(&painter, pos2(col.left(), y), &tg, look.ink(0.95));
                y += tg.size().y + h * 0.006;
                let ag = Text::new(h * 0.022, draw::semibold()).truncate(col.width()).layout(&painter, artist.to_string());
                draw::paint(&painter, pos2(col.left(), y), &ag, look.ink(0.6));
                y += ag.size().y + h * 0.04;
                let area = Rect::from_min_max(pos2(col.left(), y), pos2(col.right(), col.bottom() - h * 0.07));
                let style = LyricsStyle { font_size: h * 0.034 * fs, gap: h * 0.018, center: false, anchor: 0.28, shadow: false, halo: false, karaoke: self.settings.karaoke, mood, rest: None };
                self.lyrics_area_in(ui, area, &style, look);
                self.stage_progress(&painter, Rect::from_min_max(pos2(col.left(), col.bottom() - h * 0.03), col.right_bottom()), look, 0.0, draw::semibold());
            }
            Scene::Karaoke => {
                // Quiet title in gold small caps; the lyrics take the spotlight.
                let head = Text::new(h * 0.016, draw::semibold()).spacing(3.0).truncate(col.width() * 0.9).center().layout(&painter, format!("{}  ·  {}", title.to_uppercase(), artist.to_uppercase()));
                draw::shadow(&painter, pos2(col.center().x, col.top()), &head, 0.8, look.shadow_color());
                draw::paint(&painter, pos2(col.center().x, col.top()), &head, look.ink(0.85));
                let area = Rect::from_min_max(pos2(col.left(), col.top() + h * 0.07), pos2(col.right(), col.bottom() - h * 0.12));
                self.karaoke_guided(ui, area, look, 1.0);
                let wave = Rect::from_min_max(pos2(col.left() + col.width() * 0.08, col.bottom() - h * 0.075), pos2(col.right() - col.width() * 0.08, col.bottom()));
                self.stage_wave(&painter, wave, look);
            }
            Scene::Home => {
                // A soft shade on the firelit wall so the lyrics read clearly.
                stage::glow(&painter, col.center(), col.size() * vec2(0.62, 0.6), draw::rgb([0.1, 0.05, 0.04], 0.5));
                let head = Text::new(h * 0.022 * mood.scale(), mood.family()).truncate(col.width()).center().layout(&painter, format!("{title}  ·  {artist}"));
                draw::shadow(&painter, pos2(col.center().x, col.top()), &head, 1.0, look.shadow_color());
                draw::paint(&painter, pos2(col.center().x, col.top()), &head, look.ink(0.75));
                let area = Rect::from_min_max(pos2(col.left(), col.top() + h * 0.06), col.right_bottom());
                let style = LyricsStyle { font_size: h * 0.036 * fs, gap: h * 0.016, center: true, anchor: 0.42, shadow: true, halo: false, karaoke: self.settings.karaoke, mood, rest: None };
                self.lyrics_area_in(ui, area, &style, look);
            }
            Scene::Night | Scene::Minimalist => {}
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn ui_stage_minimalist(&mut self, ui: &mut Ui, rect: Rect, look: &Look, label: Option<&stage::Label>, t: f32, title: &str, artist: &str, es: bool) {
        let painter = ui.painter().clone();
        let h = rect.height();
        let portrait = rect.width() < h * 1.2;
        let region = |x0, y0, x1, y1| Rect::from_min_max(rect.lerp_inside(vec2(x0, y0)), rect.lerp_inside(vec2(x1, y1)));
        stage::draft_paper(&painter, rect, look);

        let (clock, deck, col, bar) = if portrait {
            (
                region(0.10, 0.10, 0.90, 0.27),
                region(0.22, 0.66, 0.78, 0.88),
                region(0.10, 0.31, 0.90, 0.64),
                region(0.10, 0.90, 0.90, 0.93),
            )
        } else {
            (
                region(0.082, 0.13, 0.322, 0.51),
                region(0.070, 0.57, 0.334, 0.89),
                region(0.41, 0.17, 0.91, 0.80),
                region(0.41, 0.85, 0.91, 0.88),
            )
        };
        self.stage_clock(&painter, clock, Scene::Minimalist, look, es, portrait);
        let (center, scale) = stage::deck_fit(deck, 1.0);
        let deck_painter = painter.with_clip_rect(deck.expand(h * 0.012));
        stage::draw_deck(&deck_painter, center, scale, 1.0, &self.deck, &stage::DeckStyle::draft(look), label, t, None, None);

        let title = Text::new(h * 0.046, draw::semibold()).truncate(col.width()).layout(&painter, title);
        draw::paint(&painter, col.min, &title, look.ink(0.96));
        let artist = Text::new(h * 0.019, egui::FontFamily::Monospace).truncate(col.width()).layout(&painter, artist);
        let artist_y = col.top() + title.size().y + h * 0.008;
        draw::paint(&painter, pos2(col.left(), artist_y), &artist, draw::rgb(look.accent, 0.93));
        let rule_y = artist_y + artist.size().y + h * 0.025;
        painter.line_segment([pos2(col.left(), rule_y), pos2(col.right(), rule_y)], Stroke::new(1.0, draw::rgb(look.accent, 0.55)));
        let area = Rect::from_min_max(pos2(col.left(), rule_y + h * 0.025), col.max);
        let style = LyricsStyle {
            font_size: h * 0.038 * self.settings.font_scale, gap: h * 0.018, center: false, anchor: 0.37,
            shadow: false, halo: false, karaoke: self.settings.karaoke, mood: FontMood::Clean, rest: None,
        };
        self.lyrics_area_in(ui, area, &style, look);
        self.stage_progress(&painter, bar, look, 0.0, draw::semibold());
    }

    /// The song as a SoundCloud-style waveform (louder choruses, quiet
    /// breaks), lit up to where it's playing, with times on both ends.
    fn stage_wave(&mut self, painter: &Painter, r: Rect, look: &Look) {
        let (pos, dur) = match &self.now {
            Some(n) => (self.clock.now(), n.track.duration_ms as f64),
            None => (0.0, 0.0),
        };
        let th = (r.height() * 0.24).max(10.0);
        let tl = Text::new(th, draw::semibold()).layout(painter, fmt_time(pos));
        let tr = Text::new(th, draw::semibold()).layout(painter, fmt_time(dur));
        let base = r.top() + r.height() * 0.7;
        draw::shadow(painter, pos2(r.left(), base - tl.size().y / 2.0), &tl, 0.5, look.shadow_color());
        draw::paint(painter, pos2(r.left(), base - tl.size().y / 2.0), &tl, look.ink(0.7));
        draw::shadow(painter, pos2(r.right() - tr.size().x, base - tr.size().y / 2.0), &tr, 0.5, look.shadow_color());
        draw::paint(painter, pos2(r.right() - tr.size().x, base - tr.size().y / 2.0), &tr, look.ink(0.5));
        let wl = r.left() + tl.size().x.max(tr.size().x) + 18.0;
        let wr = r.right() - tl.size().x.max(tr.size().x) - 18.0;
        let (bw, gap) = (3.0_f32, 2.0_f32);
        let n = (((wr - wl) / (bw + gap)) as usize).max(8);

        // Rebuilt only when the song or the width changes.
        let key = {
            let mut hs = std::collections::hash_map::DefaultHasher::new();
            if let Some(nw) = &self.now {
                nw.track.title.hash(&mut hs);
                nw.track.artist.hash(&mut hs);
                nw.track.duration_ms.hash(&mut hs);
            }
            matches!(&self.lyrics, LyricsState::Ready(Lyrics::Synced(_))).hash(&mut hs);
            hs.finish()
        };
        if self.wave.as_ref().is_none_or(|(k, m, _)| *k != key || *m != n) {
            let lines: &[LyricLine] = match &self.lyrics {
                LyricsState::Ready(Lyrics::Synced(src)) => src,
                _ => &[],
            };
            self.wave = Some((key, n, karaoke::song_wave(lines, dur.max(1.0), key, n)));
        }
        let Some((_, _, levels)) = &self.wave else { return };

        let up = r.height() * 0.62;
        let down = r.height() * 0.28;
        let played = if dur > 0.0 { (pos / dur).clamp(0.0, 1.0) as f32 } else { 0.0 };
        let px = wl + (wr - wl) * played;
        for (i, v) in levels.iter().enumerate() {
            let x = wl + i as f32 * (bw + gap);
            let top = Rect::from_min_max(pos2(x, base - (v * up).max(2.0)), pos2(x + bw, base - 1.0));
            let low = Rect::from_min_max(pos2(x, base + 1.0), pos2(x + bw, base + (v * down).max(1.0)));
            let lit = ((px - x) / bw).clamp(0.0, 1.0);
            if lit < 1.0 {
                painter.rect_filled(top, 0.0, look.ink(0.32));
                painter.rect_filled(low, 0.0, look.ink(0.12));
            }
            if lit > 0.0 {
                let cut = |b: Rect| Rect::from_min_max(b.min, pos2(b.left() + bw * lit, b.bottom()));
                painter.rect_filled(cut(top), 0.0, draw::rgb(look.accent, 0.95));
                painter.rect_filled(cut(low), 0.0, draw::rgb(look.accent, 0.4));
            }
        }
        // The playhead: a soft glow where the song is.
        if dur > 0.0 {
            stage::glow(painter, pos2(px, base - up * 0.3), vec2(16.0, up * 0.7), draw::rgb(look.accent, 0.18));
        }
    }

    /// Song progress with times at both ends and an optional serpentine path.
    fn stage_progress(&self, painter: &Painter, r: Rect, look: &Look, wave_height: f32, family: egui::FontFamily) {
        let (pos, dur) = match &self.now {
            Some(n) => (self.clock.now(), n.track.duration_ms as f64),
            None => (0.0, 0.0),
        };
        let tl = Text::new(r.height() * 0.5, family.clone()).layout(painter, fmt_time(pos));
        let tr = Text::new(r.height() * 0.5, family).layout(painter, fmt_time(dur));
        let cy = r.center().y;
        draw::paint(painter, pos2(r.left(), cy - tl.size().y / 2.0), &tl, look.ink(0.5));
        draw::paint(painter, pos2(r.right() - tr.size().x, cy - tr.size().y / 2.0), &tr, look.ink(0.5));
        let bar = Rect::from_min_max(pos2(r.left() + tl.size().x + 14.0, cy - 1.5), pos2(r.right() - tr.size().x - 14.0, cy + 1.5));
        if bar.width() <= 0.0 {
            return;
        }
        let progress = self.song_progress();
        if wave_height > 0.0 {
            let point = |u: f32| {
                pos2(bar.left() + bar.width() * u, cy + wave_height * (5.0 * std::f32::consts::PI * u).sin())
            };
            let path = |end: f32| (0..=64).map(|i| point(end * i as f32 / 64.0)).collect();
            painter.add(egui::Shape::line(path(1.0), Stroke::new(1.8, look.ink(0.20))));
            if progress > 0.0 {
                painter.add(egui::Shape::line(path(progress), Stroke::new(1.8, draw::rgb(look.accent, 0.78))));
            }
            painter.circle_filled(point(progress), 3.0, draw::rgb(look.accent, 0.9));
            return;
        }
        painter.rect_filled(bar, 2.0, look.ink(0.14));
        let fx = bar.left() + bar.width() * progress;
        painter.rect_filled(Rect::from_min_max(bar.min, pos2(fx, bar.bottom())), 2.0, draw::rgb(look.accent, 0.95));
        painter.circle_filled(pos2(fx, cy), 4.5, draw::rgb(look.accent, 1.0));
    }

    /// Karaoke-machine lyrics: one big line at a time with a bouncing ball,
    /// a fill bar, a 3-2-1 count-in before each verse and the next line shown.
    fn karaoke_guided(&mut self, ui: &Ui, area: Rect, look: &Look, scale: f32) {
        let mood = self.mood();
        let fs = self.settings.font_scale * scale;
        let h = area.height();
        let LyricsState::Ready(Lyrics::Synced(src)) = &self.lyrics else {
            let style = LyricsStyle { font_size: h * 0.075 * fs, gap: h * 0.03, center: true, anchor: 0.45, shadow: true, halo: true, karaoke: self.settings.karaoke, mood, rest: None };
            self.lyrics_area_in(ui, area, &style, look);
            return;
        };
        let lines = src.clone();
        let roman = if self.settings.romanize { self.roman.clone() } else { Vec::new() };
        let pos = self.position_ms();
        let es = crate::guide::system_is_spanish();
        let time = ui.input(|i| i.time) as f32;
        let dt = ui.input(|i| i.stable_dt).min(0.1);
        let painter = ui.painter().with_clip_rect(area.expand(60.0));
        let cx = area.center().x;

        let idx = lines.iter().rposition(|l| l.time_ms as f64 <= pos);
        let k = idx.map_or(-1.0, |i| i as f32);
        if self.kara_pos.is_nan() || (k - self.kara_pos).abs() > 3.0 {
            self.kara_pos = k;
        }
        self.kara_pos += (k - self.kara_pos) * (1.0 - (-dt * 9.0).exp());
        // New lines rise into place from where "next" was.
        let step = h * 0.24;
        let shift = (k - self.kara_pos) * step;
        let mid = area.top() + h * 0.42 + shift;
        let after = |from: usize| lines.iter().enumerate().skip(from).filter(|(_, l)| !l.text.trim().is_empty()).map(|(i, _)| i);

        // Previous line, faded, above.
        if let Some(i) = idx
            && let Some(p) = lines[..i].iter().rposition(|l| !l.text.trim().is_empty()).filter(|_| !lines[i].text.trim().is_empty())
        {
            let g = Text::new(h * 0.042 * fs * mood.scale(), mood.family()).wrap(area.width()).center().layout(&painter, mood.transform(&lines[p].text));
            draw::shadow(&painter, pos2(cx, mid - h * 0.27), &g, 0.2, look.shadow_color());
            draw::paint(&painter, pos2(cx, mid - h * 0.27), &g, look.ink(0.22));
        }

        let cur_break = idx.is_none_or(|i| lines[i].text.trim().is_empty());
        let mut next_from = idx.map_or(0, |i| i + 1);
        if cur_break {
            let next = after(next_from).next();
            let remaining = next.map(|n| lines[n].time_ms as f64 - pos).unwrap_or(f64::MAX);
            if remaining <= 3200.0 {
                let n = (remaining / 1000.0).ceil().clamp(1.0, 3.0) as i32;
                let frac = (remaining / 1000.0).fract() as f32;
                let label = Text::new(h * scale * 0.026, draw::bold()).spacing(4.0).center().layout(&painter, if es { "PREPÁRATE" } else { "GET READY" });
                draw::paint(&painter, pos2(cx, mid - h * 0.17), &label, draw::rgb(look.accent2, 0.9));
                let g = Text::new(h * scale * 0.2 * (0.9 + 0.15 * frac), draw::bold()).center().layout(&painter, n.to_string());
                let p = pos2(cx, mid - g.size().y / 2.0 + h * 0.02);
                draw::glow(&painter, p, &g, draw::rgb(look.accent, 0.25));
                draw::paint(&painter, p, &g, draw::rgb(look.accent, 0.95));
            } else {
                let pulse = 0.55 + 0.45 * (time * 2.2).sin().abs();
                let g = Text::new(h * scale * 0.09, draw::bold()).center().layout(&painter, "♪   ♪   ♪");
                draw::paint(&painter, pos2(cx, mid - g.size().y / 2.0), &g, look.ink(0.85 * pulse));
                let label = Text::new(h * scale * 0.022, draw::bold()).spacing(4.0).center().layout(&painter, "INSTRUMENTAL");
                draw::paint(&painter, pos2(cx, mid + g.size().y / 2.0 + h * 0.02), &label, draw::rgb(look.accent2, 0.8));
            }
        } else if let Some(i) = idx {
            let text = mood.transform(&lines[i].text);
            let base = h * 0.085 * fs * mood.scale();
            let family = mood.family();
            let wide = Text::new(base, family.clone()).spacing(mood.spacing()).layout(&painter, text.clone());
            let size = if wide.size().x > area.width() { (base * area.width() / wide.size().x).max(base * 0.55) } else { base };
            let g = Text::new(size, family.clone()).spacing(mood.spacing()).wrap(area.width()).center().layout(&painter, text.clone());
            let top = mid - g.size().y / 2.0;
            let start = lines[i].time_ms as f64;
            let progress = match lines.get(i + 1).map(|l| l.time_ms as f64) {
                Some(end) if end > start => ((pos - start) / (end - start).clamp(1.0, 6000.0)) as f32,
                _ => 1.0,
            }
            .clamp(0.0, 1.0);
            let kstyle = if self.settings.karaoke == KStyle::Off { KStyle::Sweep } else { self.settings.karaoke };
            karaoke::draw(
                kstyle,
                &karaoke::Line {
                    painter: &painter,
                    pos: pos2(cx, top),
                    galley: &g,
                    text: &text,
                    font: egui::FontId::new(size, family),
                    spacing: mood.spacing(),
                    wrap: area.width(),
                    center: true,
                    progress,
                    alpha: 1.0,
                    look,
                    time,
                    shadow: true,
                    halo: true,
                },
            );
            let gw = g.size().x;
            let left = cx - gw / 2.0;
            // Fill bar under the line.
            let by = top + g.size().y + h * 0.025;
            let bar = Rect::from_min_max(pos2(left, by), pos2(left + gw, by + (h * scale * 0.004).max(2.0)));
            painter.rect_filled(bar, 4.0, look.ink(0.1));
            painter.rect_filled(Rect::from_min_max(bar.min, pos2(left + gw * progress, bar.bottom())), 4.0, draw::rgb(look.accent, 0.95));
            if let Some(Some(sub)) = roman.get(i) {
                let sg = Text::new(h * scale * 0.032, draw::semibold()).wrap(area.width()).center().layout(&painter, sub.clone());
                draw::shadow(&painter, pos2(cx, bar.bottom() + h * 0.02), &sg, 0.8, look.shadow_color());
                draw::paint(&painter, pos2(cx, bar.bottom() + h * 0.02), &sg, look.ink(0.75));
            }
            next_from = i + 1;
        }

        // Up next
        let mut ny = mid + h * 0.24;
        for (n, j) in after(next_from).take(2).enumerate() {
            if n == 0 {
                let label = Text::new(h * scale * 0.019, draw::bold()).spacing(3.0).center().layout(&painter, if es { "SIGUE" } else { "NEXT" });
                draw::paint(&painter, pos2(cx, ny), &label, draw::rgb(look.accent2, 0.85));
                ny += label.size().y + h * 0.012;
            }
            let size = if n == 0 { h * 0.05 } else { h * 0.038 } * fs * mood.scale();
            let g = Text::new(size, mood.family()).spacing(mood.spacing()).wrap(area.width()).center().layout(&painter, mood.transform(&lines[j].text));
            draw::shadow(&painter, pos2(cx, ny), &g, 0.7, look.shadow_color());
            draw::paint(&painter, pos2(cx, ny), &g, look.ink(if n == 0 { 0.62 } else { 0.3 }));
            ny += g.size().y + h * 0.018;
        }
    }

    /// Top bar (song, scenes, exit) and transport; fades out when the mouse rests.
    fn stage_chrome(&mut self, ui: &mut Ui, rect: Rect, look: &Look, es: bool) {
        let ctx = ui.ctx().clone();
        let family = if self.settings.scene == Scene::Night { self.mood().family() } else { draw::semibold() };
        if ctx.input(|i| i.pointer.delta() != egui::Vec2::ZERO || i.pointer.any_pressed()) {
            self.stage_moved = Instant::now();
        }
        let idle = self.stage_moved.elapsed().as_secs_f32();
        let a = (1.0 - (idle - 2.5) / 0.4).clamp(0.0, 1.0);
        if a <= 0.0 {
            ctx.set_cursor_icon(CursorIcon::None);
            return;
        }
        let painter = ui.painter().clone();
        let ink = look.fg;
        let shade = if look.is_light() { draw::rgb(look.bg_top, 0.92 * a) } else { draw::black(0.55 * a) };
        stage::vgrad(&painter, Rect::from_min_size(rect.min, vec2(rect.width(), 84.0)), shade, Color32::TRANSPARENT);

        if rect.width() >= 500.0 {
            draw::logo_mark(&painter, Rect::from_center_size(rect.left_top() + vec2(36.0, 34.0), vec2(22.0, 22.0)), look);
            let cap = Text::new(11.0, family.clone()).spacing(1.6).layout(&painter, if es { "KARALUME  ·  TOCADISCOS" } else { "KARALUME  ·  TURNTABLE" });
            draw::paint(&painter, rect.left_top() + vec2(54.0, 34.0 - cap.size().y / 2.0), &cap, look.ink(0.7 * a));
        }

        if a < 0.6 {
            return; // Fading out: visible but not clickable.
        }
        let compact = rect.width() < 940.0;
        let narrow = rect.width() < 380.0;
        let bs = if narrow { 25.0 } else { 34.0 };
        let mut x = rect.right() - if compact { 12.0 } else { 24.0 } - bs;
        let y = 17.0 + rect.top();
        if icon_button(ui, Rect::from_min_size(pos2(x, y), vec2(bs, bs)), "stage-exit", if es { "Salir de pantalla completa (Esc)" } else { "Exit fullscreen (Esc)" }, Icon::ToPlayer, ink, a).clicked() {
            self.set_stage(&ctx, false);
            return;
        }
        if self.settings.scene == Scene::Minimalist {
            x -= bs + 3.0;
            let tip = match (es, self.settings.minimalist_dark) {
                (true, false) => "Cambiar a modo oscuro",
                (true, true) => "Cambiar a modo claro",
                (false, false) => "Switch to dark mode",
                (false, true) => "Switch to light mode",
            };
            let appearance = Rect::from_min_size(pos2(x, y), vec2(bs, bs));
            if icon_button(ui, appearance, "minimalist-appearance", tip, Icon::Opacity, ink, a).clicked() {
                self.settings.minimalist_dark = !self.settings.minimalist_dark;
                ctx.request_repaint();
            }
        }
        x -= 14.0;
        let current = [self.settings.scene];
        let scene_buttons = if compact { &current[..] } else { &Scene::ALL[..] };
        for sc in scene_buttons.iter().rev() {
            let g = Text::new(if narrow { 12.0 } else { 13.5 }, family.clone()).layout(&painter, sc.name(es));
            let pw = g.size().x + if narrow { 16.0 } else { 28.0 };
            x -= pw;
            let r = Rect::from_min_size(pos2(x, y), vec2(pw, bs));
            let tip = match (compact, es) {
                (true, true) => "Siguiente escena (V)",
                (true, false) => "Next scene (V)",
                (false, true) => "Escena (V)",
                (false, false) => "Scene (V)",
            };
            let resp = ui.interact(r, Id::unique(("scene", sc.name(false))), Sense::click()).on_hover_cursor(CursorIcon::PointingHand).on_hover_text(tip);
            let hv = ctx.animate_bool_with_time(resp.id, resp.hovered(), 0.12);
            let on = self.settings.scene == *sc;
            let (fill, text) = if on {
                (draw::rgb(look.accent, 0.95 * a), draw::rgb(if look.is_light() { [1.0; 3] } else { look.bg_bottom }, a))
            } else {
                (draw::rgb(ink, (0.08 + 0.08 * hv) * a), draw::rgb(ink, 0.85 * a))
            };
            painter.rect_filled(r, bs / 2.0, fill);
            draw::paint(&painter, r.center() - g.size() / 2.0, &g, text);
            if resp.clicked() {
                self.settings.scene = if compact { sc.next() } else { *sc };
            }
            x -= 8.0;
        }

        // Transport, in the top bar so it never covers the deck.
        x -= 10.0;
        let playing = self.clock.playing;
        let cy = y + bs / 2.0;
        for (id, tip, icon, cmd) in [
            ("st-next", "Next", Icon::Next, Command::Next),
            ("st-play", if es { "Reproducir / pausar (Espacio)" } else { "Play / pause (Space)" }, if playing { Icon::Pause } else { Icon::Play }, Command::TogglePlay),
            ("st-prev", "Previous", Icon::Prev, Command::Previous),
        ] {
            x -= bs;
            if icon_button(ui, Rect::from_center_size(pos2(x + bs / 2.0, cy), vec2(bs, bs)), id, tip, icon, ink, a).clicked() {
                self.media.send(cmd);
            }
            x -= 2.0;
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
        // The demo moves on to a "next track" a moment after it ends, to show the record swap.
        if let Some(d) = &self.demo
            && d.track.duration_ms > 0
            && d.position_now() >= d.track.duration_ms as f64
        {
            let ended = *self.demo_ended.get_or_insert_with(Instant::now);
            if ended.elapsed() > Duration::from_millis(2500) {
                let title = format!("{} ·", d.track.title);
                self.demo = Some(NowPlaying::demo(&title, &d.track.artist, d.track.duration_ms, 0.0));
                self.demo_ended = None;
            }
        }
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
            self.deck.track_changed(self.now.is_some(), self.stage);
            self.kara_pos = f32::NAN;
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
                let mini = Arc::new(stage::Mini::from_image(&art.image));
                let tex = match self.cover.take() {
                    Some(mut c) => {
                        c.tex.set(art.image, TextureOptions::LINEAR);
                        c.tex
                    }
                    None => ctx.load_texture("cover", art.image, TextureOptions::LINEAR),
                };
                self.cover = Some(Cover { id, tex, colors, mini });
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
        if ctx.input(|i| i.key_pressed(Key::F11)) {
            self.set_stage(ctx, !self.stage);
        }
        if self.stage {
            let (esc, v, space) = ctx.input(|i| (i.key_pressed(Key::Escape), i.key_pressed(Key::V), i.key_pressed(Key::Space)));
            if esc {
                self.set_stage(ctx, false);
            }
            if v {
                self.settings.scene = self.settings.scene.next();
                self.show_toast(self.settings.scene.name(crate::guide::system_is_spanish()));
            }
            if space {
                self.media.send(Command::TogglePlay);
            }
        }
        let keys = ctx.input(|i| {
            [Key::W, Key::P, Key::O, Key::OpenBracket, Key::CloseBracket, Key::Equals, Key::Minus, Key::K, Key::R, Key::T, Key::F, Key::Escape, Key::L]
                .map(|k| i.key_pressed(k))
        });
        let [w, p, o, l, r, plus, minus, k, retry, t, f, esc, roman] = keys;
        if roman {
            self.toggle_romanize();
        }
        if w && !self.stage {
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
        // A new version: ask, never install on our own.
        if self.updater.poll().is_some() {
            self.asking_update = true;
        }
        if self.stage && self.guide.is_none() {
            self.ui_stage(ui, rect);
            self.update_prompt(ui, rect);
            self.fps_readout(ui, rect);
            self.next_frame(ui.ctx(), true);
            return;
        }
        if self.guide.is_some() {
            let lava = self.lava_texture(ui.ctx(), rect.size());
            let look = self.look;
            if self.guide.as_mut().is_some_and(|g| g.ui(ui, rect, &look, lava.as_ref())) {
                self.guide = None;
                self.settings.guide_done = true;
            }
            self.next_frame(ui.ctx(), true);
            return;
        }
        let animating = match self.settings.mode {
            Mode::Player => self.ui_player(ui, rect),
            Mode::Widget => self.ui_widget(ui, rect),
        };
        self.update_prompt(ui, rect);
        let lava_visible = self.look.lava > 0.01;
        self.fps_readout(ui, rect);
        self.next_frame(ui.ctx(), animating || self.clock.playing || lava_visible);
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
    /// Color for the lines around the current one (default: the text color).
    rest: Option<[f32; 3]>,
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

#[allow(clippy::too_many_arguments)]
fn draw_lyrics(ui: &Ui, area: Rect, v: &View, style: &LyricsStyle, look: &Look, scroll: &mut f32, dt: f32, supporting_font: &egui::FontFamily) -> bool {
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
    // Pronunciation subtitles sit under their line at a smaller size.
    let sub_size = (size * 0.5).max(11.0);
    let subs: Vec<Option<Arc<egui::Galley>>> = (0..lines.len())
        .map(|i| {
            let text = v.roman.get(i)?.as_ref()?;
            let mut t = Text::new(sub_size, supporting_font.clone()).wrap(area.width());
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
            draw::paint(&painter, pos, g, draw::rgb(style.rest.unwrap_or(look.fg), alpha));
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
                        font: egui::FontId::new(sub_size, supporting_font.clone()),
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

fn local_clock_text() -> String {
    let prefs = crate::clock::prefs(crate::guide::system_is_spanish());
    let (time, period) = crate::clock::time_text(&crate::clock::now(), prefs.h24);
    if period.is_empty() { time } else { format!("{time} {period}") }
}

fn short(e: &str) -> String {
    let mut s: String = e.chars().take(80).collect();
    if e.chars().count() > 80 {
        s.push('…');
    }
    s + "  ·  press R to retry"
}
