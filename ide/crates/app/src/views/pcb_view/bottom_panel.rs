use super::*;

impl PcbView {
    /// Render Bottom Panel (Problems-style KiCad DRC Table and Gerber Export Drawer)
    pub(super) fn render_bottom_panel(ui: &mut Ui, state: &mut PcbViewState) {
        ui.horizontal(|ui| {
            if state.drc_has_run {
                let err_count = state
                    .drc_violations
                    .iter()
                    .filter(|v| v.severity != "warning")
                    .count();
                let warn_count = state
                    .drc_violations
                    .iter()
                    .filter(|v| v.severity == "warning")
                    .count();

                ui.label(
                    RichText::new("PROBLEMS — KiCad DRC")
                        .strong()
                        .color(MatteBlackTheme::TEXT_1),
                );
                ui.separator();

                let tabs = [
                    (
                        PcbDrcFilter::All,
                        format!("All ({})", state.drc_violations.len()),
                        MatteBlackTheme::TEXT_1,
                    ),
                    (
                        PcbDrcFilter::Errors,
                        format!("Errors ({})", err_count),
                        if err_count > 0 {
                            MatteBlackTheme::ERR_TEXT
                        } else {
                            MatteBlackTheme::TEXT_2
                        },
                    ),
                    (
                        PcbDrcFilter::Warnings,
                        format!("Warnings ({})", warn_count),
                        if warn_count > 0 {
                            MatteBlackTheme::WARN_TEXT
                        } else {
                            MatteBlackTheme::TEXT_2
                        },
                    ),
                ];
                for (filter, label, color) in tabs {
                    let selected = state.drc_filter == filter;
                    if ui
                        .selectable_label(selected, RichText::new(label).color(color))
                        .clicked()
                    {
                        state.drc_filter = filter;
                    }
                }
                ui.separator();
                ui.add(
                    egui::TextEdit::singleline(&mut state.drc_search_query)
                        .hint_text("Filter DRC violations...")
                        .desired_width(160.0),
                );
            }

            if state.show_gerber_dialog {
                ui.separator();
                ui.label(
                    RichText::new("Manufacturing Export (KiCad RS-274X & Excellon)")
                        .strong()
                        .color(MatteBlackTheme::TEXT_PRIMARY),
                );
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("✕ Close Panel").clicked() {
                    state.drc_has_run = false;
                    state.show_gerber_dialog = false;
                }
            });
        });
        ui.separator();

