use std::collections::BTreeMap;

use egui::{
    Color32, Context, FontId, Frame, Margin, Pos2, Response, RichText, Rounding, Sense, Stroke,
    Style, TextStyle, Ui, Vec2, Visuals,
};

// Palette
pub const BG_BASE: Color32 = Color32::from_rgb(15, 17, 23);
pub const BG_SIDEBAR: Color32 = Color32::from_rgb(18, 21, 30);
pub const BG_SURFACE: Color32 = Color32::from_rgb(22, 25, 35);
pub const BG_INPUT: Color32 = Color32::from_rgb(27, 31, 44);
pub const BG_HOVER: Color32 = Color32::from_rgb(34, 39, 56);
pub const BG_ACTIVE: Color32 = Color32::from_rgb(42, 48, 69);

pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(38, 43, 61);
pub const BORDER_STRONG: Color32 = Color32::from_rgb(59, 68, 96);

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(238, 241, 247);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(167, 176, 197);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(108, 118, 143);

const fn soft_color(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    let rp = ((r as u16 * a as u16 + 127) / 255) as u8;
    let gp = ((g as u16 * a as u16 + 127) / 255) as u8;
    let bp = ((b as u16 * a as u16 + 127) / 255) as u8;
    Color32::from_rgba_premultiplied(rp, gp, bp, a)
}

pub const ACCENT: Color32 = Color32::from_rgb(99, 102, 241);
pub const ACCENT_HOVER: Color32 = Color32::from_rgb(129, 140, 248);
pub const ACCENT_SOFT: Color32 = soft_color(99, 102, 241, 36);

pub const SUCCESS: Color32 = Color32::from_rgb(52, 211, 153);
pub const SUCCESS_SOFT: Color32 = soft_color(52, 211, 153, 30);

pub const WARNING: Color32 = Color32::from_rgb(251, 191, 36);
#[expect(dead_code, reason = "shared palette constant for upcoming UI steps")]
pub const WARNING_SOFT: Color32 = soft_color(251, 191, 36, 30);

pub const DANGER: Color32 = Color32::from_rgb(248, 113, 113);
pub const DANGER_SOLID: Color32 = Color32::from_rgb(220, 38, 38);
pub const DANGER_SOFT: Color32 = soft_color(248, 113, 113, 30);

pub const CYAN: Color32 = Color32::from_rgb(56, 189, 248);
pub const CYAN_SOFT: Color32 = soft_color(56, 189, 248, 28);

/// Installs CJK fallback fonts and applies the shared dark theme to `ctx`.
pub fn setup(ctx: &Context) {
    crate::fonts::install_cjk_fallback(ctx);

    let mut visuals = Visuals::dark();
    visuals.panel_fill = BG_BASE;
    visuals.window_fill = BG_SURFACE;
    visuals.extreme_bg_color = BG_INPUT;
    visuals.faint_bg_color = BG_SIDEBAR;
    visuals.window_rounding = Rounding::same(10.0);
    visuals.menu_rounding = Rounding::same(8.0);
    visuals.window_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.override_text_color = Some(TEXT_PRIMARY);

    let widget_rounding = Rounding::same(6.0);
    visuals.widgets.noninteractive.bg_fill = BG_SURFACE;
    visuals.widgets.noninteractive.weak_bg_fill = BG_SURFACE;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_SECONDARY);
    visuals.widgets.noninteractive.rounding = widget_rounding;
    visuals.widgets.noninteractive.expansion = 0.0;

    visuals.widgets.inactive.bg_fill = BG_INPUT;
    visuals.widgets.inactive.weak_bg_fill = BG_INPUT;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.inactive.rounding = widget_rounding;
    visuals.widgets.inactive.expansion = 0.0;

    visuals.widgets.hovered.bg_fill = BG_HOVER;
    visuals.widgets.hovered.weak_bg_fill = BG_HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.hovered.rounding = widget_rounding;
    visuals.widgets.hovered.expansion = 0.0;

    visuals.widgets.active.bg_fill = BG_ACTIVE;
    visuals.widgets.active.weak_bg_fill = BG_ACTIVE;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT_HOVER);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.active.rounding = widget_rounding;
    visuals.widgets.active.expansion = 0.0;

    visuals.widgets.open.bg_fill = BG_ACTIVE;
    visuals.widgets.open.weak_bg_fill = BG_ACTIVE;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, BORDER_STRONG);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.open.rounding = widget_rounding;
    visuals.widgets.open.expansion = 0.0;

    visuals.selection.bg_fill = ACCENT_SOFT;
    visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT);

    let mut text_styles = BTreeMap::new();
    text_styles.insert(TextStyle::Heading, FontId::proportional(18.0));
    text_styles.insert(TextStyle::Body, FontId::proportional(14.0));
    text_styles.insert(TextStyle::Button, FontId::proportional(13.5));
    text_styles.insert(TextStyle::Small, FontId::proportional(12.0));
    text_styles.insert(TextStyle::Monospace, FontId::monospace(13.0));

    let mut style = Style {
        visuals,
        text_styles,
        ..Default::default()
    };
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(12.0, 6.0);
    style.spacing.window_margin = Margin::same(16.0);
    style.spacing.interact_size = egui::vec2(40.0, 28.0);

    ctx.set_style(style);
}

