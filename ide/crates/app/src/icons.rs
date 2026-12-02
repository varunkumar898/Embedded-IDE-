//! Original minimalist EDA vector icon set (24x24 normalized grid).
//! Matching SVG assets are stored under `resources/icons/*.svg`.

use crate::theme::Theme;
use egui::{pos2, vec2, Color32, CornerRadius, Pos2, Rect, Response, Sense, Stroke, Ui};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconKind {
    Select,
    WireRoute,
    Via,
    Delete,
    Rotate,
    MirrorH,
    MirrorV,
    AlignLeft,
    AlignRight,
    AlignTop,
    AlignBottom,
    AlignCenterH,
    AlignCenterV,
    DistributeH,
    DistributeV,
    ZoomIn,
    ZoomOut,
    ZoomFit,
    ZoomSelection,
    Undo,
    Redo,
    Grid,
    Snap,
    Drc,
    ExportGerber,
    Save,
    Print,
    NetLabel,
    Junction,
    Sync,
    Footprint,
    View2d,
    View3d,
    Stackup,
    Ground,
    NoConnect,
    Bus,
    BusEntry,
    Sheet,
    RectShape,
    CircleShape,
    TextTool,
    HighlightNet,
    Play,
    Stop,
    Build,
    Bug,
    Flash,
    Scope,
    Plugin,
    NewFile,
    Reset,
}

pub fn icon_color(kind: IconKind, fallback: Color32) -> Color32 {
    match kind {
        IconKind::WireRoute
        | IconKind::Via
        | IconKind::Junction
        | IconKind::Sync
        | IconKind::Play => Theme::icon_green(),
        IconKind::Delete | IconKind::Stop => Theme::icon_red(),
        IconKind::Drc
        | IconKind::Footprint
        | IconKind::Rotate
        | IconKind::MirrorH
        | IconKind::MirrorV
        | IconKind::Grid
        | IconKind::Snap
        | IconKind::AlignLeft
        | IconKind::AlignRight
        | IconKind::AlignTop
        | IconKind::AlignBottom
        | IconKind::AlignCenterH
        | IconKind::AlignCenterV
        | IconKind::DistributeH
        | IconKind::DistributeV => Theme::icon_amber(),
        IconKind::ZoomIn
        | IconKind::ZoomOut
        | IconKind::ZoomFit
        | IconKind::ZoomSelection
        | IconKind::NetLabel
        | IconKind::ExportGerber => Theme::icon_cyan(),
        IconKind::Select | IconKind::Save | IconKind::Print | IconKind::Undo | IconKind::Redo => {
            if fallback == Theme::selection_fg() {
                fallback
            } else {
                Theme::icon_ivory()
            }
        }
        _ => fallback,
    }
}

pub fn icon_button(ui: &mut Ui, kind: IconKind, label: Option<&str>, tooltip: &str) -> Response {
    icon_toggle(ui, kind, false, label, tooltip)
}

pub fn icon_button_enabled(
    ui: &mut Ui,
    kind: IconKind,
    enabled: bool,
    label: Option<&str>,
    tooltip: &str,
) -> Response {
    ui.add_enabled_ui(enabled, |ui| icon_toggle(ui, kind, false, label, tooltip))
        .inner
}

