//! Additive KiCad interoperability inspector for the PCB Design workspace.
//!
//! This module only reads existing [`PcbViewState`] data and exposes
//! `.kicad_mod` import plus a project-bundle export. It deliberately does not
//! touch the mature DRC, Gerber, routing, or layer tool paths.

use super::*;
use core_pcb::{export_kicad_pcb, export_kicad_project, export_kicad_sch, parse_kicad_mod};

impl PcbView {
    /// Render the collapsible KiCad Inspector group in the PCB left panel.
    ///
    /// Shows CLI status, board/net statistics, project bundle export, and a
    /// `.kicad_mod` footprint import preview.
    pub(super) fn render_kicad_inspector(
        ui: &mut Ui,
        state: &mut PcbViewState,
        schematic: Option<&SchematicDocument>,
    ) {
        egui::CollapsingHeader::new(
            RichText::new("KiCad Inspector")
                .strong()
                .color(MatteBlackTheme::TEXT_PRIMARY),
        )
        .id_salt("pcb_kicad_inspector")
        .default_open(false)
        .show(ui, |ui| {
            // Probe the external CLI once, lazily, the first time the inspector opens.
            if !state.kicad_detected {
                state.kicad_status = KiCadCli::detect();
                state.kicad_detected = true;
            }
            Self::render_kicad_cli_status(ui, state);
            ui.separator();
            Self::render_kicad_board_summary(ui, state);
            ui.separator();
            Self::render_kicad_project_export(ui, state, schematic);
            ui.separator();
            Self::render_kicad_footprint_import(ui, state);
        });
    }