pub fn card_frame() -> Frame {
    Frame::none()
        .fill(BG_SURFACE)
        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
        .rounding(Rounding::same(8.0))
        .inner_margin(Margin::same(14.0))
}

pub fn accent_card_frame() -> Frame {
    Frame::none()
        .fill(BG_SURFACE)
        .stroke(Stroke::new(
            1.0_f32,
            Color32::from_rgba_unmultiplied(99, 102, 241, 110),
        ))
        .rounding(Rounding::same(8.0))
        .inner_margin(Margin::same(14.0))
}

pub fn inset_frame() -> Frame {
    Frame::none()
        .fill(BG_INPUT)
        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
        .rounding(Rounding::same(6.0))
        .inner_margin(Margin::same(10.0))
}

pub fn header_panel_frame() -> Frame {
    Frame::none()
        .fill(BG_SIDEBAR)
        .inner_margin(Margin::symmetric(16.0, 10.0))
}

pub fn footer_panel_frame() -> Frame {
    Frame::none()
        .fill(BG_SIDEBAR)
        .inner_margin(Margin::symmetric(16.0, 10.0))
}

pub fn central_panel_frame() -> Frame {
    Frame::none().fill(BG_BASE).inner_margin(Margin::same(16.0))
}

fn styled_button(
    ui: &mut Ui,
    label: &str,
    bg: Color32,
    bg_hover: Color32,
    fg: Color32,
    border: Stroke,
) -> Response {
    ui.scope(|ui| {
        let w = &mut ui.style_mut().visuals.widgets;
        w.inactive.weak_bg_fill = bg;
        w.inactive.bg_fill = bg;
        w.inactive.bg_stroke = border;
        w.hovered.weak_bg_fill = bg_hover;
        w.hovered.bg_fill = bg_hover;
        w.hovered.bg_stroke = border;
        w.active.weak_bg_fill = bg;
        w.active.bg_fill = bg;
        w.active.bg_stroke = border;
        ui.add(egui::Button::new(RichText::new(label).color(fg)).rounding(Rounding::same(6.0)))
    })
    .inner
}

pub fn primary_button(ui: &mut Ui, label: &str) -> Response {
    styled_button(ui, label, ACCENT, ACCENT_HOVER, TEXT_PRIMARY, Stroke::NONE)
}

pub fn secondary_button(ui: &mut Ui, label: &str) -> Response {
    styled_button(
        ui,
        label,
        BG_INPUT,
        BG_HOVER,
        TEXT_PRIMARY,
        Stroke::new(1.0_f32, BORDER_STRONG),
    )
}

