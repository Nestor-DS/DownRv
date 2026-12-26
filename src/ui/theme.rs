use eframe::egui::{
    self, Align, Color32, FontId, Id, Layout, Margin, Pos2, Rect, Response, RichText, Rounding,
    Sense, Stroke, Vec2, Widget,
};
use crate::queue::TaskStatus;
use std::sync::atomic::{AtomicU8, Ordering};
use crate::config::ThemeMode;
#[derive(Clone, Copy)]
pub struct Palette {
    pub bg_window: Color32,
    pub bg_group: Color32,
    pub bg_elevated: Color32,
    pub bg_hover: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub hairline: Color32,
    pub blue: Color32,
    pub blue_hover: Color32,
    pub green: Color32,
    pub red: Color32,
    pub orange: Color32,
}
const DARK: Palette = Palette {
    bg_window: Color32::from_rgb(0x1C, 0x1C, 0x1E),
    bg_group: Color32::from_rgb(0x2C, 0x2C, 0x2E),
    bg_elevated: Color32::from_rgb(0x3A, 0x3A, 0x3C),
    bg_hover: Color32::from_rgb(0x48, 0x48, 0x4A),
    text_primary: Color32::from_rgb(0xF5, 0xF5, 0xF7),
    text_secondary: Color32::from_rgb(0x98, 0x98, 0x9D),
    hairline: Color32::from_rgb(56, 56, 58),
    blue: Color32::from_rgb(0x0A, 0x84, 0xFF),
    blue_hover: Color32::from_rgb(0x40, 0x9C, 0xFF),
    green: Color32::from_rgb(0x30, 0xD1, 0x58),
    red: Color32::from_rgb(0xFF, 0x45, 0x3A),
    orange: Color32::from_rgb(0xFF, 0x9F, 0x0A),
};
const LIGHT: Palette = Palette {
    bg_window: Color32::from_rgb(0xF2, 0xF2, 0xF7),
    bg_group: Color32::from_rgb(0xFF, 0xFF, 0xFF),
    bg_elevated: Color32::from_rgb(0xE5, 0xE5, 0xEA),
    bg_hover: Color32::from_rgb(0xD1, 0xD1, 0xD6),
    text_primary: Color32::from_rgb(0x1C, 0x1C, 0x1E),
    text_secondary: Color32::from_rgb(0x6E, 0x6E, 0x73),
    hairline: Color32::from_rgb(210, 210, 215),
    blue: Color32::from_rgb(0x00, 0x7A, 0xFF),
    blue_hover: Color32::from_rgb(0x33, 0x95, 0xFF),
    green: Color32::from_rgb(0x34, 0xC7, 0x59),
    red: Color32::from_rgb(0xFF, 0x3B, 0x30),
    orange: Color32::from_rgb(0xFF, 0x95, 0x00),
};
static THEME_MODE: AtomicU8 = AtomicU8::new(0);
pub fn set_theme_mode(mode: ThemeMode) {
    let resolved = match mode.resolved() {
        crate::config::ResolvedTheme::Dark => 0,
        crate::config::ResolvedTheme::Light => 1,
    };
    THEME_MODE.store(resolved, Ordering::Relaxed);
}
pub fn is_dark() -> bool {
    THEME_MODE.load(Ordering::Relaxed) == 0
}
pub fn palette() -> Palette {
    match THEME_MODE.load(Ordering::Relaxed) { 1 => LIGHT, _ => DARK }
}
#[allow(non_snake_case)] pub fn bg_window() -> Color32 { palette().bg_window }
#[allow(non_snake_case)] pub fn bg_group() -> Color32 { palette().bg_group }
#[allow(non_snake_case)] pub fn bg_elevated() -> Color32 { palette().bg_elevated }
#[allow(non_snake_case, dead_code)] pub fn bg_hover() -> Color32 { palette().bg_hover }
#[allow(non_snake_case)] pub fn text_primary() -> Color32 { palette().text_primary }
#[allow(non_snake_case)] pub fn text_secondary() -> Color32 { palette().text_secondary }
#[allow(non_snake_case)] pub fn hairline_color() -> Color32 { palette().hairline }
#[allow(non_snake_case)] pub fn accent() -> Color32 { palette().blue }
#[allow(non_snake_case)] pub fn accent_hover() -> Color32 { palette().blue_hover }
#[allow(non_snake_case)] pub fn color_ok() -> Color32 { palette().green }
#[allow(non_snake_case)] pub fn color_err() -> Color32 { palette().red }
#[allow(non_snake_case)] pub fn color_warn() -> Color32 { palette().orange }
pub fn aplicar_tema(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(10.0, 10.0);
    style.spacing.button_padding = egui::vec2(12.0, 6.0);
    style.spacing.window_margin = Margin::same(16.0);
    style.spacing.interact_size = egui::vec2(42.0, 28.0);
    let control_radius = Rounding::same(6.0);
    let card_radius = Rounding::same(10.0);
    let p = palette();
    let hairline = Stroke::new(0.75_f32, p.hairline);
    let mut visuals = if is_dark() {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    visuals.panel_fill = p.bg_window;
    visuals.window_fill = p.bg_group;
    visuals.window_stroke = hairline;
    visuals.window_rounding = card_radius;
    visuals.menu_rounding = card_radius;
    visuals.extreme_bg_color = p.bg_elevated;
    visuals.faint_bg_color = p.bg_elevated;
    visuals.override_text_color = Some(p.text_primary);
    visuals.widgets.noninteractive.bg_fill = p.bg_group;
    visuals.widgets.noninteractive.weak_bg_fill = p.bg_group;
    visuals.widgets.noninteractive.bg_stroke = hairline;
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text_secondary);
    visuals.widgets.noninteractive.rounding = control_radius;
    visuals.widgets.inactive.bg_fill = p.bg_elevated;
    visuals.widgets.inactive.weak_bg_fill = p.bg_elevated;
    visuals.widgets.inactive.bg_stroke = hairline;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.inactive.rounding = control_radius;
    visuals.widgets.hovered.bg_fill = p.bg_hover;
    visuals.widgets.hovered.weak_bg_fill = p.bg_hover;
    visuals.widgets.hovered.bg_stroke = Stroke::new(0.75_f32, p.blue_hover);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.hovered.rounding = control_radius;
    visuals.widgets.active.bg_fill = p.blue;
    visuals.widgets.active.weak_bg_fill = p.blue;
    visuals.widgets.active.bg_stroke = Stroke::new(0.75_f32, p.blue_hover);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.active.rounding = control_radius;
    visuals.widgets.open.bg_fill = p.bg_hover;
    visuals.widgets.open.weak_bg_fill = p.bg_hover;
    visuals.widgets.open.bg_stroke = Stroke::new(0.75_f32, p.blue);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, p.text_primary);
    visuals.widgets.open.rounding = control_radius;
    visuals.selection.bg_fill = p.blue;
    visuals.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);
    style.visuals = visuals;
    ctx.set_style(style);
}
pub fn grupo() -> egui::Frame {
    egui::Frame::none()
        .fill(bg_group())
        .stroke(Stroke::new(0.75_f32, hairline_color()))
        .rounding(Rounding::same(10.0))
        .inner_margin(Margin::same(14.0))
}
pub fn hoja_modal() -> egui::Frame {
    egui::Frame::none()
        .fill(bg_group())
        .stroke(Stroke::new(0.75_f32, Color32::from_rgb(74, 74, 78)))
        .rounding(Rounding::same(10.0))
        .inner_margin(Margin::same(20.0))
        .shadow(egui::epaint::Shadow {
            offset: egui::vec2(0.0, 8.0),
            blur: 24.0,
            spread: 0.0,
            color: Color32::from_black_alpha(135),
        })
}
pub fn linea_divisoria(ui: &mut egui::Ui) {
    let width = ui.available_width().max(1.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 4.0), Sense::hover());
    let y = rect.center().y;
    ui.painter().line_segment(
        [Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)],
        Stroke::new(0.75_f32, hairline_color()),
    );
}
pub fn fila_acotada<R>(
    ui: &mut egui::Ui,
    height: f32,
    layout: Layout,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let width = ui.available_width().max(10.0);
    ui.allocate_ui_with_layout(egui::vec2(width, height), layout, add_contents)
        .inner
}
pub fn titulo_seccion(ui: &mut egui::Ui, titulo: &str) {
    ui.label(
        RichText::new(titulo)
            .size(12.5)
            .strong()
            .color(text_secondary()),
    );
}
pub struct BotonPrimario {
    texto: String,
    pill: bool,
}
impl BotonPrimario {
    pub fn capsule(mut self) -> Self {
        self.pill = true;
        self
    }
}
pub fn boton_primario(texto: impl Into<String>) -> BotonPrimario {
    BotonPrimario {
        texto: texto.into(),
        pill: false,
    }
}
impl Widget for BotonPrimario {
    fn ui(self, ui: &mut egui::Ui) -> Response {
        let padding = ui.spacing().button_padding;
        let enabled = ui.is_enabled();
        let text_color = if enabled {
            Color32::WHITE
        } else {
            text_secondary()
        };
        let galley = ui
            .painter()
            .layout_no_wrap(self.texto, FontId::proportional(13.0), text_color);
        let desired_size = Vec2::new(
            galley.size().x + padding.x * 2.0,
            (galley.size().y + padding.y * 2.0).max(28.0),
        );
        let (rect, response) = ui.allocate_exact_size(desired_size, Sense::click());
        if ui.is_rect_visible(rect) {
            let fill = if !enabled {
                bg_elevated()
            } else if response.is_pointer_button_down_on() {
                Color32::from_rgb(0x00, 0x6E, 0xDB)
            } else if response.hovered() {
                accent_hover()
            } else {
                accent()
            };
            let radius = if self.pill {
                Rounding::same(14.0)
            } else {
                Rounding::same(6.0)
            };
            ui.painter().rect_filled(rect, radius, fill);
            let text_pos = Pos2::new(
                rect.center().x - galley.size().x * 0.5,
                rect.center().y - galley.size().y * 0.5,
            );
            if enabled {
                ui.painter().galley(
                    Pos2::new(text_pos.x + 0.3, text_pos.y),
                    galley.clone(),
                    text_color,
                );
            }
            ui.painter().galley(text_pos, galley, text_color);
        }
        response
    }
}
pub struct BotonDestructivo {
    texto: String,
}
pub fn boton_destructivo(texto: impl Into<String>) -> BotonDestructivo {
    BotonDestructivo {
        texto: texto.into(),
    }
}
impl Widget for BotonDestructivo {
    fn ui(self, ui: &mut egui::Ui) -> Response {
        let padding = ui.spacing().button_padding;
        let enabled = ui.is_enabled();
        let fg = if enabled {
            color_err()
        } else {
            text_secondary()
        };
        let galley = ui
            .painter()
            .layout_no_wrap(self.texto, FontId::proportional(12.5), fg);
        let desired_size = Vec2::new(
            galley.size().x + padding.x * 1.8,
            (galley.size().y + padding.y * 1.8).max(27.0),
        );
        let (rect, response) = ui.allocate_exact_size(desired_size, Sense::click());
        if ui.is_rect_visible(rect) {
            let radius = Rounding::same(6.0);
            let (bg, border) = if !enabled {
                (
                    Color32::TRANSPARENT,
                    Stroke::new(0.75_f32, hairline_color()),
                )
            } else if response.is_pointer_button_down_on() {
                (
                    Color32::from_rgba_unmultiplied(0xFF, 0x45, 0x3A, 58),
                    Stroke::new(0.75_f32, Color32::from_rgba_unmultiplied(0xFF, 0x45, 0x3A, 150)),
                )
            } else if response.hovered() {
                (
                    Color32::from_rgba_unmultiplied(0xFF, 0x45, 0x3A, 35),
                    Stroke::new(0.75_f32, Color32::from_rgba_unmultiplied(0xFF, 0x45, 0x3A, 115)),
                )
            } else {
                (
                    Color32::from_rgba_unmultiplied(0xFF, 0x45, 0x3A, 12),
                    Stroke::new(0.75_f32, Color32::from_rgba_unmultiplied(0xFF, 0x45, 0x3A, 60)),
                )
            };
            ui.painter().rect(rect, radius, bg, border);
            let text_pos = Pos2::new(
                rect.center().x - galley.size().x * 0.5,
                rect.center().y - galley.size().y * 0.5,
            );
            ui.painter().galley(text_pos, galley, fg);
        }
        response
    }
}
pub fn medir_control_segmentado<T>(
    ui: &egui::Ui,
    options: &[(T, String)],
    pad_x: f32,
) -> f32 {
    let inner_margin = 3.0_f32;
    let gap = 3.0_f32;
    let mut total_w = inner_margin * 2.0;
    for (idx, (_, label)) in options.iter().enumerate() {
        let g = ui
            .painter()
            .layout_no_wrap(label.clone(), FontId::proportional(12.5), text_primary());
        total_w += g.size().x + pad_x * 2.0;
        if idx + 1 < options.len() {
            total_w += gap;
        }
    }
    total_w
}
pub fn pintar_control_segmentado_en_rect<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    id_salt: &str,
    pill_rect: Rect,
    current: &mut T,
    options: &[(T, String)],
    pad_x: f32,
) {
    ui.painter().rect(
        pill_rect,
        Rounding::same(14.0),
        bg_group(),
        Stroke::new(0.75_f32, hairline_color()),
    );
    let inner_margin = 3.0_f32;
    let gap = 3.0_f32;
    let seg_h = (pill_rect.height() - inner_margin * 2.0).max(20.0);
    let mut cursor_x = pill_rect.left() + inner_margin;
    let top_y = pill_rect.top() + inner_margin;
    for (idx, (val, label)) in options.iter().enumerate() {
        let selected = *current == *val;
        let text_col = if selected {
            text_primary()
        } else {
            text_secondary()
        };
        let galley =
            ui.painter()
                .layout_no_wrap(label.clone(), FontId::proportional(12.5), text_col);
        let seg_w = galley.size().x + pad_x * 2.0;
        let seg_rect = Rect::from_min_size(Pos2::new(cursor_x, top_y), Vec2::new(seg_w, seg_h));
        let resp = ui.interact(seg_rect, Id::new((id_salt, idx)), Sense::click());
        if resp.clicked() {
            *current = *val;
        }
        if selected {
            ui.painter().rect(
                seg_rect,
                Rounding::same(11.0),
                bg_elevated(),
                Stroke::new(0.75_f32, Color32::from_rgb(76, 76, 80)),
            );
        } else if resp.hovered() {
            ui.painter().rect_filled(
                seg_rect,
                Rounding::same(11.0),
                Color32::from_white_alpha(12),
            );
        }
        let text_pos = Pos2::new(
            seg_rect.center().x - galley.size().x * 0.5,
            seg_rect.center().y - galley.size().y * 0.5,
        );
        if selected {
            ui.painter().galley(
                Pos2::new(text_pos.x + 0.25, text_pos.y),
                galley.clone(),
                text_col,
            );
        }
        ui.painter().galley(text_pos, galley, text_col);
        cursor_x += seg_w + gap;
    }
}
pub fn control_segmentado_inline<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    id_salt: &str,
    current: &mut T,
    options: &[(T, String)],
    pad_x: f32,
) {
    let exact_w = medir_control_segmentado(ui, options, pad_x);
    let (pill_rect, _) = ui.allocate_exact_size(Vec2::new(exact_w, 28.0), Sense::hover());
    if ui.is_rect_visible(pill_rect) {
        pintar_control_segmentado_en_rect(ui, id_salt, pill_rect, current, options, pad_x);
    }
}
pub fn barra_progreso(ui: &mut egui::Ui, fraction: f32, fill_color: Color32) {
    let width = ui.available_width().max(12.0);
    let height = 5.0_f32;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    if ui.is_rect_visible(rect) {
        let radius = Rounding::same(2.5);
        ui.painter().rect_filled(rect, radius, bg_elevated());
        let clamped = fraction.clamp(0.0, 1.0);
        if clamped > 0.005 {
            let fill_w = (rect.width() * clamped).max(height);
            let fill_rect =
                Rect::from_min_size(rect.min, Vec2::new(fill_w.min(rect.width()), height));
            ui.painter().rect_filled(fill_rect, radius, fill_color);
        }
    }
}
pub fn render_status_pill_lang(ui: &mut egui::Ui, status: &TaskStatus, lang: crate::config::Language) {
    let es = matches!(lang, crate::config::Language::Es);
    let (accent_color, label) = match status {
        TaskStatus::Pending => (text_secondary(), if es { "En cola" } else { "Queued" }),
        TaskStatus::Analyzing => (accent(), if es { "Preparando" } else { "Preparing" }),
        TaskStatus::Downloading => (accent(), if es { "Descargando" } else { "Downloading" }),
        TaskStatus::Paused => (color_warn(), if es { "Pausado" } else { "Paused" }),
        TaskStatus::Merging => (color_warn(), if es { "Procesando" } else { "Processing" }),
        TaskStatus::Completed => (color_ok(), if es { "Completado" } else { "Completed" }),
        TaskStatus::Cancelled => (color_warn(), if es { "Cancelado" } else { "Cancelled" }),
        TaskStatus::Failed(_) => (color_err(), "Error"),
    };
    render_custom_pill(ui, label, accent_color);
}
pub fn render_custom_pill(ui: &mut egui::Ui, label: &str, accent: Color32) {
    let bg = Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 28);
    let border = Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 75);
    egui::Frame::none()
        .fill(bg)
        .stroke(Stroke::new(0.75_f32, border))
        .rounding(Rounding::same(14.0))
        .inner_margin(Margin::symmetric(8.0, 2.5))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(5.0, 0.0);
            ui.horizontal(|ui| {
                let (dot_rect, _) = ui.allocate_exact_size(Vec2::new(6.0, 6.0), Sense::hover());
                ui.painter().circle_filled(dot_rect.center(), 3.0, accent);
                ui.label(RichText::new(label).size(11.5).strong().color(accent));
            });
        });
}
pub fn pintar_marca_downrv(ui: &mut egui::Ui) {
    ui.spacing_mut().item_spacing.x = 8.0;
    let (icon_rect, _) = ui.allocate_exact_size(Vec2::new(22.0, 22.0), Sense::hover());
    if ui.is_rect_visible(icon_rect) {
        ui.painter()
            .rect_filled(icon_rect, Rounding::same(6.0), accent());
        let c = icon_rect.center();
        let stroke = Stroke::new(1.6_f32, Color32::WHITE);
        ui.painter()
            .line_segment([Pos2::new(c.x, c.y - 4.5), Pos2::new(c.x, c.y + 3.5)], stroke);
        ui.painter().line_segment(
            [Pos2::new(c.x - 3.2, c.y + 0.5), Pos2::new(c.x, c.y + 3.8)],
            stroke,
        );
        ui.painter().line_segment(
            [Pos2::new(c.x + 3.2, c.y + 0.5), Pos2::new(c.x, c.y + 3.8)],
            stroke,
        );
    }
    ui.label(
        RichText::new("downRv")
            .size(15.0)
            .strong()
            .color(text_primary()),
    );
    ui.label(
        RichText::new("Gestor de Descargas Multimedia")
            .size(11.5)
            .color(text_secondary()),
    );
}
pub fn truncate_text(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_string();
    }
    let prefix: String = text.chars().take(max_chars.saturating_sub(1)).collect();
    format!("{}…", prefix)
}
pub fn fila_izquierda_derecha(
    ui: &mut egui::Ui,
    height: f32,
    left: impl FnOnce(&mut egui::Ui),
    right: impl FnOnce(&mut egui::Ui),
) {
    fila_acotada(ui, height, Layout::left_to_right(Align::Center), |ui| {
        left(ui);
        ui.with_layout(Layout::right_to_left(Align::Center), right);
    });
}