    /// Render detected `kicad-cli` status with a manual re-detect action.
    fn render_kicad_cli_status(ui: &mut Ui, state: &mut PcbViewState) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("kicad-cli")
                    .size(11.0)
                    .color(MatteBlackTheme::TEXT_SECONDARY),
            );
            match &state.kicad_status {
                KiCadStatus::Available { version, .. } => {
                    ui.label(
                        RichText::new(format!("v{}", version))
                            .size(11.0)
                            .color(MatteBlackTheme::OK_TEXT),
                    );
                }
                KiCadStatus::NotInstalled { .. } => {
                    ui.label(
                        RichText::new("not found")
                            .size(11.0)
                            .color(MatteBlackTheme::WARN_TEXT),
                    );
                }
            }
            if ui
                .small_button("Re-detect")
                .on_hover_text("Re-run KiCad CLI discovery on this machine")
                .clicked()
            {
                state.kicad_status = KiCadCli::detect();
                state.kicad_detected = true;
                state.status_message = match &state.kicad_status {
                    KiCadStatus::Available { version, .. } => {
                        format!("KiCad CLI {} detected", version)
                    }
                    KiCadStatus::NotInstalled { .. } => {
                        "KiCad CLI not found; install it from kicad.org".into()
                    }
                };
            }
        });

        match &state.kicad_status {
            KiCadStatus::Available { binary_path, .. } => {
                ui.label(
                    RichText::new(binary_path.display().to_string())
                        .monospace()
                        .size(9.5)
                        .color(MatteBlackTheme::TEXT_DISABLED),
                );
            }
            KiCadStatus::NotInstalled {
                message,
                download_url,
            } => {
                ui.label(
                    RichText::new(message.as_str())
                        .size(9.5)
                        .color(MatteBlackTheme::TEXT_DISABLED),
                );
                ui.hyperlink_to("Download KiCad", *download_url);
            }
        }
    }

    /// Render a compact read-only summary of board, net, and DRC state.
    fn render_kicad_board_summary(ui: &mut Ui, state: &PcbViewState) {
        let pad_count: usize = state.board.footprints.iter().map(|fp| fp.pads.len()).sum();
        let mut nets: std::collections::BTreeSet<&str> = std::collections::BTreeSet::new();
        for fp in &state.board.footprints {
            for pad in &fp.pads {
                if let Some(net) = pad.net.as_deref() {
                    nets.insert(net);
                }
            }
        }
        for trace in &state.board.traces {
            nets.insert(trace.net.as_str());
        }
        for via in &state.board.vias {
            nets.insert(via.net.as_str());
        }

        ui.label(
            RichText::new("Board summary")
                .strong()
                .size(11.0)
                .color(MatteBlackTheme::TEXT_PRIMARY),
        );
        ui.label(
            RichText::new(format!(
                "{} footprints · {} pads · {} nets",
                state.board.footprints.len(),
                pad_count,
                nets.len()
            ))
            .size(10.0)
            .color(MatteBlackTheme::TEXT_SECONDARY),
        );
        ui.label(
            RichText::new(format!(
                "{} traces · {} vias · {} unrouted",
                state.board.traces.len(),
                state.board.vias.len(),
                state.board.ratsnest.len()
            ))
            .size(10.0)
            .color(MatteBlackTheme::TEXT_SECONDARY),
        );

        if state.drc_has_run {
            let errors = state
                .drc_violations
                .iter()
                .filter(|v| v.severity != "warning")
                .count();
            let warnings = state.drc_violations.len().saturating_sub(errors);
            let (color, text) = if errors == 0 {
                (
                    MatteBlackTheme::OK_TEXT,
                    format!("DRC clean ({} warning(s))", warnings),
                )
            } else {
                (
                    MatteBlackTheme::ERR_TEXT,
                    format!("DRC: {} error(s), {} warning(s)", errors, warnings),
                )
            };
            ui.label(RichText::new(text).size(10.0).color(color));
        } else {
            ui.label(
                RichText::new("DRC not run")
                    .size(10.0)
                    .color(MatteBlackTheme::TEXT_DISABLED),
            );
        }
    }

    /// Write `.kicad_pro`, `.kicad_pcb`, and `.kicad_sch` into a temp bundle.
    fn render_kicad_project_export(
        ui: &mut Ui,
        state: &mut PcbViewState,
        schematic: Option<&SchematicDocument>,
    ) {
        if ui
            .small_button("Export KiCad Project Bundle")
            .on_hover_text("Write .kicad_pro, .kicad_pcb and .kicad_sch to a temp folder")
            .clicked()
        {
            let dir = std::env::temp_dir().join("embedded_studio_kicad_export");
            match std::fs::create_dir_all(&dir) {
                Ok(()) => {
                    let project_name = state.studio_project.project_name.clone();
                    let mut written = 0usize;
                    let mut errors: Vec<String> = Vec::new();

                    let pro_path = dir.join(format!("{}.kicad_pro", project_name));
                    match std::fs::write(&pro_path, export_kicad_project(&project_name)) {
                        Ok(()) => written += 1,
                        Err(e) => errors.push(format!("kicad_pro: {}", e)),
                    }

                    let pcb_path = dir.join("board.kicad_pcb");
                    match std::fs::write(&pcb_path, export_kicad_pcb(&state.board)) {
                        Ok(()) => written += 1,
                        Err(e) => errors.push(format!("kicad_pcb: {}", e)),
                    }

                    if let Some(sch) = schematic {
                        let sch_path = dir.join("board.kicad_sch");
                        match std::fs::write(&sch_path, export_kicad_sch(sch)) {
                            Ok(()) => written += 1,
                            Err(e) => errors.push(format!("kicad_sch: {}", e)),
                        }
                    }

                    state.kicad_bundle_dir = Some(dir.clone());
                    state.status_message = if errors.is_empty() {
                        format!(
                            "Exported {} KiCad project file(s) to {}",
                            written,
                            dir.display()
                        )
                    } else {
                        format!(
                            "Exported {} file(s) to {} ({} error(s): {})",
                            written,
                            dir.display(),
                            errors.len(),
                            errors.join("; ")
                        )
                    };
                }
                Err(e) => {
                    state.status_message = format!("Could not create KiCad export folder: {}", e);
                }
            }
        }

        if let Some(dir) = &state.kicad_bundle_dir {
            ui.label(
                RichText::new(dir.display().to_string())
                    .monospace()
                    .size(9.5)
                    .color(MatteBlackTheme::TEXT_DISABLED),
            );
        }

        if let KiCadStatus::Available { binary_path, .. } = &state.kicad_status {
            let cli_path = binary_path.clone();
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                if let Some(sch) = schematic {
                    if ui
                        .small_button("Run ERC")
                        .on_hover_text("Run kicad-cli schematic Electrical Rules Check")
                        .clicked()
                    {
                        if let Ok(cli) = KiCadCli::new(cli_path.clone()) {
                            let dir = std::env::temp_dir().join("embedded_studio_kicad_export");
                            let _ = std::fs::create_dir_all(&dir);
                            let sch_path = dir.join("board.kicad_sch");
                            let erc_path = dir.join("erc_report.json");
                            if std::fs::write(&sch_path, export_kicad_sch(sch)).is_ok() {
                                match cli.run_erc(&sch_path, &erc_path) {
                                    Ok(raw) => {
                                        state.kicad_bundle_dir = Some(dir);
                                        state.status_message = format!(
                                            "KiCad ERC finished ({} bytes) -> erc_report.json",
                                            raw.len()
                                        );
                                    }
                                    Err(e) => {
                                        state.status_message = format!("KiCad ERC failed: {}", e);
                                    }
                                }
                            }
                        }
                    }
                    if ui
                        .small_button("Netlist .xml")
                        .on_hover_text("Export KiCad XML netlist from schematic")
                        .clicked()
                    {
                        if let Ok(cli) = KiCadCli::new(cli_path.clone()) {
                            let dir = std::env::temp_dir().join("embedded_studio_kicad_export");
                            let _ = std::fs::create_dir_all(&dir);
                            let sch_path = dir.join("board.kicad_sch");
                            let net_path = dir.join("board_netlist.xml");
                            if std::fs::write(&sch_path, export_kicad_sch(sch)).is_ok() {
                                match cli.export_netlist(&sch_path, &net_path) {
                                    Ok(_) => {
                                        state.kicad_bundle_dir = Some(dir);
                                        state.status_message =
                                            "Exported KiCad netlist -> board_netlist.xml".into();
                                    }
                                    Err(e) => {
                                        state.status_message =
                                            format!("KiCad netlist export failed: {}", e);
                                    }
                                }
                            }
                        }
                    }
                }
                if ui
                    .small_button("Pick & Place .pos")
                    .on_hover_text("Export KiCad placement file via kicad-cli pcb export pos")
                    .clicked()
                {
                    if let Ok(cli) = KiCadCli::new(cli_path.clone()) {
                        let dir = std::env::temp_dir().join("embedded_studio_kicad_export");
                        let _ = std::fs::create_dir_all(&dir);
                        let pcb_path = dir.join("board.kicad_pcb");
                        let pos_path = dir.join("board_cpl.pos");
                        if std::fs::write(&pcb_path, export_kicad_pcb(&state.board)).is_ok() {
                            match cli.export_pos(&pcb_path, &pos_path) {
                                Ok(_) => {
                                    state.kicad_bundle_dir = Some(dir);
                                    state.status_message =
                                        "Exported KiCad Pick & Place -> board_cpl.pos".into();
                                }
                                Err(e) => {
                                    state.status_message =
                                        format!("KiCad POS export failed: {}", e);
                                }
                            }
                        }
                    }
                }
                if ui
                    .small_button("3D STEP .step")
                    .on_hover_text("Export 3D CAD STEP model via kicad-cli pcb export step")
                    .clicked()
                {
                    if let Ok(cli) = KiCadCli::new(cli_path) {
                        let dir = std::env::temp_dir().join("embedded_studio_kicad_export");
                        let _ = std::fs::create_dir_all(&dir);
                        let pcb_path = dir.join("board.kicad_pcb");
                        let step_path = dir.join("board_3d.step");
                        if std::fs::write(&pcb_path, export_kicad_pcb(&state.board)).is_ok() {
                            match cli.export_step(&pcb_path, &step_path) {
                                Ok(_) => {
                                    state.kicad_bundle_dir = Some(dir);
                                    state.status_message =
                                        "Exported KiCad 3D STEP -> board_3d.step".into();
                                }
                                Err(e) => {
                                    state.status_message =
                                        format!("KiCad STEP export failed: {}", e);
                                }
                            }
                        }
                    }
                }
            });
        }
    }

    /// Parse a `.kicad_mod` paste buffer, preview it, and optionally place it.
    fn render_kicad_footprint_import(ui: &mut Ui, state: &mut PcbViewState) {
        ui.label(
            RichText::new("Import .kicad_mod footprint")
                .strong()
                .size(11.0)
                .color(MatteBlackTheme::TEXT_PRIMARY),
        );
        ui.add(
            egui::TextEdit::multiline(&mut state.kicad_import_text)
                .hint_text("(footprint \"MyPart\" (pad \"1\" smd rect ...))")
                .code_editor()
                .desired_rows(4)
                .desired_width(f32::INFINITY),
        );

        ui.horizontal(|ui| {
            let can_parse = !state.kicad_import_text.trim().is_empty();
            if ui
                .add_enabled(can_parse, egui::Button::new("Parse & Preview").small())
                .clicked()
            {
                match parse_kicad_mod(&state.kicad_import_text) {
                    Ok(fp) => {
                        state.kicad_preview_footprint = Some(fp);
                        state.kicad_error = None;
                        state.status_message = "Parsed KiCad footprint preview".into();
                    }
                    Err(e) => {
                        state.kicad_preview_footprint = None;
                        state.kicad_error = Some(e);
                    }
                }
            }
            if ui.small_button("Clear").clicked() {
                state.kicad_import_text.clear();
                state.kicad_preview_footprint = None;
                state.kicad_error = None;
            }
        });

        if let Some(err) = &state.kicad_error {
            ui.label(
                RichText::new(err.as_str())
                    .size(10.0)
                    .color(MatteBlackTheme::ERR_TEXT),
            );
        }

        if let Some(preview) = state.kicad_preview_footprint.clone() {
            ui.label(
                RichText::new(Self::kicad_import_summary(&preview))
                    .size(10.0)
                    .color(MatteBlackTheme::TEXT_SECONDARY),
            );
            if ui
                .small_button("Place on Board")
                .on_hover_text("Add the parsed footprint at the board centre")
                .clicked()
            {
                let next_num = state.board.footprints.len() + 1;
                let mut placed = preview;
                placed.ref_des = format!("FP{}", next_num);
                placed.pos_x = state.board.outline.width / 2.0;
                placed.pos_y = state.board.outline.height / 2.0;
                let id = state.board.add_footprint(placed);
                state.selected_footprint_id = Some(id);
                state.selected_footprint_ids = vec![id];
                state.right_panel_tab = RightPanelTab::Selection;
                state.status_message = format!("Placed imported KiCad footprint FP{}", next_num);
            }
        }
    }

    /// One-line description of a parsed footprint used by the import preview.
    pub(super) fn kicad_import_summary(fp: &PcbFootprint) -> String {
        let through_hole = fp
            .pads
            .iter()
            .filter(|pad| matches!(pad.pad_type, PadType::ThroughHole { .. }))
            .count();
        format!(
            "{} · {} pad(s) · {} through-hole",
            fp.package_name,
            fp.pads.len(),
            through_hole
        )
    }
}
