//! The window: a pure-black control panel. Left rail for navigation, the keyboard as the
//! hero, an effect gallery to pick from and one panel to tune the current effect.
use crate::config::{Config, Effect, Lighting, EFFECTS, GROUPS, HW_MODES};
use crate::engine::{hw_mode_name, Cmd, Shared};
use crate::layout::{self, KEYS};
use eframe::egui::{
    self, text::LayoutJob, Align, Align2, Color32, CornerRadius, FontId, Layout, Margin, Rect, RichText, Sense, Stroke,
    StrokeKind, TextFormat, Vec2,
};
use std::os::windows::process::CommandExt;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

const BG: Color32 = Color32::BLACK;
const SURFACE: Color32 = Color32::from_rgb(10, 10, 12);
const RAISED: Color32 = Color32::from_rgb(20, 20, 24);
const HOVER: Color32 = Color32::from_rgb(30, 30, 36);
const BORDER: Color32 = Color32::from_rgb(34, 34, 40);
const ACCENT: Color32 = Color32::from_rgb(90, 200, 250);
const TEXT: Color32 = Color32::from_rgb(242, 243, 245);
const DIM: Color32 = Color32::from_rgb(139, 142, 152);
const GOOD: Color32 = Color32::from_rgb(70, 220, 130);
const WARN: Color32 = Color32::from_rgb(255, 170, 60);
/// Gallery group for the effects stored in the keyboard itself.
const BUILT_IN: &str = "Built in";
const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";

fn card() -> egui::Frame {
    egui::Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::same(18))
}

fn reg(args: &[&str]) -> bool {
    std::process::Command::new("reg")
        .args(args)
        .creation_flags(0x0800_0000)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn title(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).size(20.0).strong());
}

fn section(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text.to_uppercase()).size(10.5).color(DIM).strong());
}

fn hint(ui: &mut egui::Ui, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).color(DIM).size(12.5)).wrap());
}

/// An on/off switch.
fn toggle(ui: &mut egui::Ui, on: &mut bool) -> egui::Response {
    let (rect, mut resp) = ui.allocate_exact_size(Vec2::new(42.0, 24.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool(resp.id, *on);
    let bg = Color32::from_rgb(48, 48, 56).lerp_to_gamma(ACCENT, t);
    ui.painter().rect_filled(rect, CornerRadius::same(12), bg);
    let x = egui::lerp((rect.left() + 12.0)..=(rect.right() - 12.0), t);
    let knob = if *on { Color32::BLACK } else { Color32::from_rgb(200, 200, 208) };
    ui.painter().circle_filled(egui::pos2(x, rect.center().y), 8.5, knob);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A settings row: title and explanation on the left, switch on the right.
fn switch_row(ui: &mut egui::Ui, on: &mut bool, name: &str, sub: &str) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        let w = ui.available_width() - 60.0;
        ui.allocate_ui_with_layout(Vec2::new(w, 0.0), Layout::top_down(Align::LEFT), |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(RichText::new(name).size(14.5));
            if !sub.is_empty() {
                hint(ui, sub);
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            changed = toggle(ui, on).changed();
        });
    });
    ui.add_space(6.0);
    changed
}

/// Label and current value on one line, a full-width slider under it.
fn slider_block(ui: &mut egui::Ui, label: &str, value: String, slider: egui::Slider<'_>) -> bool {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(13.0));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(value).size(13.0).color(DIM));
        });
    });
    ui.spacing_mut().slider_width = ui.available_width();
    let r = ui.add(slider.show_value(false));
    ui.add_space(6.0);
    r.changed()
}

/// A two-way choice drawn as one pill.
fn segmented(ui: &mut egui::Ui, first: bool, a: &str, b: &str, width: f32) -> Option<bool> {
    let mut out = None;
    egui::Frame::new().fill(RAISED).corner_radius(CornerRadius::same(10)).inner_margin(Margin::same(3)).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            for (is_first, text) in [(true, a), (false, b)] {
                let sel = first == is_first;
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 30.0), Sense::click());
                let fill = if sel { ACCENT } else if resp.hovered() { HOVER } else { Color32::TRANSPARENT };
                ui.painter().rect_filled(rect, CornerRadius::same(8), fill);
                let col = if sel { Color32::BLACK } else { TEXT };
                ui.painter().text(rect.center(), Align2::CENTER_CENTER, text, FontId::proportional(13.5), col);
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !sel {
                    out = Some(is_first);
                }
            }
        });
    });
    out
}