        if let KiCadStatus::NotInstalled {
            download_url,
            message,
        } = &state.kicad_status
        {
            if !message.contains("Detecting") {
                ui.group(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("⚠ {}", message))
                                .color(MatteBlackTheme::WARN_TEXT)
                                .strong(),
                        );
                        ui.hyperlink_to("Download KiCad", *download_url);
                    });
                });
            }
        }

        if state.show_gerber_dialog {
            ui.horizontal(|ui| {
                if ui.button("Verify Gerber Geometry (Round-Trip)").clicked() {
                    let (verified_layers, total_prims) =
                        Self::verify_exported_gerbers(&state.exported_gerber_files);
                    if verified_layers > 0 {
                        state.gerber_verify_success = true;
                        state.gerber_verify_message = Some(format!(
                            "✓ RS-274X Verification Passed: Parsed {} primitive(s) across {} KiCad Gerber layer(s)",
                            total_prims, verified_layers
                        ));
                    } else {
                        state.gerber_verify_success = false;
                        state.gerber_verify_message = Some(
                            "No RS-274X Gerber (.gbr/.gtl/.gbl) files available to verify.".into(),
                        );
                    }
                }
            });

            if let Some(msg) = &state.gerber_verify_message {
                let col = if state.gerber_verify_success {
                    MatteBlackTheme::STATUS_OK_TEXT
                } else {
                    MatteBlackTheme::STATUS_ERROR_TEXT
                };
                ui.group(|ui| {
                    ui.label(RichText::new(msg).color(col).strong());
                });
            }

            Self::present_files(
                ui,
                &state.exported_file_paths,
                &state.exported_gerber_files,
                state.export_output_dir.as_ref(),
            );
            ui.separator();
        }

        if state.drc_has_run {
            let q = state.drc_search_query.to_lowercase();
            let filtered: Vec<(usize, &DrcViolation)> = state
                .drc_violations
                .iter()
                .enumerate()
                .filter(|(_, v)| match state.drc_filter {
                    PcbDrcFilter::All => true,
                    PcbDrcFilter::Errors => v.severity != "warning",
                    PcbDrcFilter::Warnings => v.severity == "warning",
                })
                .filter(|(_, v)| {
                    q.is_empty()
                        || v.rule_name.to_lowercase().contains(&q)
                        || v.description.to_lowercase().contains(&q)
                        || v.net_name.to_lowercase().contains(&q)
                })
                .collect();

            if filtered.is_empty() {
                ui.vertical_centered(|ui| {
                    ui.add_space(MatteBlackTheme::SPACE_8);
                    ui.label(
                        RichText::new(
                            "✓ No Design Rule Violations Found! Board is production clean.",
                        )
                        .color(MatteBlackTheme::OK_TEXT)
                        .strong(),
                    );
                });
            } else {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    egui::Grid::new("drc_violations_grid")
                        .striped(true)
                        .min_col_width(80.0)
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new("Severity")
                                    .strong()
                                    .color(MatteBlackTheme::TEXT_PRIMARY),
                            );
                            ui.label(
                                RichText::new("Rule Name")
                                    .strong()
                                    .color(MatteBlackTheme::TEXT_PRIMARY),
                            );
                            ui.label(
                                RichText::new("Net")
                                    .strong()
                                    .color(MatteBlackTheme::TEXT_PRIMARY),
                            );
                            ui.label(
                                RichText::new("Location (X, Y)")
                                    .strong()
                                    .color(MatteBlackTheme::TEXT_PRIMARY),
                            );
                            ui.label(
                                RichText::new("Measured")
                                    .strong()
                                    .color(MatteBlackTheme::TEXT_PRIMARY),
                            );
                            ui.label(
                                RichText::new("Required")
                                    .strong()
                                    .color(MatteBlackTheme::TEXT_PRIMARY),
                            );
                            ui.label(
                                RichText::new("Description")
                                    .strong()
                                    .color(MatteBlackTheme::TEXT_PRIMARY),
                            );
                            ui.end_row();

                            for (idx, v) in filtered {
                                let is_selected = state.selected_violation_idx == Some(idx);
                                if v.severity == "warning" {
                                    ui.label(
                                        RichText::new("⚡ Warning")
                                            .color(MatteBlackTheme::WARN_TEXT),
                                    );
                                } else {
                                    ui.label(
                                        RichText::new("⚠ Error").color(MatteBlackTheme::ERR_TEXT),
                                    );
                                }
                                if ui.selectable_label(is_selected, &v.rule_name).clicked() {
                                    state.selected_violation_idx = Some(idx);
                                    state.pending_zoom_to_violation = Some(idx);
                                    state.status_message = format!(
                                        "Centered canvas on DRC violation '{}' at ({:.2}, {:.2}) mm",
                                        v.rule_name, v.location.0, v.location.1
                                    );
                                }
                                ui.label(&v.net_name);
                                if ui
                                    .selectable_label(
                                        is_selected,
                                        format!("({:.2}, {:.2}) mm", v.location.0, v.location.1),
                                    )
                                    .on_hover_text("Click to pan and zoom canvas to violation coordinates")
                                    .clicked()
                                {
                                    state.selected_violation_idx = Some(idx);
                                    state.pending_zoom_to_violation = Some(idx);
                                    state.status_message = format!(
                                        "Centered canvas on DRC violation at ({:.2}, {:.2}) mm",
                                        v.location.0, v.location.1
                                    );
                                }
                                ui.label(format!("{:.3} mm", v.actual_value));
                                ui.label(format!("{:.3} mm", v.required_value));
                                ui.label(&v.description);
                                ui.end_row();
                            }
                        });
                });
            }
        }
    }
}
