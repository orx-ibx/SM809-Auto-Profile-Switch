use eframe::egui::{
    self, Align2, Color32, FontData, FontDefinitions, FontFamily, FontId, Frame, Margin, Pos2,
    Rect, Response, Sense, Stroke, StrokeKind, TextStyle, Ui, Vec2, WidgetInfo, pos2, vec2,
};
use std::{path::PathBuf, sync::Arc};

pub const BASE: Color32 = Color32::from_rgb(19, 22, 23);
pub const RAIL: Color32 = Color32::from_rgb(23, 27, 27);
pub const SURFACE: Color32 = Color32::from_rgb(25, 30, 29);
pub const CONTROL: Color32 = Color32::from_rgb(32, 39, 37);
const HOVER: Color32 = Color32::from_rgb(43, 53, 49);
pub const LINE: Color32 = Color32::from_rgb(48, 57, 54);
pub const TEXT: Color32 = Color32::from_rgb(230, 237, 234);
pub const MUTED: Color32 = Color32::from_rgb(158, 175, 168);
pub const GREEN: Color32 = Color32::from_rgb(153, 219, 184);
pub const GREEN_BG: Color32 = Color32::from_rgb(35, 58, 47);
pub const GREEN_LINE: Color32 = Color32::from_rgb(63, 101, 81);
pub const AMBER: Color32 = Color32::from_rgb(230, 190, 124);
pub const RED: Color32 = Color32::from_rgb(237, 146, 140);
const SEMIBOLD: &str = "semibold";

pub fn emphasis(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(SEMIBOLD.into()))
}

pub fn heading(value: impl Into<String>, size: f32) -> egui::RichText {
    egui::RichText::new(value).font(emphasis(size)).color(TEXT)
}

pub fn small(value: impl Into<String>) -> egui::RichText {
    egui::RichText::new(value).size(12.5).color(MUTED)
}

pub fn mono(value: impl Into<String>) -> egui::RichText {
    small(value).monospace().size(11.5)
}

pub fn eyebrow(ui: &mut Ui, label: &str) {
    ui.label(heading(label, 10.5).color(MUTED));
}

pub fn rule(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter()
        .hline(rect.x_range(), rect.center().y, Stroke::new(1.0, LINE));
}

pub fn well() -> Frame {
    Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0, LINE))
        .corner_radius(5)
        .inner_margin(Margin::symmetric(12, 9))
}

pub fn button(label: &str, primary: bool) -> egui::Button<'_> {
    let button = egui::Button::new(heading(label, 12.5))
        .min_size(vec2(0.0, 28.0))
        .corner_radius(4);
    if primary {
        button.fill(GREEN_BG).stroke(Stroke::new(1.0, GREEN_LINE))
    } else {
        button
    }
}

pub fn keycap(ui: &mut Ui, label: &str) {
    Frame::new()
        .fill(CONTROL)
        .stroke(Stroke::new(1.0, LINE))
        .inner_margin(Margin::symmetric(7, 3))
        .corner_radius(4)
        .show(ui, |ui| {
            ui.label(heading(label, 11.5));
        });
}

pub fn segments<T: Copy + PartialEq>(
    ui: &mut Ui,
    choices: &[(T, &str); 2],
    selected: Option<T>,
    width: f32,
    height: f32,
) -> Option<T> {
    let mut changed = None;
    Frame::new()
        .fill(BASE)
        .stroke(Stroke::new(1.0, LINE))
        .corner_radius(5)
        .inner_margin(Margin::same(2))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for &(value, name) in choices {
                    let active = selected == Some(value);
                    if ui
                        .add_sized(
                            [width, height],
                            egui::Button::new(heading(name, 12.0).color(if active {
                                GREEN
                            } else {
                                MUTED
                            }))
                            .selected(active)
                            .fill(if active {
                                GREEN_BG
                            } else {
                                Color32::TRANSPARENT
                            })
                            .stroke(Stroke::NONE)
                            .corner_radius(3),
                        )
                        .clicked()
                    {
                        changed = Some(value);
                    }
                }
            });
        });
    changed
}

pub fn toggle(ui: &mut Ui, value: &mut bool, label: &str) -> Response {
    let (area, mut response) = ui.allocate_exact_size(vec2(33.0, 24.0), Sense::click());
    if response.clicked() {
        *value = !*value;
        response.mark_changed();
    }
    response.widget_info(|| {
        WidgetInfo::selected(
            egui::accesskit::Role::Switch,
            ui.is_enabled(),
            *value,
            label,
        )
    });
    let track = Rect::from_center_size(area.center(), vec2(31.0, 16.0));
    let stroke = if response.has_focus() {
        Stroke::new(1.0, GREEN)
    } else if *value {
        Stroke::new(1.0, GREEN_LINE)
    } else {
        Stroke::new(1.0, LINE)
    };
    let fill = if *value {
        GREEN_BG
    } else if response.hovered() {
        HOVER
    } else {
        CONTROL
    };
    ui.painter()
        .rect(track, 8, fill, stroke, StrokeKind::Inside);
    let center = track.center() + vec2(if *value { 7.2 } else { -7.2 }, 0.0);
    ui.painter()
        .circle_filled(center, 4.6, if *value { GREEN } else { MUTED });
    response
}

#[derive(Clone, Copy)]
pub enum Icon {
    Overview,
    Rules,
    Settings,
    Debug,
    Tray,
}