/// One line of text cut off with an ellipsis.
fn one_line(ui: &egui::Ui, text: &str, size: f32, color: Color32, width: f32) -> Arc<egui::Galley> {
    let mut job = LayoutJob::single_section(text.to_owned(), TextFormat { font_id: FontId::proportional(size), color, ..Default::default() });
    job.wrap.max_width = width;
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    ui.fonts(|f| f.layout_job(job))
}

/// A gallery tile: name, one line of description, highlighted when it is the active effect.
fn tile(ui: &mut egui::Ui, size: Vec2, name: &str, desc: &str, selected: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let p = ui.painter();
    let fill = if selected {
        Color32::from_rgb(12, 30, 40)
    } else if resp.hovered() {
        HOVER
    } else {
        RAISED
    };
    p.rect_filled(rect, CornerRadius::same(10), fill);
    if selected {
        p.rect_stroke(rect, CornerRadius::same(10), Stroke::new(1.5_f32, ACCENT), StrokeKind::Inside);
    }
    let pad = 12.0;
    let w = rect.width() - pad * 2.0;
    let name_col = if selected { ACCENT } else { TEXT };
    if desc.is_empty() {
        let g = one_line(ui, name, 13.5, name_col, w);
        p.galley(egui::pos2(rect.left() + pad, rect.center().y - g.size().y * 0.5), g, name_col);
    } else {
        let g = one_line(ui, name, 13.5, name_col, w);
        p.galley(egui::pos2(rect.left() + pad, rect.top() + 9.0), g, name_col);
        let g = one_line(ui, desc, 11.5, DIM, w);
        p.galley(egui::pos2(rect.left() + pad, rect.top() + 30.0), g, DIM);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

#[derive(PartialEq, Clone, Copy)]
enum Page {
    Lighting,
    Profiles,
    Shortcuts,
    Settings,
}

pub struct App {
    shared: Arc<Shared>,
    page: Page,
    search: String,
    /// Gallery filter: None shows every group.
    group: Option<&'static str>,
    paint_color: [u8; 3],
    profile_name: String,
    hw_dirty: Option<Instant>,
    save_dirty: Option<Instant>,
    autostart: bool,
    note: Option<(String, Instant)>,
    logo: egui::TextureHandle,
    /// Started at login: where the window belongs, and frames drawn while parked off-screen.
    parked: Option<((i32, i32), u32)>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, shared: Arc<Shared>, minimized: bool) -> App {
        crate::backdrop::apply(cc);
        let parked = minimized.then(|| (crate::osd::park_main(), 0u32));
        let mut v = egui::Visuals::dark();
        v.panel_fill = BG;
        v.window_fill = SURFACE;
        v.window_stroke = Stroke::new(1.0_f32, BORDER);
        v.override_text_color = Some(TEXT);
        v.selection.bg_fill = ACCENT;
        v.selection.stroke = Stroke::new(1.0_f32, Color32::BLACK);
        v.slider_trailing_fill = true;
        v.extreme_bg_color = RAISED;
        let r = CornerRadius::same(8);
        for w in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
            w.corner_radius = r;
            w.bg_stroke = Stroke::NONE;
        }
        v.widgets.inactive.bg_fill = Color32::from_rgb(44, 44, 52);
        v.widgets.inactive.weak_bg_fill = RAISED;
        v.widgets.hovered.bg_fill = Color32::from_rgb(70, 70, 80);
        v.widgets.hovered.weak_bg_fill = HOVER;
        v.widgets.active.bg_fill = ACCENT;
        v.widgets.active.weak_bg_fill = HOVER;
        v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT);
        v.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT);
        cc.egui_ctx.set_visuals(v);
        cc.egui_ctx.style_mut(|s| {
            s.spacing.item_spacing = Vec2::new(10.0, 8.0);
            s.spacing.button_padding = Vec2::new(14.0, 7.0);
            s.spacing.interact_size.y = 28.0;
            s.spacing.scroll.bar_width = 6.0;
            for (_, f) in s.text_styles.iter_mut() {
                f.size = (f.size * 1.08).round();
            }
        });
        App {
            shared,
            // RONIN_PAGE opens a given page first (used for screenshots).
            page: match std::env::var("RONIN_PAGE").as_deref() {
                Ok("profiles") => Page::Profiles,
                Ok("shortcuts") => Page::Shortcuts,
                Ok("settings") => Page::Settings,
                _ => Page::Lighting,
            },
            search: String::new(),
            group: None,
            paint_color: [0, 200, 255],
            profile_name: String::new(),
            hw_dirty: None,
            save_dirty: None,
            autostart: reg(&["query", RUN_KEY, "/v", "RoninRGB"]),
            note: None,
            logo: {
                let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/logo.png")).expect("logo");
                let img = egui::ColorImage::from_rgba_unmultiplied([icon.width as usize, icon.height as usize], &icon.rgba);
                cc.egui_ctx.load_texture("logo", img, egui::TextureOptions::LINEAR)
            },
            parked,
        }
    }

    // ------------------------------------------------------------------ left rail

    fn rail(&mut self, ui: &mut egui::Ui, cfg: &mut Config) {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            ui.add(egui::Image::new(&self.logo).fit_to_exact_size(egui::vec2(30.0, 30.0)));
            ui.add_space(3.0);
            ui.label(RichText::new("RONIN").size(21.0).strong());
            ui.label(RichText::new("RGB").size(21.0).strong().color(ACCENT));
        });
        ui.add_space(22.0);
        for (p, name) in [(Page::Lighting, "Lighting"), (Page::Profiles, "Profiles"), (Page::Shortcuts, "Shortcuts"), (Page::Settings, "Settings")] {
            let sel = self.page == p;
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 40.0), Sense::click());
            let fill = if sel { RAISED } else if resp.hovered() { SURFACE } else { Color32::TRANSPARENT };
            ui.painter().rect_filled(rect, CornerRadius::same(10), fill);
            if sel {
                let bar = Rect::from_min_size(egui::pos2(rect.left(), rect.top() + 10.0), Vec2::new(3.0, 20.0));
                ui.painter().rect_filled(bar, CornerRadius::same(2), ACCENT);
            }
            let col = if sel { TEXT } else { DIM };
            ui.painter().text(egui::pos2(rect.left() + 16.0, rect.center().y), Align2::LEFT_CENTER, name, FontId::proportional(14.5), col);
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                self.page = p;
            }
        }

        // Status and the master switch live at the bottom, always in view.
        let st = self.shared.status.lock().unwrap().clone();
        let sub = if !st.connected {
            st.text.clone()
        } else if cfg.cur.software {
            format!("{:.0} updates a second", st.pps)
        } else {
            "Effect runs inside the keyboard".to_string()
        };
        let foot = if st.connected { 122.0 } else { 150.0 };
        ui.add_space((ui.available_height() - foot).max(8.0));
        ui.horizontal(|ui| {
            ui.add_space(4.0);
            ui.label(RichText::new("Lights").size(14.5));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if toggle(ui, &mut cfg.enabled).on_hover_text("Ctrl + Alt + L").changed() {
                    self.shared.hw_gen.fetch_add(1, Ordering::Relaxed);
                }
            });
        });
        ui.add_space(4.0);
        egui::Frame::new().fill(SURFACE).stroke(Stroke::new(1.0_f32, BORDER)).corner_radius(CornerRadius::same(12)).inner_margin(Margin::same(12)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 4.0;
            let c = if st.connected { GOOD } else { WARN };
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                ui.painter().circle_filled(r.center(), 4.0, c);
                ui.label(RichText::new(if st.connected { "Connected" } else { "Not connected" }).size(13.5).color(c));
            });
            hint(ui, &sub);
        });
    }

    // ------------------------------------------------------------------ lighting page

    fn top_bar(&mut self, ui: &mut egui::Ui, cfg: &mut Config) {
        ui.horizontal(|ui| {
            title(ui, "Lighting");
            ui.add_space(8.0);
            let (text, col) = if cfg.cur.software { ("LIVE FROM THIS APP", ACCENT) } else { ("SAVED IN THE KEYBOARD", GOOD) };
            egui::Frame::new()
                .fill(Color32::from_rgb(col.r() / 6, col.g() / 6, col.b() / 6))
                .corner_radius(CornerRadius::same(9))
                .inner_margin(Margin::symmetric(9, 3))
                .show(ui, |ui| ui.label(RichText::new(text).size(10.5).strong().color(col)))
                .response
                .on_hover_text(if cfg.cur.software {
                    "This effect is drawn by the app, so it runs while the app is open (minimised is fine)."
                } else {
                    "This effect runs inside the keyboard: perfectly smooth, and it keeps going with the app closed."
                });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().slider_width = 170.0;
                if cfg.cur.software {
                    let mut pct = cfg.cur.brightness * 100.0;
                    ui.add_sized([42.0, 20.0], egui::Label::new(RichText::new(format!("{pct:.0}%")).color(DIM)));
                    if ui.add(egui::Slider::new(&mut pct, 0.0..=100.0).show_value(false)).changed() {
                        cfg.cur.brightness = pct / 100.0;
                    }
                } else {
                    ui.add_sized([42.0, 20.0], egui::Label::new(RichText::new(format!("{}%", cfg.cur.hw.brightness as u32 * 25)).color(DIM)));
                    ui.add(egui::Slider::new(&mut cfg.cur.hw.brightness, 0..=4).show_value(false));
                }
                ui.label(RichText::new("Brightness").color(DIM));
            });
        });
    }

    fn keyboard(&mut self, ui: &mut egui::Ui, cfg: &mut Config) {
        let preview = self.shared.preview.lock().unwrap().clone();
        let pad = 6.0;
        let avail = ui.available_width().min(780.0);
        let scale = (avail - pad * 2.0) / layout::WIDTH;
        let size = Vec2::new(avail, layout::HEIGHT * scale + pad * 2.0);
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let p = ui.painter_at(rect.expand(10.0));
        let painting = cfg.cur.software && cfg.cur.effect == Effect::Paint;
        let pointer = if painting { resp.interact_pointer_pos() } else { None };
        let erase = ui.input(|i| i.pointer.secondary_down());
        for (i, k) in KEYS.iter().enumerate() {
            let min = rect.min + Vec2::new(pad + (k.x - layout::MIN_X) * scale, pad + (k.y - layout::MIN_Y) * scale);
            let r = Rect::from_min_size(min, Vec2::new(k.w * scale, k.h * scale)).shrink(1.5);
            if let Some(pos) = pointer {
                if r.expand(2.0).contains(pos) {
                    cfg.cur.paint[i] = if erase { [0, 0, 0] } else { self.paint_color };
                }
            }
            let c = preview.get(i).copied().unwrap_or([0, 0, 0]);
            let lit = *c.iter().max().unwrap() as f32 / 255.0;
            if lit > 0.04 {
                p.rect_filled(r.expand(4.0), CornerRadius::same(9), Color32::from_rgba_unmultiplied(c[0], c[1], c[2], (60.0 * lit) as u8));
            }
            p.rect_filled(r, CornerRadius::same(6), Color32::from_rgb(18, 18, 22));
            p.rect_filled(r, CornerRadius::same(6), Color32::from_rgb(c[0], c[1], c[2]).gamma_multiply(lit.sqrt()));
            if lit < 0.2 {
                p.rect_stroke(r, CornerRadius::same(6), Stroke::new(1.0_f32, BORDER), StrokeKind::Inside);
            }
            let lum = 0.3 * c[0] as f32 + 0.59 * c[1] as f32 + 0.11 * c[2] as f32;
            let tc = if lum > 140.0 { Color32::from_rgb(8, 8, 10) } else { Color32::from_rgb(190, 192, 200) };
            let fit = k.w * scale * 1.55 / k.label.chars().count().max(1) as f32;
            let fs = (k.h * scale * 0.34).min(fit).clamp(6.0, 14.0);
            p.text(r.center(), Align2::CENTER_CENTER, k.label, FontId::proportional(fs), tc);
        }
        if painting {
            resp.on_hover_cursor(egui::CursorIcon::Crosshair);
        }
    }

    fn gallery(&mut self, ui: &mut egui::Ui, cfg: &mut Config) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Effects").size(16.0).strong());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("Search").desired_width(150.0).margin(Margin::symmetric(10, 6)));
            });
        });
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
            ui.spacing_mut().button_padding = Vec2::new(12.0, 5.0);
            if ui.selectable_label(self.group.is_none(), "All").clicked() {
                self.group = None;
            }
            for g in std::iter::once(&BUILT_IN).chain(GROUPS.iter()) {
                if ui.selectable_label(self.group == Some(*g), *g).clicked() {
                    self.group = Some(*g);
                }
            }
        });
        ui.add_space(2.0);
        let q = self.search.trim().to_lowercase();
        let show = |g: &str, group: Option<&str>| group.is_none() || group == Some(g);
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let gap = 8.0;
            let cols = ((ui.available_width() + gap) / 190.0).floor().clamp(2.0, 4.0);
            let w = ((ui.available_width() - 8.0 - gap * (cols - 1.0)) / cols).floor();
            ui.spacing_mut().item_spacing = Vec2::splat(gap);
            let mut any = false;

            // Effects the keyboard runs by itself.
            let built: Vec<_> = HW_MODES.iter().filter(|m| q.is_empty() || m.1.to_lowercase().contains(&q)).collect();
            if show(BUILT_IN, self.group) && !built.is_empty() {
                any = true;
                ui.add_space(2.0);
                section(ui, "Built in  -  smooth, keeps running with the app closed");
                ui.horizontal_wrapped(|ui| {
                    for (m, name) in built {
                        let sel = !cfg.cur.software && cfg.cur.hw.mode == *m;
                        if tile(ui, Vec2::new(w, 42.0), name, "", sel).clicked() {
                            cfg.cur.software = false;
                            cfg.cur.hw.mode = *m;
                        }
                    }
                });
            }

            // Effects this app draws live.
            for g in GROUPS.iter().filter(|g| show(g, self.group)) {
                let items: Vec<_> = EFFECTS
                    .iter()
                    .filter(|e| e.group == *g && (q.is_empty() || e.name.to_lowercase().contains(&q) || e.desc.to_lowercase().contains(&q)))
                    .collect();
                if items.is_empty() {
                    continue;
                }
                any = true;
                ui.add_space(2.0);
                section(ui, &format!("{g}  -  live from this app"));
                ui.horizontal_wrapped(|ui| {
                    for e in items {
                        let sel = cfg.cur.software && cfg.cur.effect == e.effect;
                        if tile(ui, Vec2::new(w, 56.0), e.name, e.desc, sel).on_hover_text(e.desc).clicked() {
                            cfg.cur.software = true;
                            cfg.cur.effect = e.effect;
                        }
                    }
                });
            }
            if !any {
                ui.add_space(10.0);
                hint(ui, "No effect matches that search.");
            }
        });
    }

    fn music_meter(&self, ui: &mut egui::Ui) {
        let a = crate::audio::snapshot();
        let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 40.0), Sense::hover());
        ui.painter().rect_filled(r, CornerRadius::same(8), RAISED);
        let inner = r.shrink(6.0);
        let w = inner.width() / crate::audio::BANDS as f32;
        for (i, v) in a.bands.iter().enumerate() {
            let h = (v * inner.height()).max(2.0);
            let bar = Rect::from_min_max(
                egui::pos2(inner.min.x + i as f32 * w + 1.5, inner.max.y - h),
                egui::pos2(inner.min.x + (i + 1) as f32 * w - 1.5, inner.max.y),
            );
            ui.painter().rect_filled(bar, CornerRadius::same(2), ACCENT.gamma_multiply(0.45 + 0.55 * v));
        }
        let msg = if let Some(e) = crate::audio::error() {
            format!("Can't hear the PC's audio: {e}")
        } else if !a.playing {
            "Play something - this follows whatever your PC is playing.".to_string()
        } else if a.bpm > 0.0 {
            format!("Tempo: {:.0} BPM", a.bpm)
        } else {
            "Listening for the beat...".to_string()
        };
        hint(ui, &msg);
        ui.add_space(4.0);
    }

    fn tune(&mut self, ui: &mut egui::Ui, cfg: &mut Config) {
        if cfg.cur.software {
            let info = EFFECTS.iter().find(|e| e.effect == cfg.cur.effect).unwrap();
            ui.horizontal(|ui| {
                ui.label(RichText::new(info.name).size(16.0).strong());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.small_button("Reset").on_hover_text("Back to the default look").clicked() {
                        let d = Lighting::default();
                        let l = &mut cfg.cur;
                        (l.speed, l.scale, l.angle, l.rainbow, l.c0, l.c1, l.bg) = (d.speed, d.scale, d.angle, d.rainbow, d.c0, d.c1, d.bg);
                    }
                });
            });
            hint(ui, info.desc);
            ui.add_space(8.0);
            if info.group == "Music" {
                self.music_meter(ui);
            }
            let l = &mut cfg.cur;
            if l.effect == Effect::Paint {
                hint(ui, "Drag across the keys above to colour them. Right-drag erases.");
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label("Brush");
                    ui.color_edit_button_srgb(&mut self.paint_color);
                });
                ui.horizontal(|ui| {
                    if ui.button("Fill all").clicked() {
                        l.paint.iter_mut().for_each(|c| *c = self.paint_color);
                    }
                    if ui.button("Clear").clicked() {
                        l.paint.iter_mut().for_each(|c| *c = [0, 0, 0]);
                    }
                });
                ui.add_space(6.0);
                let save = egui::Button::new(RichText::new("Save into keyboard").color(Color32::BLACK)).fill(ACCENT);
                if ui.add_sized([ui.available_width(), 34.0], save).on_hover_text("Keeps this layout lit with the app closed").clicked() {
                    self.shared.cmds.lock().unwrap().push(Cmd::SaveCustom(l.paint.clone()));
                    l.hw.mode = crate::proto::MODE_CUSTOM;
                    l.software = false;
                }
                return;
            }
            if !matches!(l.effect, Effect::CpuMeter) {
                let v = format!("{:.1}x", l.speed);
                slider_block(ui, "Speed", v, egui::Slider::new(&mut l.speed, 0.1..=3.0));
                let v = format!("{:.1}x", l.scale);
                slider_block(ui, "Size", v, egui::Slider::new(&mut l.scale, 0.3..=3.0));
            }
            if l.effect == Effect::RainbowWave {
                let v = format!("{:.0}°", l.angle);
                slider_block(ui, "Direction", v, egui::Slider::new(&mut l.angle, 0.0..=360.0));
            }
            if info.palette {
                ui.label(RichText::new("Colours").size(13.0));
                let w = (ui.available_width() - 12.0) / 2.0;
                if let Some(r) = segmented(ui, l.rainbow, "Rainbow", "My colours", w) {
                    l.rainbow = r;
                }
                if !l.rainbow {
                    ui.horizontal(|ui| {
                        ui.color_edit_button_srgb(&mut l.c0);
                        ui.color_edit_button_srgb(&mut l.c1);
                        ui.label(RichText::new("Click a swatch to change it").color(DIM).size(12.0));
                    });
                }
                ui.add_space(6.0);
            }
            if !matches!(l.effect, Effect::RainbowWave | Effect::Spiral | Effect::Plasma | Effect::Fire | Effect::Ocean
                | Effect::ColorCycle | Effect::Heatmap | Effect::CpuMeter)
            {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Background").size(13.0));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.color_edit_button_srgb(&mut l.bg).on_hover_text("Colour of the keys the effect isn't lighting");
                    });
                });
            }
        } else {
            let h = &mut cfg.cur.hw;
            ui.label(RichText::new(hw_mode_name(h.mode)).size(16.0).strong());
            hint(ui, "Runs inside the keyboard, so it is perfectly smooth and keeps going with the app closed.");
            ui.add_space(8.0);
            let v = ["Slowest", "Slow", "Medium", "Fast", "Fastest"][h.speed.min(4) as usize].to_string();
            slider_block(ui, "Speed", v, egui::Slider::new(&mut h.speed, 0..=4));
            ui.label(RichText::new("Colour").size(13.0));
            let w = (ui.available_width() - 12.0) / 2.0;
            if let Some(r) = segmented(ui, h.random, "Rainbow", "One colour", w) {
                h.random = r;
            }
            if !h.random {
                ui.horizontal(|ui| {
                    ui.color_edit_button_srgb(&mut h.color);
                    ui.label(RichText::new("Click the swatch to change it").color(DIM).size(12.0));
                });
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Reverse direction").size(13.0));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| toggle(ui, &mut h.reverse));
            });
        }
    }

    fn lighting(&mut self, ui: &mut egui::Ui, cfg: &mut Config) {
        self.top_bar(ui, cfg);
        ui.add_space(4.0);
        card().inner_margin(Margin::same(12)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.with_layout(Layout::top_down(Align::Center), |ui| self.keyboard(ui, cfg));
        });
        ui.add_space(4.0);
        let h = ui.available_height();
        ui.horizontal_top(|ui| {
            let side = 300.0;
            let main_w = ui.available_width() - side - 12.0;
            ui.allocate_ui_with_layout(Vec2::new(main_w, h), Layout::top_down(Align::LEFT), |ui| {
                card().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.set_height(h - 38.0);
                    self.gallery(ui, cfg);
                });
            });
            ui.allocate_ui_with_layout(Vec2::new(side, h), Layout::top_down(Align::LEFT), |ui| {
                card().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.set_height(h - 38.0);
                    egui::ScrollArea::vertical().id_salt("tune").auto_shrink([false, false]).show(ui, |ui| self.tune(ui, cfg));
                });
            });
        });
    }

    // ------------------------------------------------------------------ other pages

    fn profiles(&mut self, ui: &mut egui::Ui, cfg: &mut Config) {
        title(ui, "Profiles");
        hint(ui, "A profile remembers an effect with all its settings. Click one to switch to it, or press Ctrl + Alt + P to step through them.");
        ui.add_space(8.0);
        card().show(ui, |ui| {
            ui.set_width(ui.available_width().min(640.0));
            let mut load = None;
            let mut delete = None;
            for (name, p) in cfg.profiles.iter() {
                let active = *p == cfg.cur;
                let what = if p.software {
                    EFFECTS.iter().find(|e| e.effect == p.effect).map(|e| e.name).unwrap_or("").to_string()
                } else {
                    format!("Keyboard memory - {}", hw_mode_name(p.hw.mode))
                };
                ui.horizontal(|ui| {
                    let w = ui.available_width() - 90.0;
                    if tile(ui, Vec2::new(w, 52.0), name, &what, active).clicked() {
                        load = Some(name.clone());
                    }
                    if ui.button("Delete").clicked() {
                        delete = Some(name.clone());
                    }
                });
            }
            if cfg.profiles.is_empty() {
                hint(ui, "No profiles yet. Set up a look you like on the Lighting page, then save it here.");
            }
            if let Some(n) = load {
                cfg.cur = cfg.profiles[&n].clone();
                self.shared.hw_gen.fetch_add(1, Ordering::Relaxed);
                self.note = Some((format!("Profile: {n}"), Instant::now()));
            }
            if let Some(n) = delete {
                cfg.profiles.remove(&n);
            }
            ui.add_space(10.0);
            section(ui, "Save the current look");
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.profile_name).hint_text("Profile name").desired_width(260.0).margin(Margin::symmetric(10, 7)));
                let name = self.profile_name.trim().to_string();
                let b = egui::Button::new(RichText::new("Save").color(Color32::BLACK)).fill(ACCENT);
                if ui.add_enabled(!name.is_empty(), b).clicked() {
                    cfg.profiles.insert(name.clone(), cfg.cur.clone());
                    self.profile_name.clear();
                    self.note = Some((format!("Saved profile: {name}"), Instant::now()));
                }
            });
        });
    }

    fn shortcuts(&mut self, ui: &mut egui::Ui, cfg: &mut Config) {
        title(ui, "Shortcuts");
        hint(ui, "Use the keyboard's own Fn keys - they control whatever effect is running, built in or live.");
        ui.add_space(8.0);
        let row = |ui: &mut egui::Ui, what: &str, keys: &str, on: bool| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(what).color(if on { TEXT } else { DIM }));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    egui::Frame::new().fill(RAISED).corner_radius(CornerRadius::same(6)).inner_margin(Margin::symmetric(9, 4)).show(ui, |ui| {
                        ui.label(RichText::new(keys).size(12.5).color(if on { TEXT } else { DIM }));
                    });
                });
            });
        };
        card().show(ui, |ui| {
            ui.set_width(ui.available_width().min(640.0));
            section(ui, "On the keyboard");
            ui.add_space(2.0);
            row(ui, "Next built-in effect", "Fn + \\", true);
            row(ui, "Brighter / dimmer", "Fn + Up / Down", true);
            row(ui, "Faster / slower", "Fn + Right / Left", true);
            ui.add_space(4.0);
            hint(ui, "Windows can't see the Fn key, so the app notices these by watching the keyboard - allow up to a second for it to react.");
        });
        ui.add_space(6.0);
        card().show(ui, |ui| {
            ui.set_width(ui.available_width().min(640.0));
            switch_row(ui, &mut cfg.hotkeys, "Extra shortcuts from any keyboard", "Work everywhere, even while this window is minimised.");
            for (_, _, keys, what) in crate::osd::HOTKEYS {
                row(ui, what, keys, cfg.hotkeys);
            }
        });
    }

    fn settings(&mut self, ui: &mut egui::Ui, cfg: &mut Config) {
        title(ui, "Settings");
        ui.add_space(8.0);
        card().show(ui, |ui| {
            ui.set_width(ui.available_width().min(640.0));
            let awake = self.shared.status.lock().unwrap().awake_secs;
            let sub = if cfg.keep_awake && awake > 0 {
                format!("Keeps talking to the keyboard so it doesn't doze off while this app runs. Awake for {} min {} s. Uses more battery.", awake / 60, awake % 60)
            } else {
                "Keeps talking to the keyboard so it doesn't doze off while this app runs. Uses more battery.".to_string()
            };
            switch_row(ui, &mut cfg.keep_awake, "Keep the keyboard awake", &sub);
            if switch_row(ui, &mut self.autostart, "Start with Windows", "Opens minimised when you sign in.") {
                let ok = if self.autostart {
                    std::env::current_exe().ok().is_some_and(|exe| {
                        let cmd = format!("\"{}\" --minimized", exe.display());
                        reg(&["add", RUN_KEY, "/v", "RoninRGB", "/t", "REG_SZ", "/d", &cmd, "/f"])
                    })
                } else {
                    reg(&["delete", RUN_KEY, "/v", "RoninRGB", "/f"])
                };
                if !ok {
                    self.autostart = !self.autostart;
                    self.note = Some(("Couldn't change the startup setting".into(), Instant::now()));
                }
            }
            let mut fps = cfg.fps;
            if slider_block(ui, "Effect smoothness", format!("{fps} frames a second"), egui::Slider::new(&mut fps, 10..=120)) {
                cfg.fps = fps;
            }
            hint(ui, "Over the wireless dongle the whole keyboard refreshes about 5 times a second, so slow, flowing effects look best. When the app closes, the keyboard returns to its own stored effect.");
        });
    }
}