pub fn icon_toggle(
    ui: &mut Ui,
    kind: IconKind,
    active: bool,
    label: Option<&str>,
    tooltip: &str,
) -> Response {
    let icon_sz = 16.0_f32;
    let pad_x = 6.0_f32;
    let pad_y = 4.0_f32;
    let text_w = label.map(|l| l.len() as f32 * 6.8 + 4.0).unwrap_or(0.0);
    let desired = vec2(icon_sz + pad_x * 2.0 + text_w, icon_sz + pad_y * 2.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());

    if ui.is_rect_visible(rect) {
        let press_t = ui
            .ctx()
            .animate_bool_responsive(resp.id.with("press"), resp.is_pointer_button_down_on());
        let draw_rect = rect.shrink(press_t * 1.2_f32);
        let bg = if resp.is_pointer_button_down_on() || active {
            Theme::selection_bg()
        } else if resp.hovered() {
            Theme::raised_bg()
        } else {
            Color32::TRANSPARENT
        };
        if bg != Color32::TRANSPARENT {
            ui.painter()
                .rect_filled(draw_rect, CornerRadius::same(3), bg);
        }
        if active {
            ui.painter().rect_stroke(
                draw_rect,
                CornerRadius::same(3),
                Stroke::new(1.0_f32, Theme::border_strong()),
                egui::StrokeKind::Inside,
            );
        }
        let fg = if active || resp.is_pointer_button_down_on() {
            Theme::selection_fg()
        } else if resp.hovered() {
            Theme::text_primary()
        } else {
            Theme::text_secondary()
        };
        let icon_rect = Rect::from_min_size(
            pos2(
                draw_rect.min.x + pad_x,
                draw_rect.center().y - icon_sz * 0.5,
            ),
            vec2(icon_sz, icon_sz),
        );
        let icon_fg = icon_color(kind, fg);
        draw_icon(ui.painter(), icon_rect, kind, icon_fg);

        if let Some(txt) = label {
            ui.painter().text(
                pos2(icon_rect.max.x + 4.0, rect.center().y),
                egui::Align2::LEFT_CENTER,
                txt,
                egui::FontId::proportional(11.0),
                fg,
            );
        }
    }

    resp.on_hover_text(tooltip)
}