fn paint_icon(ui: &Ui, icon: Icon, origin: Pos2, color: Color32) {
    let stroke = Stroke::new(1.15, color);
    let point = |x, y| origin + vec2(x, y);
    let line = |x0, y0, x1, y1| {
        ui.painter()
            .line_segment([point(x0, y0), point(x1, y1)], stroke)
    };
    let rect = |x0, y0, x1, y1| {
        ui.painter().rect_stroke(
            Rect::from_min_max(point(x0, y0), point(x1, y1)),
            1,
            stroke,
            StrokeKind::Inside,
        )
    };
    match icon {
        Icon::Overview => {
            rect(1.5, 2.0, 14.5, 13.5);
            line(2.0, 6.0, 14.0, 6.0);
            line(6.0, 6.0, 6.0, 13.0);
        }
        Icon::Rules => {
            for y in [3.8, 8.0, 12.2] {
                ui.painter().circle_filled(point(2.5, y), 0.9, color);
                line(5.3, y, 13.8, y);
            }
        }
        Icon::Settings => {
            for (y, x) in [(3.8, 5.0), (8.0, 10.5), (12.2, 6.5)] {
                line(1.5, y, x - 1.75, y);
                line(x + 1.75, y, 14.5, y);
                ui.painter().circle_stroke(point(x, y), 1.55, stroke);
            }
        }
        Icon::Debug => {
            rect(1.5, 2.5, 14.5, 13.5);
            line(4.4, 5.8, 6.5, 7.8);
            line(6.5, 7.8, 4.4, 9.8);
            line(8.3, 9.8, 11.6, 9.8);
        }
        Icon::Tray => {
            line(8.0, 2.0, 8.0, 9.3);
            line(5.0, 6.5, 8.0, 9.5);
            line(8.0, 9.5, 11.0, 6.5);
            line(2.8, 9.5, 2.8, 13.0);
            line(2.8, 13.0, 13.2, 13.0);
            line(13.2, 13.0, 13.2, 9.5);
        }
    }
}

pub fn nav(ui: &mut Ui, label: &str, icon: Icon, active: bool, compact: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
    response.widget_info(|| {
        WidgetInfo::selected(
            egui::accesskit::Role::Button,
            ui.is_enabled(),
            active,
            label,
        )
    });
    let painter = ui.painter();
    if active || response.hovered() || response.has_focus() {
        let fill = if active { GREEN_BG } else { CONTROL };
        let stroke = if response.has_focus() {
            Stroke::new(1.0, GREEN_LINE)
        } else {
            Stroke::NONE
        };
        painter.rect(rect, 4, fill, stroke, StrokeKind::Inside);
    }
    if active {
        let accent =
            Rect::from_center_size(pos2(rect.left() + 1.5, rect.center().y), vec2(2.0, 15.0));
        painter.rect_filled(accent, 1, GREEN);
    }
    let color = if active {
        GREEN
    } else if response.hovered() {
        TEXT
    } else {
        MUTED
    };
    let icon_x = if compact {
        rect.center().x - 8.0
    } else {
        rect.left() + 10.0
    };
    paint_icon(ui, icon, pos2(icon_x, rect.center().y - 8.0), color);
    if compact {
        return response.on_hover_text(label);
    }
    painter.text(
        pos2(rect.left() + 35.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        emphasis(12.5),
        color,
    );
    response
}

pub fn setup_style(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let mut semibold = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    if let Some(windows) = std::env::var_os("SystemRoot") {
        let path = PathBuf::from(windows).join("Fonts");
        for (name, file) in [("segoe", "segoeui.ttf"), (SEMIBOLD, "seguisb.ttf")] {
            if let Ok(data) = std::fs::read(path.join(file)) {
                fonts
                    .font_data
                    .insert(name.into(), Arc::new(FontData::from_owned(data)));
                if name == SEMIBOLD {
                    semibold.insert(0, name.into());
                } else {
                    fonts
                        .families
                        .entry(FontFamily::Proportional)
                        .or_default()
                        .insert(0, name.into());
                }
            }
        }
    }
    fonts
        .families
        .insert(FontFamily::Name(SEMIBOLD.into()), semibold);
    ctx.set_fonts(fonts);
    let mut style = egui::Style {
        visuals: egui::Visuals::dark(),
        ..Default::default()
    };
    style.visuals.panel_fill = BASE;
    style.visuals.window_fill = SURFACE;
    style.visuals.extreme_bg_color = BASE;
    style.visuals.faint_bg_color = SURFACE;
    style.visuals.selection.bg_fill = GREEN_BG;
    style.visuals.selection.stroke = Stroke::new(1.0, GREEN);
    style.visuals.window_shadow = egui::epaint::Shadow::NONE;
    style.visuals.popup_shadow = egui::epaint::Shadow::NONE;
    for (widget, fill, line) in [
        (&mut style.visuals.widgets.inactive, CONTROL, LINE),
        (&mut style.visuals.widgets.hovered, HOVER, GREEN_LINE),
        (&mut style.visuals.widgets.active, GREEN_BG, GREEN),
        (&mut style.visuals.widgets.open, CONTROL, LINE),
    ] {
        widget.bg_fill = fill;
        widget.weak_bg_fill = fill;
        widget.bg_stroke = Stroke::new(1.0, line);
        widget.fg_stroke = Stroke::new(1.0, TEXT);
        widget.corner_radius = 4.into();
        widget.expansion = 0.0;
    }
    style.visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, MUTED);
    style.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
    style.animation_time = 0.0;
    style.spacing.item_spacing = vec2(7.0, 6.0);
    style.spacing.button_padding = vec2(10.0, 3.0);
    style.spacing.interact_size = Vec2::new(32.0, 24.0);
    style
        .text_styles
        .insert(TextStyle::Body, FontId::proportional(13.0));
    style.text_styles.insert(TextStyle::Button, emphasis(12.5));
    ctx.set_global_style(style);
}
