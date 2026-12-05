//! First-run quick guide: a few cards that show how Karalume works.
//! Shown once on first launch (installed or portable) and any time with F1.
//! Spanish when Windows is in Spanish, English otherwise.

use eframe::egui::{self, pos2, vec2, CursorIcon, Id, Key, Rect, Sense, Stroke, StrokeKind, TextureHandle, Ui, ViewportCommand};

use crate::draw::{self, Icon, Text};
use crate::theme::{self, Look};

struct Page {
    title: &'static str,
    body: &'static str,
    /// (keys, what they do)
    rows: &'static [(&'static [&'static str], &'static str)],
    tip: &'static str,
}

const ES: [Page; 5] = [
    Page {
        title: "¡Bienvenido a Karalume!",
        body: "Pon una canción en cualquier app (Spotify, YouTube en el navegador, Apple Music…) y Karalume encuentra la letra sincronizada por su cuenta.",
        rows: &[],
        tip: "Sin cuentas, sin claves y nada que conectar.",
    },
    Page {
        title: "Reproductor o widget",
        body: "Usa el reproductor completo o una franja flotante translúcida con letras, canción y hora. Arrastra para moverla y usa la esquina inferior derecha para ajustar su tamaño.",
        rows: &[
            (&["W"], "Cambiar reproductor ↔ widget (o doble clic)"),
            (&["P"], "Mantener siempre encima"),
            (&["O"], "Opacidad del fondo del widget"),
            (&["F11"], "Pantalla completa con tocadiscos"),
        ],
        tip: "",
    },
    Page {
        title: "Hazlo tuyo",
        body: "El botón de paleta abre temas, fuentes y estilos karaoke. En el widget, los botones aparecen al pasar el mouse.",
        rows: &[
            (&["T"], "Siguiente tema"),
            (&["F"], "Siguiente fuente"),
            (&["K"], "Siguiente estilo karaoke"),
            (&["L"], "Subtítulos de pronunciación"),
        ],
        tip: "",
    },
    Page {
        title: "Letra a tiempo",
        body: "Si la letra va adelantada o atrasada, ajústala al momento. Todo se guarda para la próxima vez.",
        rows: &[
            (&["[", "]"], "Letra antes / después (0,25 s)"),
            (&["−", "="], "Texto más pequeño / grande"),
            (&["R"], "Buscar la letra de nuevo"),
        ],
        tip: "",
    },
    Page {
        title: "Mientras juegas",
        body: "Cuando un juego toma el mouse, los clics atraviesan Karalume y no interrumpe tu partida. Pausa el juego o abre su menú para usar el widget.",
        rows: &[(&["F1"], "Ver esta guía otra vez")],
        tip: "Consejo: pon el juego en «ventana sin bordes».",
    },
];

const EN: [Page; 5] = [
    Page {
        title: "Welcome to Karalume!",
        body: "Play a song in any app (Spotify, YouTube in your browser, Apple Music…) and Karalume finds the synced lyrics on its own.",
        rows: &[],
        tip: "No accounts, no keys, nothing to connect.",
    },
    Page {
        title: "Player or widget",
        body: "Use the full player or a translucent floating strip with lyrics, track details and the time. Drag to move it, or drag the bottom-right corner to resize.",
        rows: &[
            (&["W"], "Switch player ↔ widget (or double-click)"),
            (&["P"], "Keep always on top"),
            (&["O"], "Widget background opacity"),
            (&["F11"], "Fullscreen turntable"),
        ],
        tip: "",
    },
    Page {
        title: "Make it yours",
        body: "The palette button opens themes, fonts and karaoke styles. In the widget, the buttons show up when you hover it.",
        rows: &[
            (&["T"], "Next theme"),
            (&["F"], "Next font"),
            (&["K"], "Next karaoke style"),
            (&["L"], "Pronunciation subtitles"),
        ],
        tip: "",
    },
    Page {
        title: "Lyrics in time",
        body: "If the lyrics run early or late, fix it on the spot. Everything is saved for next time.",
        rows: &[
            (&["[", "]"], "Lyrics earlier / later (0.25 s)"),
            (&["−", "="], "Smaller / bigger text"),
            (&["R"], "Search the lyrics again"),
        ],
        tip: "",
    },
    Page {
        title: "While you play",
        body: "When a game takes the mouse, clicks pass through Karalume so it never interrupts you. Pause the game or open its menu to use the widget.",
        rows: &[(&["F1"], "See this guide again")],
        tip: "Tip: set the game to borderless window.",
    },
];

pub struct Guide {
    step: usize,
    es: bool,
}

impl Guide {
    pub fn new() -> Self {
        Self::at(0)
    }

    /// Opens on a given card (used by `--guide <n>`).
    pub fn at(step: usize) -> Self {
        Self { step: step.min(ES.len() - 1), es: system_is_spanish() }
    }

