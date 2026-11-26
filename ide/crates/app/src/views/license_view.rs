use crate::license::{
    LicenseDialogState, LicenseTab, EULA_DOCUMENT, EXPORT_DOCUMENT, NOTICES_DOCUMENT,
    PRIVACY_DOCUMENT,
};
use crate::theme::{MatteBlackTheme, Theme};
use egui::{Align, Button, Layout, RichText, Stroke, Ui};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LicenseActionResult {
    None,
    Accepted,
    Declined,
    Closed,
}

pub struct LicenseView;

impl LicenseView {
    pub fn render(ui: &mut Ui, state: &mut LicenseDialogState) -> LicenseActionResult {
        let mut result = LicenseActionResult::None;

        ui.vertical(|ui| {
            // Header
            ui.horizontal(|ui| {
                ui.colored_label(MatteBlackTheme::ACCENT_TEXT, "⚖");
                let title = if state.is_read_only_viewer {
                    "Embedded Studio - Licenses, Notices & Privacy"
                } else {
                    "Embedded Studio - License Agreement & Terms of Service"
                };
                ui.label(RichText::new(title).size(16.0).color(MatteBlackTheme::TEXT_0).strong());
            });

            if !state.is_read_only_viewer {
                ui.colored_label(
                    MatteBlackTheme::TEXT_1,
                    "Please review and accept the terms below before accessing the Embedded Studio Workbench.",
                );
            }
            ui.add_space(4.0);
            ui.separator();

            // Navigation Tabs
            ui.horizontal(|ui| {
                if ui.selectable_label(state.active_tab == LicenseTab::Eula, "📄 License Agreement (EULA)").clicked() {
                    state.active_tab = LicenseTab::Eula;
                }
                if ui.selectable_label(state.active_tab == LicenseTab::ThirdPartyNotices, "📦 Third-Party Notices").clicked() {
                    state.active_tab = LicenseTab::ThirdPartyNotices;
                }
                if ui.selectable_label(state.active_tab == LicenseTab::Privacy, "🔒 Privacy & Data Handling").clicked() {
                    state.active_tab = LicenseTab::Privacy;
                }
                if ui.selectable_label(state.active_tab == LicenseTab::ExportNotice, "⚡ Hardware & Export Safety").clicked() {
                    state.active_tab = LicenseTab::ExportNotice;
                }
            });

            ui.separator();
            ui.add_space(4.0);

            let active_doc = match state.active_tab {
                LicenseTab::Eula => EULA_DOCUMENT,
                LicenseTab::ThirdPartyNotices => NOTICES_DOCUMENT,
                LicenseTab::Privacy => PRIVACY_DOCUMENT,
                LicenseTab::ExportNotice => EXPORT_DOCUMENT,
            };

            // Document View Area (Large, readable scrollable panel)
            let scroll_output = egui::ScrollArea::vertical()
                .id_salt("license_doc_scroll_area")
                .auto_shrink([false, false])
                .max_height(ui.available_height() - 52.0)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    ui.label(
                        RichText::new(active_doc)
                            .size(12.5)
                            .color(MatteBlackTheme::TEXT_0)
                            .monospace(),
                    );
                });

            // Scroll position tracking for EULA tab
            if state.active_tab == LicenseTab::Eula && !state.has_scrolled_to_bottom {
                let inner_h = scroll_output.inner_rect.height();
                let content_h = scroll_output.content_size.y;
                let offset_y = scroll_output.state.offset.y;

                if content_h <= inner_h || (offset_y + inner_h >= content_h - 25.0) {
                    state.has_scrolled_to_bottom = true;
                }
            }

            ui.add_space(6.0);
            ui.separator();
            ui.add_space(4.0);

            // Action Buttons
            ui.horizontal(|ui| {
                if state.is_read_only_viewer {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button(RichText::new("Close").color(MatteBlackTheme::TEXT_0)).clicked() {
                            result = LicenseActionResult::Closed;
                        }
                    });
                } else {
                    // Status banner on left
                    if state.has_scrolled_to_bottom {
                        ui.colored_label(
                            MatteBlackTheme::OK,
                            "✔ Agreement read to end. You may accept to continue.",
                        );
                    } else {
                        ui.colored_label(
                            MatteBlackTheme::TEXT_2,
                            "⬇ Please scroll to the end of the agreement to enable acceptance.",
                        );
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        // Accept Button (enabled only after scrolling to bottom)
                        let accept_btn = Button::new(
                            RichText::new("I Accept")
                                .strong()
                                .color(MatteBlackTheme::best_on_color(MatteBlackTheme::ACCENT_FILL)),
                        )
                        .fill(MatteBlackTheme::ACCENT_FILL);

                        let accept_response = ui.add_enabled(state.has_scrolled_to_bottom, accept_btn);
                        if accept_response.clicked() {
                            result = LicenseActionResult::Accepted;
                        }

                        ui.add_space(8.0);

                        // Decline Button
                        let decline_btn = Button::new(RichText::new("Decline").color(Theme::text_secondary()))
                            .fill(Theme::button_secondary_bg())
                            .stroke(Stroke::new(1.0_f32, Theme::border()));

                        if ui.add(decline_btn).clicked() {
                            state.was_declined = true;
                            result = LicenseActionResult::Declined;
                        }
                    });
                }
            });
        });

        result
    }
}