pub fn danger_button(ui: &mut Ui, label: &str) -> Response {
    let hover = Color32::from_rgb(239, 68, 68);
    styled_button(ui, label, DANGER_SOLID, hover, TEXT_PRIMARY, Stroke::NONE)
}

pub fn ghost_danger_button(ui: &mut Ui, label: &str) -> Response {
    styled_button(
        ui,
        label,
        DANGER_SOFT,
        Color32::from_rgba_unmultiplied(248, 113, 113, 50),
        DANGER,
        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(248, 113, 113, 90)),
    )
}

pub fn copy_button(ui: &mut Ui, copied_recently: bool, label: &str) -> Response {
    if copied_recently {
        styled_button(
            ui,
            "Copied!",
            SUCCESS_SOFT,
            SUCCESS_SOFT,
            SUCCESS,
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(52, 211, 153, 110)),
        )
    } else {
        primary_button(ui, label)
    }
}

pub fn badge(ui: &mut Ui, text: &str, fg: Color32, bg: Color32) {
    Frame::none()
        .fill(bg)
        .rounding(Rounding::same(10.0))
        .inner_margin(Margin::symmetric(8.0, 3.0))
        .show(ui, |ui| {
            ui.label(RichText::new(text).color(fg).size(11.5).strong());
        });
}

pub fn status_dot_pill(ui: &mut Ui, text: &str, color: Color32) {
    let bg = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 28);
    Frame::none()
        .fill(bg)
        .rounding(Rounding::same(10.0))
        .inner_margin(Margin::symmetric(8.0, 3.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(6.0), Sense::hover());
                ui.painter().circle_filled(rect.center(), 3.0, color);
                ui.label(RichText::new(text).color(color).size(11.5).strong());
            });
        });
}

pub fn section_label(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(11.5).color(TEXT_MUTED).strong());
}

pub fn toggle_switch(ui: &mut Ui, on: &mut bool) -> Response {
    let desired_size = egui::vec2(36.0, 20.0);
    let (rect, mut response) = ui.allocate_exact_size(desired_size, Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }

    if ui.is_rect_visible(rect) {
        let how_on = ui.ctx().animate_bool(response.id, *on);
        let bg = if *on {
            if response.hovered() {
                ACCENT_HOVER
            } else {
                ACCENT
            }
        } else if response.hovered() {
            BG_ACTIVE
        } else {
            BG_INPUT
        };
        let border = if *on {
            Color32::TRANSPARENT
        } else {
            BORDER_STRONG
        };

        let radius = rect.height() * 0.5;
        ui.painter().rect(
            rect,
            Rounding::same(radius),
            bg,
            Stroke::new(1.0_f32, border),
        );

        let knob_radius = radius - 3.0;
        let x = egui::lerp((rect.left() + radius)..=(rect.right() - radius), how_on);
        let center = Pos2::new(x, rect.center().y);
        ui.painter()
            .circle_filled(center, knob_radius, TEXT_PRIMARY);
    }

    response
}

pub fn labeled_toggle(ui: &mut Ui, on: &mut bool, label: &str) -> Response {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let mut resp = toggle_switch(ui, on);
        let label_resp = ui.add(
            egui::Label::new(RichText::new(label).color(TEXT_SECONDARY).size(13.0))
                .sense(Sense::click()),
        );
        if label_resp.clicked() {
            *on = !*on;
            resp.mark_changed();
        }
        resp
    })
    .inner
}

pub fn error_banner(ui: &mut Ui, message: &str) {
    Frame::none()
        .fill(DANGER_SOFT)
        .stroke(Stroke::new(
            1.0_f32,
            Color32::from_rgba_unmultiplied(248, 113, 113, 90),
        ))
        .rounding(Rounding::same(8.0))
        .inner_margin(Margin::same(12.0))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.add(egui::Label::new(RichText::new(message).color(DANGER)).wrap());
        });
}