impl eframe::App for App {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 1.0]
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if let Some((at, frames)) = self.parked.as_mut() {
            *frames += 1;
            if *frames > 3 {
                crate::osd::unpark_main(*at);
                self.parked = None;
            }
        }
        // Minimising goes to the tray as well, leaving no taskbar button.
        if ctx.input(|i| i.viewport().minimized) == Some(true) {
            crate::osd::hide_main();
        }
        // The close button sends the app to the tray; Quit lives in the tray menu.
        if ctx.input(|i| i.viewport().close_requested()) && !crate::osd::QUITTING.load(Ordering::Relaxed) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            crate::osd::hide_main();
        }
        ctx.request_repaint_after(Duration::from_millis(33));

        let before = self.shared.cfg.lock().unwrap().clone();
        let mut cfg = before.clone();
        if let Some(n) = self.shared.status.lock().unwrap().note.take() {
            self.note = Some((n, Instant::now()));
        }

        egui::SidePanel::left("rail")
            .exact_width(196.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(BG).inner_margin(Margin { left: 16, right: 8, top: 16, bottom: 16 }))
            .show(ctx, |ui| self.rail(ui, &mut cfg));

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG).inner_margin(Margin { left: 10, right: 18, top: 16, bottom: 16 }))
            .show(ctx, |ui| match self.page {
                Page::Lighting => self.lighting(ui, &mut cfg),
                Page::Profiles => self.profiles(ui, &mut cfg),
                Page::Shortcuts => self.shortcuts(ui, &mut cfg),
                Page::Settings => self.settings(ui, &mut cfg),
            });

        // In-window confirmation note.
        if let Some((text, at)) = &self.note {
            let age = at.elapsed().as_secs_f32();
            if age < 2.6 {
                let alpha = ((2.6 - age) / 0.4).clamp(0.0, 1.0);
                egui::Area::new(egui::Id::new("toast"))
                    .anchor(Align2::CENTER_BOTTOM, [0.0, -28.0])
                    .order(egui::Order::Foreground)
                    .interactable(false)
                    .show(ctx, |ui| {
                        ui.set_opacity(alpha);
                        egui::Frame::new()
                            .fill(RAISED)
                            .stroke(Stroke::new(1.0_f32, ACCENT))
                            .corner_radius(CornerRadius::same(12))
                            .inner_margin(Margin::symmetric(18, 10))
                            .show(ui, |ui| ui.label(RichText::new(text).size(14.0)));
                    });
            } else {
                self.note = None;
            }
        }

        if cfg != before {
            let hw_edit = cfg.cur.hw != before.cur.hw || cfg.cur.software != before.cur.software;
            let mut live = self.shared.cfg.lock().unwrap();
            // Keep anything the engine or a shortcut changed while this frame was drawn.
            if *live != before {
                if cfg.cur.hw == before.cur.hw {
                    cfg.cur.hw = live.cur.hw.clone();
                }
                if cfg.cur.software == before.cur.software {
                    cfg.cur.software = live.cur.software;
                }
                if cfg.cur.effect == before.cur.effect {
                    cfg.cur.effect = live.cur.effect;
                }
                if cfg.cur.brightness == before.cur.brightness {
                    cfg.cur.brightness = live.cur.brightness;
                }
                if cfg.enabled == before.enabled {
                    cfg.enabled = live.enabled;
                }
            }
            *live = cfg;
            drop(live);
            if hw_edit {
                self.shared.hw_pending.store(true, Ordering::Relaxed);
                self.hw_dirty = Some(Instant::now());
            }
            self.save_dirty = Some(Instant::now());
        }
        // Writing to the keyboard's memory is debounced so dragging a slider is one write.
        if self.hw_dirty.is_some_and(|t| t.elapsed() > Duration::from_millis(450)) {
            self.hw_dirty = None;
            self.shared.hw_gen.fetch_add(1, Ordering::Relaxed);
        }
        if self.save_dirty.is_some_and(|t| t.elapsed() > Duration::from_millis(800)) {
            self.save_dirty = None;
            self.shared.cfg.lock().unwrap().save();
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.shared.cfg.lock().unwrap().save();
        self.shared.quit.store(true, Ordering::Relaxed);
        let t = Instant::now();
        while !self.shared.done.load(Ordering::Relaxed) && t.elapsed() < Duration::from_millis(2500) {
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}