pub fn icon_menu_item(ui: &mut Ui, kind: IconKind, label: &str) -> Response {
    let icon_sz = 14.0_f32;
    let pad_x = 8.0_f32;
    let h = 22.0_f32;
    let w = (ui.available_width()).max(165.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    if ui.is_rect_visible(rect) {
        if resp.hovered() {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(3), Theme::raised_bg());
        }
        let fg = if resp.hovered() {
            Theme::text_primary()
        } else {
            Theme::text_secondary()
        };
        let icon_rect = Rect::from_min_size(
            pos2(rect.min.x + pad_x, rect.center().y - icon_sz * 0.5),
            vec2(icon_sz, icon_sz),
        );
        let icon_fg = icon_color(kind, fg);
        draw_icon(ui.painter(), icon_rect, kind, icon_fg);
        ui.painter().text(
            pos2(icon_rect.max.x + 8.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            label,
            egui::FontId::proportional(11.5),
            fg,
        );
    }
    if resp.clicked() {
        ui.close_menu();
    }
    resp
}

pub fn draw_icon(painter: &egui::Painter, rect: Rect, kind: IconKind, color: Color32) {
    let p = |nx: f32, ny: f32| -> Pos2 {
        pos2(
            rect.min.x + (nx / 24.0) * rect.width(),
            rect.min.y + (ny / 24.0) * rect.height(),
        )
    };
    let s = Stroke::new(1.5_f32, color);
    let thin = Stroke::new(1.1_f32, color);

    match kind {
        IconKind::Select => {
            let pts = [
                p(5.0, 3.0),
                p(19.0, 12.0),
                p(13.0, 13.5),
                p(10.5, 20.0),
                p(5.0, 3.0),
            ];
            for w in pts.windows(2) {
                painter.line_segment([w[0], w[1]], s);
            }
        }
        IconKind::WireRoute => {
            painter.circle_stroke(p(5.0, 18.0), rect.width() * 0.08, s);
            painter.circle_stroke(p(19.0, 6.0), rect.width() * 0.08, s);
            painter.line_segment([p(7.0, 18.0), p(11.0, 18.0)], s);
            painter.line_segment([p(11.0, 18.0), p(17.0, 8.0)], s);
            painter.line_segment([p(17.0, 8.0), p(17.0, 6.0)], s);
        }
        IconKind::Via => {
            painter.circle_stroke(p(12.0, 12.0), rect.width() * 0.29, s);
            painter.circle_stroke(p(12.0, 12.0), rect.width() * 0.11, s);
        }
        IconKind::Delete => {
            painter.line_segment([p(4.0, 7.0), p(20.0, 7.0)], s);
            painter.line_segment([p(9.0, 7.0), p(9.0, 4.0)], s);
            painter.line_segment([p(9.0, 4.0), p(15.0, 4.0)], s);
            painter.line_segment([p(15.0, 4.0), p(15.0, 7.0)], s);
            painter.line_segment([p(6.0, 7.0), p(7.0, 20.0)], s);
            painter.line_segment([p(7.0, 20.0), p(17.0, 20.0)], s);
            painter.line_segment([p(17.0, 20.0), p(18.0, 7.0)], s);
            painter.line_segment([p(10.0, 11.0), p(10.0, 17.0)], thin);
            painter.line_segment([p(14.0, 11.0), p(14.0, 17.0)], thin);
        }
        IconKind::Rotate => {
            painter.circle_stroke(p(12.0, 12.0), rect.width() * 0.28, s);
            painter.line_segment([p(19.0, 5.0), p(19.0, 9.0)], s);
            painter.line_segment([p(19.0, 9.0), p(15.0, 9.0)], s);
        }
        IconKind::MirrorH => {
            painter.line_segment([p(12.0, 3.0), p(12.0, 21.0)], thin);
            painter.line_segment([p(4.0, 8.0), p(9.0, 12.0)], s);
            painter.line_segment([p(9.0, 12.0), p(4.0, 16.0)], s);
            painter.line_segment([p(4.0, 16.0), p(4.0, 8.0)], s);
            painter.line_segment([p(20.0, 8.0), p(15.0, 12.0)], s);
            painter.line_segment([p(15.0, 12.0), p(20.0, 16.0)], s);
            painter.line_segment([p(20.0, 16.0), p(20.0, 8.0)], s);
        }
        IconKind::MirrorV => {
            painter.line_segment([p(3.0, 12.0), p(21.0, 12.0)], thin);
            painter.line_segment([p(8.0, 4.0), p(12.0, 9.0)], s);
            painter.line_segment([p(12.0, 9.0), p(16.0, 4.0)], s);
            painter.line_segment([p(8.0, 20.0), p(12.0, 15.0)], s);
            painter.line_segment([p(12.0, 15.0), p(16.0, 20.0)], s);
        }
        IconKind::AlignLeft => {
            painter.line_segment([p(4.0, 4.0), p(4.0, 20.0)], s);
            painter.rect_stroke(
                Rect::from_min_max(p(8.0, 6.0), p(18.0, 10.0)),
                CornerRadius::ZERO,
                thin,
                egui::StrokeKind::Inside,
            );
            painter.rect_stroke(
                Rect::from_min_max(p(8.0, 14.0), p(14.0, 18.0)),
                CornerRadius::ZERO,
                thin,
                egui::StrokeKind::Inside,
            );
        }
        IconKind::AlignRight => {
            painter.line_segment([p(20.0, 4.0), p(20.0, 20.0)], s);
            painter.rect_stroke(
                Rect::from_min_max(p(6.0, 6.0), p(16.0, 10.0)),
                CornerRadius::ZERO,
                thin,
                egui::StrokeKind::Inside,
            );
            painter.rect_stroke(
                Rect::from_min_max(p(10.0, 14.0), p(16.0, 18.0)),
                CornerRadius::ZERO,
                thin,
                egui::StrokeKind::Inside,
            );
        }
        IconKind::AlignTop => {
            painter.line_segment([p(4.0, 4.0), p(20.0, 4.0)], s);
            painter.rect_stroke(
                Rect::from_min_max(p(6.0, 8.0), p(10.0, 18.0)),
                CornerRadius::ZERO,
                thin,
                egui::StrokeKind::Inside,
            );
            painter.rect_stroke(
                Rect::from_min_max(p(14.0, 8.0), p(18.0, 14.0)),
                CornerRadius::ZERO,
                thin,
                egui::StrokeKind::Inside,
            );
        }
        IconKind::AlignBottom => {
            painter.line_segment([p(4.0, 20.0), p(20.0, 20.0)], s);
            painter.rect_stroke(
                Rect::from_min_max(p(6.0, 6.0), p(10.0, 16.0)),
                CornerRadius::ZERO,
                thin,
                egui::StrokeKind::Inside,
            );
            painter.rect_stroke(
                Rect::from_min_max(p(14.0, 10.0), p(18.0, 16.0)),
                CornerRadius::ZERO,
                thin,
                egui::StrokeKind::Inside,
            );
        }
        IconKind::AlignCenterH => {
            painter.line_segment([p(12.0, 4.0), p(12.0, 20.0)], s);
            painter.rect_stroke(
                Rect::from_min_max(p(6.0, 6.0), p(18.0, 10.0)),
                CornerRadius::ZERO,
                thin,
                egui::StrokeKind::Inside,
            );
            painter.rect_stroke(
                Rect::from_min_max(p(8.0, 14.0), p(16.0, 18.0)),
                CornerRadius::ZERO,
                thin,
                egui::StrokeKind::Inside,
            );
        }
        IconKind::AlignCenterV => {
            painter.line_segment([p(4.0, 12.0), p(20.0, 12.0)], s);
            painter.rect_stroke(
                Rect::from_min_max(p(6.0, 6.0), p(10.0, 18.0)),
                CornerRadius::ZERO,
                thin,
                egui::StrokeKind::Inside,
            );
            painter.rect_stroke(
                Rect::from_min_max(p(14.0, 8.0), p(18.0, 16.0)),
                CornerRadius::ZERO,
                thin,
                egui::StrokeKind::Inside,
            );
        }
        IconKind::DistributeH => {
            painter.line_segment([p(5.0, 4.0), p(5.0, 20.0)], s);
            painter.line_segment([p(19.0, 4.0), p(19.0, 20.0)], s);
            painter.rect_stroke(
                Rect::from_min_max(p(10.0, 7.0), p(14.0, 17.0)),
                CornerRadius::ZERO,
                thin,
                egui::StrokeKind::Inside,
            );
        }
        IconKind::DistributeV => {
            painter.line_segment([p(4.0, 5.0), p(20.0, 5.0)], s);
            painter.line_segment([p(4.0, 19.0), p(20.0, 19.0)], s);
            painter.rect_stroke(
                Rect::from_min_max(p(7.0, 10.0), p(17.0, 14.0)),
                CornerRadius::ZERO,
                thin,
                egui::StrokeKind::Inside,
            );
        }
        IconKind::ZoomIn => {
            painter.circle_stroke(p(11.0, 11.0), rect.width() * 0.27, s);
            painter.line_segment([p(16.0, 16.0), p(20.0, 20.0)], s);
            painter.line_segment([p(11.0, 8.0), p(11.0, 14.0)], thin);
            painter.line_segment([p(8.0, 11.0), p(14.0, 11.0)], thin);
        }
        IconKind::ZoomOut => {
            painter.circle_stroke(p(11.0, 11.0), rect.width() * 0.27, s);
            painter.line_segment([p(16.0, 16.0), p(20.0, 20.0)], s);
            painter.line_segment([p(8.0, 11.0), p(14.0, 11.0)], thin);
        }
        IconKind::ZoomFit | IconKind::ZoomSelection => {
            painter.line_segment([p(4.0, 8.0), p(4.0, 4.0)], s);
            painter.line_segment([p(4.0, 4.0), p(8.0, 4.0)], s);
            painter.line_segment([p(16.0, 4.0), p(20.0, 4.0)], s);
            painter.line_segment([p(20.0, 4.0), p(20.0, 8.0)], s);
            painter.line_segment([p(4.0, 16.0), p(4.0, 20.0)], s);
            painter.line_segment([p(4.0, 20.0), p(8.0, 20.0)], s);
            painter.line_segment([p(16.0, 20.0), p(20.0, 20.0)], s);
            painter.line_segment([p(20.0, 20.0), p(20.0, 16.0)], s);
            painter.rect_stroke(
                Rect::from_min_max(p(8.0, 8.0), p(16.0, 16.0)),
                CornerRadius::ZERO,
                thin,
                egui::StrokeKind::Inside,
            );
        }
        IconKind::Undo => {
            painter.line_segment([p(9.0, 14.0), p(4.0, 9.0)], s);
            painter.line_segment([p(4.0, 9.0), p(9.0, 4.0)], s);
            painter.line_segment([p(4.0, 9.0), p(16.0, 9.0)], s);
            painter.line_segment([p(16.0, 9.0), p(18.0, 14.0)], s);
            painter.line_segment([p(18.0, 14.0), p(14.0, 18.0)], s);
        }
        IconKind::Redo => {
            painter.line_segment([p(15.0, 14.0), p(20.0, 9.0)], s);
            painter.line_segment([p(20.0, 9.0), p(15.0, 4.0)], s);
            painter.line_segment([p(20.0, 9.0), p(8.0, 9.0)], s);
            painter.line_segment([p(8.0, 9.0), p(6.0, 14.0)], s);
            painter.line_segment([p(6.0, 14.0), p(10.0, 18.0)], s);
        }
        IconKind::Grid => {
            for gx in [6.0, 12.0, 18.0] {
                for gy in [6.0, 12.0, 18.0] {
                    painter.circle_filled(p(gx, gy), 1.1, color);
                }
            }
        }
        IconKind::Footprint => {
            // Minimalist IC footprint body + copper pads
            painter.rect_stroke(
                Rect::from_min_max(p(6.5, 5.5), p(17.5, 18.5)),
                CornerRadius::same(1),
                s,
                egui::StrokeKind::Middle,
            );
            for py in [7.5, 12.0, 16.5] {
                painter.rect_filled(
                    Rect::from_center_size(p(4.0, py), vec2(2.6, 1.8)),
                    CornerRadius::ZERO,
                    color,
                );
                painter.rect_filled(
                    Rect::from_center_size(p(20.0, py), vec2(2.6, 1.8)),
                    CornerRadius::ZERO,
                    color,
                );
            }
        }
        IconKind::Snap => {
            painter.line_segment([p(6.0, 5.0), p(6.0, 13.0)], s);
            painter.line_segment([p(18.0, 5.0), p(18.0, 13.0)], s);
            painter.line_segment([p(6.0, 13.0), p(9.0, 18.0)], s);
            painter.line_segment([p(9.0, 18.0), p(15.0, 18.0)], s);
            painter.line_segment([p(15.0, 18.0), p(18.0, 13.0)], s);
        }
        IconKind::Drc => {
            painter.line_segment([p(12.0, 3.0), p(19.0, 6.0)], s);
            painter.line_segment([p(19.0, 6.0), p(19.0, 13.0)], s);
            painter.line_segment([p(19.0, 13.0), p(12.0, 20.0)], s);
            painter.line_segment([p(12.0, 20.0), p(5.0, 13.0)], s);
            painter.line_segment([p(5.0, 13.0), p(5.0, 6.0)], s);
            painter.line_segment([p(5.0, 6.0), p(12.0, 3.0)], s);
            painter.line_segment([p(9.0, 12.0), p(11.0, 14.0)], thin);
            painter.line_segment([p(11.0, 14.0), p(15.0, 10.0)], thin);
        }
        IconKind::ExportGerber => {
            painter.line_segment([p(4.0, 15.0), p(4.0, 19.0)], s);
            painter.line_segment([p(4.0, 19.0), p(20.0, 19.0)], s);
            painter.line_segment([p(20.0, 19.0), p(20.0, 15.0)], s);
            painter.line_segment([p(12.0, 15.0), p(12.0, 4.0)], s);
            painter.line_segment([p(8.0, 8.0), p(12.0, 4.0)], s);
            painter.line_segment([p(12.0, 4.0), p(16.0, 8.0)], s);
        }
        IconKind::Save => {
            painter.rect_stroke(
                Rect::from_min_max(p(5.0, 4.0), p(19.0, 20.0)),
                CornerRadius::ZERO,
                s,
                egui::StrokeKind::Inside,
            );
            painter.rect_stroke(
                Rect::from_min_max(p(8.0, 4.0), p(15.0, 9.0)),
                CornerRadius::ZERO,
                thin,
                egui::StrokeKind::Inside,
            );
            painter.rect_stroke(
                Rect::from_min_max(p(8.0, 13.0), p(16.0, 20.0)),
                CornerRadius::ZERO,
                thin,
                egui::StrokeKind::Inside,
            );
        }
        IconKind::Print => {
            painter.rect_stroke(
                Rect::from_min_max(p(6.0, 4.0), p(18.0, 9.0)),
                CornerRadius::ZERO,
                thin,
                egui::StrokeKind::Inside,
            );
            painter.rect_stroke(
                Rect::from_min_max(p(4.0, 9.0), p(20.0, 16.0)),
                CornerRadius::ZERO,
                s,
                egui::StrokeKind::Inside,
            );
            painter.rect_stroke(
                Rect::from_min_max(p(6.0, 14.0), p(18.0, 20.0)),
                CornerRadius::ZERO,
                thin,
                egui::StrokeKind::Inside,
            );
        }
        IconKind::NetLabel => {
            painter.line_segment([p(4.0, 12.0), p(9.0, 7.0)], s);
            painter.line_segment([p(9.0, 7.0), p(20.0, 7.0)], s);
            painter.line_segment([p(20.0, 7.0), p(20.0, 17.0)], s);
            painter.line_segment([p(20.0, 17.0), p(9.0, 17.0)], s);
            painter.line_segment([p(9.0, 17.0), p(4.0, 12.0)], s);
        }
        IconKind::Junction => {
            painter.line_segment([p(4.0, 12.0), p(20.0, 12.0)], thin);
            painter.line_segment([p(12.0, 4.0), p(12.0, 20.0)], thin);
            painter.circle_filled(p(12.0, 12.0), rect.width() * 0.11, color);
        }
        IconKind::Sync => {
            painter.circle_stroke(p(12.0, 12.0), rect.width() * 0.28, s);
            painter.line_segment([p(18.0, 4.0), p(18.0, 8.0)], s);
            painter.line_segment([p(18.0, 8.0), p(14.0, 8.0)], s);
        }
        IconKind::View2d => {
            painter.rect_stroke(
                Rect::from_min_max(p(4.0, 4.0), p(20.0, 20.0)),
                CornerRadius::ZERO,
                s,
                egui::StrokeKind::Inside,
            );
            painter.line_segment([p(4.0, 12.0), p(20.0, 12.0)], thin);
            painter.line_segment([p(12.0, 4.0), p(12.0, 20.0)], thin);
        }
        IconKind::View3d => {
            painter.line_segment([p(12.0, 3.0), p(20.0, 7.5)], s);
            painter.line_segment([p(20.0, 7.5), p(20.0, 16.5)], s);
            painter.line_segment([p(20.0, 16.5), p(12.0, 21.0)], s);
            painter.line_segment([p(12.0, 21.0), p(4.0, 16.5)], s);
            painter.line_segment([p(4.0, 16.5), p(4.0, 7.5)], s);
            painter.line_segment([p(4.0, 7.5), p(12.0, 3.0)], s);
            painter.line_segment([p(4.0, 7.5), p(12.0, 12.0)], thin);
            painter.line_segment([p(12.0, 12.0), p(20.0, 7.5)], thin);
            painter.line_segment([p(12.0, 12.0), p(12.0, 21.0)], thin);
        }
        IconKind::Stackup => {
            painter.line_segment([p(4.0, 7.0), p(12.0, 4.0)], s);
            painter.line_segment([p(12.0, 4.0), p(20.0, 7.0)], s);
            painter.line_segment([p(20.0, 7.0), p(12.0, 10.0)], s);
            painter.line_segment([p(12.0, 10.0), p(4.0, 7.0)], s);
            painter.line_segment([p(4.0, 12.0), p(12.0, 15.0)], thin);
            painter.line_segment([p(12.0, 15.0), p(20.0, 12.0)], thin);
            painter.line_segment([p(4.0, 17.0), p(12.0, 20.0)], thin);
            painter.line_segment([p(12.0, 20.0), p(20.0, 17.0)], thin);
        }
        IconKind::Ground => {
            painter.line_segment([p(12.0, 4.0), p(12.0, 12.0)], s);
            painter.line_segment([p(5.0, 12.0), p(19.0, 12.0)], s);
            painter.line_segment([p(8.0, 16.0), p(16.0, 16.0)], s);
            painter.line_segment([p(10.0, 20.0), p(14.0, 20.0)], s);
        }
        IconKind::NoConnect => {
            painter.line_segment([p(6.0, 6.0), p(18.0, 18.0)], s);
            painter.line_segment([p(18.0, 6.0), p(6.0, 18.0)], s);
        }
        IconKind::Bus => {
            let thick = Stroke::new(2.4_f32, color);
            painter.line_segment([p(4.0, 18.0), p(10.0, 18.0)], thick);
            painter.line_segment([p(10.0, 18.0), p(17.0, 7.0)], thick);
            painter.line_segment([p(17.0, 7.0), p(20.0, 7.0)], thick);
        }
        IconKind::BusEntry => {
            painter.line_segment([p(5.0, 19.0), p(19.0, 5.0)], s);
            painter.line_segment([p(13.0, 5.0), p(19.0, 5.0)], s);
            painter.line_segment([p(19.0, 5.0), p(19.0, 11.0)], s);
        }
        IconKind::Sheet => {
            painter.rect_stroke(
                Rect::from_min_max(p(5.0, 4.0), p(19.0, 20.0)),
                CornerRadius::ZERO,
                s,
                egui::StrokeKind::Inside,
            );
            painter.line_segment([p(9.0, 9.0), p(15.0, 9.0)], thin);
            painter.line_segment([p(9.0, 13.0), p(15.0, 13.0)], thin);
        }
        IconKind::RectShape => {
            painter.rect_stroke(
                Rect::from_min_max(p(4.0, 6.0), p(20.0, 18.0)),
                CornerRadius::ZERO,
                s,
                egui::StrokeKind::Inside,
            );
        }
        IconKind::CircleShape => {
            painter.circle_stroke(p(12.0, 12.0), rect.width() * 0.29, s);
        }
        IconKind::TextTool => {
            painter.line_segment([p(5.0, 6.0), p(19.0, 6.0)], s);
            painter.line_segment([p(12.0, 6.0), p(12.0, 19.0)], s);
            painter.line_segment([p(9.0, 19.0), p(15.0, 19.0)], thin);
        }
        IconKind::HighlightNet => {
            painter.line_segment([p(4.0, 12.0), p(10.0, 12.0)], s);
            painter.line_segment([p(10.0, 12.0), p(13.0, 7.0)], s);
            painter.line_segment([p(13.0, 7.0), p(16.0, 17.0)], s);
            painter.line_segment([p(16.0, 17.0), p(18.0, 12.0)], s);
            painter.line_segment([p(18.0, 12.0), p(20.0, 12.0)], s);
        }
        IconKind::Play => {
            painter.line_segment([p(7.0, 5.0), p(19.0, 12.0)], s);
            painter.line_segment([p(19.0, 12.0), p(7.0, 19.0)], s);
            painter.line_segment([p(7.0, 19.0), p(7.0, 5.0)], s);
        }
        IconKind::Stop => {
            painter.rect_stroke(
                Rect::from_min_max(p(6.0, 6.0), p(18.0, 18.0)),
                CornerRadius::same(1),
                s,
                egui::StrokeKind::Inside,
            );
        }
        IconKind::Build => {
            painter.line_segment([p(5.0, 19.0), p(14.0, 10.0)], s);
            painter.line_segment([p(11.0, 7.0), p(17.0, 13.0)], s);
            painter.line_segment([p(14.0, 4.0), p(20.0, 10.0)], s);
            painter.line_segment([p(11.0, 7.0), p(14.0, 4.0)], s);
            painter.line_segment([p(17.0, 13.0), p(20.0, 10.0)], s);
        }
        IconKind::Bug => {
            painter.circle_stroke(p(12.0, 13.0), rect.width() * 0.22, s);
            painter.line_segment([p(9.0, 7.0), p(15.0, 7.0)], thin);
            painter.line_segment([p(4.0, 11.0), p(7.0, 12.0)], thin);
            painter.line_segment([p(4.0, 16.0), p(7.0, 15.0)], thin);
            painter.line_segment([p(20.0, 11.0), p(17.0, 12.0)], thin);
            painter.line_segment([p(20.0, 16.0), p(17.0, 15.0)], thin);
        }
        IconKind::Flash => {
            painter.line_segment([p(13.0, 3.0), p(6.0, 13.0)], s);
            painter.line_segment([p(6.0, 13.0), p(12.0, 13.0)], s);
            painter.line_segment([p(12.0, 13.0), p(11.0, 21.0)], s);
            painter.line_segment([p(11.0, 21.0), p(18.0, 11.0)], s);
            painter.line_segment([p(18.0, 11.0), p(12.0, 11.0)], s);
        }
        IconKind::Scope => {
            painter.rect_stroke(
                Rect::from_min_max(p(4.0, 5.0), p(20.0, 19.0)),
                CornerRadius::same(2),
                thin,
                egui::StrokeKind::Inside,
            );
            painter.line_segment([p(6.0, 13.0), p(9.0, 13.0)], s);
            painter.line_segment([p(9.0, 13.0), p(11.0, 8.0)], s);
            painter.line_segment([p(11.0, 8.0), p(14.0, 16.0)], s);
            painter.line_segment([p(14.0, 16.0), p(16.0, 12.0)], s);
            painter.line_segment([p(16.0, 12.0), p(18.0, 12.0)], s);
        }
        IconKind::Plugin => {
            painter.rect_stroke(
                Rect::from_min_max(p(5.0, 7.0), p(19.0, 19.0)),
                CornerRadius::same(2),
                s,
                egui::StrokeKind::Inside,
            );
            painter.line_segment([p(9.0, 7.0), p(9.0, 4.0)], s);
            painter.line_segment([p(15.0, 7.0), p(15.0, 4.0)], s);
            painter.line_segment([p(9.0, 13.0), p(15.0, 13.0)], thin);
            painter.line_segment([p(12.0, 10.0), p(12.0, 16.0)], thin);
        }
        IconKind::NewFile => {
            painter.rect_stroke(
                Rect::from_min_max(p(5.0, 4.0), p(18.0, 20.0)),
                CornerRadius::ZERO,
                thin,
                egui::StrokeKind::Inside,
            );
            painter.line_segment([p(11.5, 9.0), p(11.5, 15.0)], s);
            painter.line_segment([p(8.5, 12.0), p(14.5, 12.0)], s);
        }
        IconKind::Reset => {
            painter.line_segment([p(18.0, 12.0), p(15.0, 6.0)], s);
            painter.line_segment([p(15.0, 6.0), p(8.0, 6.0)], s);
            painter.line_segment([p(8.0, 6.0), p(5.0, 12.0)], s);
            painter.line_segment([p(5.0, 12.0), p(8.0, 18.0)], s);
            painter.line_segment([p(8.0, 18.0), p(16.0, 18.0)], s);
            painter.line_segment([p(18.0, 12.0), p(15.0, 12.0)], s);
        }
    }
}