    fn pages(&self) -> &'static [Page; 5] {
        if self.es { &ES } else { &EN }
    }

    /// Draws the guide over the whole window. Returns true when it is done.
    pub fn ui(&mut self, ui: &mut Ui, rect: Rect, look: &Look, lava: Option<&TextureHandle>) -> bool {
        let ctx = ui.ctx().clone();
        let painter = ui.painter().clone();
        let last = self.pages().len() - 1;
        let (next_l, back_l, skip_l, done_l, caption) = if self.es {
            ("Siguiente", "Atrás", "Saltar", "¡A cantar!", "GUÍA RÁPIDA")
        } else {
            ("Next", "Back", "Skip", "Start singing", "QUICK GUIDE")
        };

        theme::paint_background(&painter, rect, 22.0, look, lava, 0.97);
        painter.rect_stroke(rect.shrink(0.5), 22.0, Stroke::new(1.0, look.ink(0.1)), StrokeKind::Inside);
        let bg = ui.interact(rect, Id::unique("guide-bg"), Sense::click_and_drag());
        if bg.drag_started() {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }

        let mut done = false;
        let (right, left, esc, enter) =
            ctx.input(|i| (i.key_pressed(Key::ArrowRight), i.key_pressed(Key::ArrowLeft), i.key_pressed(Key::Escape), i.key_pressed(Key::Enter)));
        if right || enter {
            if self.step == last { done = true } else { self.step += 1 }
        }
        if left && self.step > 0 {
            self.step -= 1;
        }
        if esc {
            done = true;
        }

        let inner = rect.shrink2(vec2(26.0, 22.0));
        let page = &self.pages()[self.step];

        // Header: logo + caption, Skip on the right.
        draw::logo_mark(&painter, Rect::from_center_size(pos2(inner.left() + 8.0, inner.top() + 10.0), vec2(20.0, 20.0)), look);
        let cap = Text::new(10.5, draw::semibold()).spacing(1.4).layout(&painter, format!("KARALUME  ·  {caption}"));
        draw::paint(&painter, pos2(inner.left() + 22.0, inner.top() + 10.0 - cap.size().y / 2.0), &cap, look.ink(0.6));
        if self.step < last {
            let g = Text::new(12.5, draw::semibold()).layout(&painter, skip_l);
            let r = Rect::from_min_size(pos2(inner.right() - g.size().x - 16.0, inner.top() - 2.0), g.size() + vec2(16.0, 8.0));
            if link(ui, r, "guide-skip", &g, look) {
                done = true;
            }
        }

        // Hero: the logo on the first card, an icon in an accent disc after.
        let hero_c = pos2(rect.center().x, inner.top() + 92.0);
        let t = ctx.input(|i| i.time) as f32;
        painter.circle_filled(hero_c, 46.0 + (t * 2.0).sin() * 1.5, draw::rgb(look.accent, 0.12));
        painter.circle_filled(hero_c, 36.0, draw::rgb(look.accent, 0.22));
        let icon = match self.step {
            0 => None,
            1 => Some(Icon::ToWidget),
            2 => Some(Icon::Palette),
            3 => Some(Icon::Sparkle),
            _ => Some(Icon::Play),
        };
        match icon {
            None => draw::logo_mark(&painter, Rect::from_center_size(hero_c, vec2(42.0, 42.0)), look),
            Some(i) => draw::icon(&painter, Rect::from_center_size(hero_c, vec2(30.0, 30.0)), i, draw::rgb(look.accent, 1.0)),
        }

        // Title + body
        let w = inner.width();
        let mut y = hero_c.y + 66.0;
        let tg = Text::new(25.0, draw::bold()).wrap(w).center().layout(&painter, page.title);
        draw::paint(&painter, pos2(rect.center().x, y), &tg, look.ink(0.97));
        y += tg.size().y + 10.0;
        let bg_ = Text::new(14.5, draw::semibold()).wrap(w).center().layout(&painter, page.body);
        draw::paint(&painter, pos2(rect.center().x, y), &bg_, look.ink(0.7));
        y += bg_.size().y + 18.0;

        // Shortcut rows
        if !page.rows.is_empty() {
            let row_h = 34.0;
            let boxr = Rect::from_min_size(pos2(inner.left(), y), vec2(w, row_h * page.rows.len() as f32 + 12.0));
            painter.rect_filled(boxr, 14.0, look.ink(0.06));
            let mut ry = boxr.top() + 6.0;
            // Descriptions line up just after the widest set of keys.
            let keys_w = page
                .rows
                .iter()
                .map(|(keys, _)| keys.iter().map(|k| keycap_width(&painter, k) + 5.0).sum::<f32>())
                .fold(0.0, f32::max);
            for (keys, what) in page.rows {
                let mut kx = boxr.left() + 14.0;
                for k in *keys {
                    kx += keycap(&painter, pos2(kx, ry + row_h / 2.0), k, look) + 5.0;
                }
                let dx = boxr.left() + 14.0 + keys_w + 8.0;
                let g = Text::new(13.5, draw::semibold()).truncate(boxr.right() - dx - 12.0).layout(&painter, *what);
                draw::paint(&painter, pos2(dx, ry + row_h / 2.0 - g.size().y / 2.0), &g, look.ink(0.85));
                ry += row_h;
            }
            y = boxr.bottom() + 14.0;
        }
        if !page.tip.is_empty() {
            let g = Text::new(13.0, draw::semibold()).wrap(w).center().layout(&painter, page.tip);
            draw::paint(&painter, pos2(rect.center().x, y), &g, draw::rgb(draw::mix(look.fg, look.accent, 0.6), 0.95));
        }

        // Footer: progress dots, Back, Next.
        let fy = inner.bottom() - 20.0;
        let n = self.pages().len();
        for i in 0..n {
            let x = rect.center().x + (i as f32 - (n as f32 - 1.0) / 2.0) * 14.0;
            let on = i == self.step;
            let c = if on { draw::rgb(look.accent, 1.0) } else { look.ink(0.22) };
            if on {
                painter.rect_filled(Rect::from_center_size(pos2(x, fy - 34.0), vec2(16.0, 6.0)), 3.0, c);
            } else {
                painter.circle_filled(pos2(x, fy - 34.0), 3.0, c);
            }
        }
        if self.step > 0 {
            let g = Text::new(14.0, draw::semibold()).layout(&painter, back_l);
            let r = Rect::from_min_size(pos2(inner.left(), fy - 18.0), vec2(g.size().x + 28.0, 36.0));
            if link(ui, r, "guide-back", &g, look) {
                self.step -= 1;
            }
        }
        let label = if self.step == last { done_l } else { next_l };
        let g = Text::new(14.5, draw::bold()).layout(&painter, label);
        let r = Rect::from_min_size(pos2(inner.right() - g.size().x - 40.0, fy - 19.0), vec2(g.size().x + 40.0, 38.0));
        let resp = ui.interact(r, Id::unique("guide-next"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        let hv = ctx.animate_bool_with_time(resp.id, resp.hovered(), 0.12);
        painter.rect_filled(r.expand(hv * 1.5), 19.0, draw::rgb(look.accent, 0.92 + 0.08 * hv));
        let text_c = if look.is_light() { [1.0; 3] } else { look.bg_bottom };
        draw::paint(&painter, r.center() - g.size() / 2.0, &g, draw::rgb(text_c, 1.0));
        if resp.clicked() {
            if self.step == last { done = true } else { self.step += 1 }
        }
        done
    }
}

fn keycap_width(painter: &egui::Painter, key: &str) -> f32 {
    let g = Text::new(12.5, draw::bold()).layout(painter, key.to_string());
    (g.size().x + 14.0).max(26.0)
}

fn keycap(painter: &egui::Painter, left_center: egui::Pos2, key: &str, look: &Look) -> f32 {
    let g = Text::new(12.5, draw::bold()).layout(painter, key.to_string());
    let w = keycap_width(painter, key);
    let r = Rect::from_min_size(pos2(left_center.x, left_center.y - 12.0), vec2(w, 24.0));
    painter.rect_filled(r.translate(vec2(0.0, 2.0)), 6.0, look.ink(0.08));
    painter.rect_filled(r, 6.0, look.ink(0.12));
    painter.rect_stroke(r, 6.0, Stroke::new(1.0, look.ink(0.18)), StrokeKind::Inside);
    draw::paint(painter, r.center() - g.size() / 2.0, &g, look.ink(0.95));
    w
}

fn link(ui: &mut Ui, r: Rect, id: &str, g: &std::sync::Arc<egui::Galley>, look: &Look) -> bool {
    let resp = ui.interact(r, Id::unique(id), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    let hv = ui.ctx().animate_bool_with_time(resp.id, resp.hovered(), 0.12);
    let painter = ui.painter();
    painter.rect_filled(r, r.height() / 2.0, look.ink(0.04 + 0.08 * hv));
    draw::paint(painter, r.center() - g.size() / 2.0, g, look.ink(0.65 + 0.3 * hv));
    resp.clicked()
}

#[cfg(windows)]
pub(crate) fn system_is_spanish() -> bool {
    // Primary language id 0x0A is Spanish (any region).
    unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() & 0x3FF == 0x0A }
}

#[cfg(not(windows))]
pub(crate) fn system_is_spanish() -> bool {
    std::env::var("LANG").is_ok_and(|l| l.starts_with("es"))
}
