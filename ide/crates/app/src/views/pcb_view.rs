//! Professional Multi-Layer PCB Design & Layout Workbench.
//!
//! Provides manual trace routing, multi-layer stackup configuration (2, 4, 6 layers),
//! IPC-7351 & KiCad footprint management, MCU footprint synthesis with real pin roles,
//! hierarchical multi-document project tree, 2D alignment/distribution tools,
//! scoped 3D board view with dimensional extruded bodies, live ratsnest calculation,
//! real physical DRC verification, and RS-274X Gerber & Excellon export.

use crate::theme::{MatteBlackTheme, Theme};
use core_pcb::{
    export_kicad_pcb, export_kicad_sch, generate_capacitor_0603, generate_mcu_footprint,
    generate_resistor_0603, generate_soic8, parse_kicad_mod, sync_multi_sheet_to_board,
    sync_schematic_to_board, AlignMode, BomDocument, CuratedLibrary, DistributeMode, DrcViolation,
    GerberParser, KiCadCli, KiCadStatus, PadShape, PadType, PcbAlignmentEngine, PcbBoard,
    PcbFootprint, PcbLayer, Point2D, SharedLibrary, StackupDefinition,
};

use core_project::StudioProject;
use core_simulation::components::McuConfig;
use core_simulation::schematic::{MultiSheetSchematic, SchematicDocument};
use egui::{pos2, vec2, Align, CornerRadius, Key, Layout, Pos2, Rect, RichText, Sense, Stroke, Ui};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PcbTool {
    Select,
    RouteTrace,
    PlaceVia,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeftPanelTab {
    Projects,
    Schematic,
    FootprintLib,
    SymbolLib,
    BoardStats,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PcbDrcFilter {
    All,
    Errors,
    Warnings,
}

#[derive(Debug, Clone)]
pub struct PcbViewState {
    pub board: PcbBoard,
    pub studio_project: StudioProject,
    pub multi_sheet: MultiSheetSchematic,
    pub selected_footprint_id: Option<usize>,
    pub selected_footprint_ids: Vec<usize>, // Multi-selection for alignment / distribution
    pub selected_pad: Option<(usize, String)>, // (footprint_id, pad_number)
    pub dragging_footprint_id: Option<usize>,
    pub drag_start_mouse_pos: Option<Point2D>,
    pub drag_start_fp_pos: Option<Point2D>,
    pub active_tool: PcbTool,
    pub left_panel_tab: LeftPanelTab,

    // Routing state
    pub routing_active: bool,
    pub route_start_point: Option<Point2D>,
    pub route_current_net: Option<String>,
    pub route_via_mode: bool,

    // Properties panel move-to
    pub move_to_x: f64,
    pub move_to_y: f64,

    // 3D View
    pub view_3d_mode: bool,
    pub orbit_azimuth: f32,   // Degrees (default: 45°)
    pub orbit_elevation: f32, // Degrees (default: 35°)
    pub show_stackup_dialog: bool,

    // BOM
    pub bom_doc: Option<BomDocument>,

    // KiCad import & CLI status
    pub kicad_import_text: String,
    pub kicad_preview_footprint: Option<PcbFootprint>,
    pub kicad_error: Option<String>,
    pub kicad_status: KiCadStatus,

    // DRC (KiCad CLI authoritative)
    pub drc_violations: Vec<DrcViolation>,
    pub drc_has_run: bool,
    pub selected_violation_idx: Option<usize>,
    pub drc_filter: PcbDrcFilter,
    pub drc_search_query: String,

    // Gerber / Drill export
    pub show_gerber_dialog: bool,
    pub exported_gerber_files: HashMap<String, String>,
    pub exported_file_paths: Vec<std::path::PathBuf>,
    pub export_output_dir: Option<std::path::PathBuf>,
    pub gerber_verify_message: Option<String>,
    pub gerber_verify_success: bool,

    // Multi-layer via & net label visibility
    pub via_target_layer: PcbLayer,
    pub show_net_labels: bool,

    // Canvas viewport
    pub pan_offset: egui::Vec2,
    pub zoom_scale: f32, // pixels per mm (default: 8.0)
    pub needs_auto_fit: bool,
    pub show_minimap: bool,
    pub status_message: String,
}

impl Default for PcbViewState {
    fn default() -> Self {
        let mut board = PcbBoard::new(100.0, 80.0);
        let studio_project = StudioProject::new_nucleo_demo("Nucleo_Sensor_Node", None);
        let multi_sheet = MultiSheetSchematic::new_nucleo_demo();

        // Populate board from multi-sheet schematic
        sync_multi_sheet_to_board(&multi_sheet, &mut board, None);

        // Assign some default realistic placement for demonstration
        if let Some(u1) = board.footprints.iter_mut().find(|f| f.ref_des == "U1") {
            u1.pos_x = 55.0;
            u1.pos_y = 42.0;
        }
        if let Some(u2) = board.footprints.iter_mut().find(|f| f.ref_des == "U2") {
            u2.pos_x = 82.0;
            u2.pos_y = 22.0;
        }
        if let Some(u3) = board.footprints.iter_mut().find(|f| f.ref_des == "U3") {
            u3.pos_x = 22.0;
            u3.pos_y = 22.0;
        }
        if let Some(r1) = board.footprints.iter_mut().find(|f| f.ref_des == "R1") {
            r1.pos_x = 25.0;
            r1.pos_y = 42.0;
        }
        if let Some(r2) = board.footprints.iter_mut().find(|f| f.ref_des == "R2") {
            r2.pos_x = 25.0;
            r2.pos_y = 56.0;
        }
        if let Some(c1) = board.footprints.iter_mut().find(|f| f.ref_des == "C1") {
            c1.pos_x = 15.0;
            c1.pos_y = 30.0;
        }
        if let Some(c2) = board.footprints.iter_mut().find(|f| f.ref_des == "C2") {
            c2.pos_x = 30.0;
            c2.pos_y = 30.0;
        }
        if let Some(d1) = board.footprints.iter_mut().find(|f| f.ref_des == "D1") {
            d1.pos_x = 25.0;
            d1.pos_y = 66.0;
        }

        // Add standard 4-layer routing traces and vias
        board.add_trace(
            "VCC_3V3",
            PcbLayer::TopCopper,
            Point2D::new(22.0, 22.0),
            Point2D::new(45.0, 22.0),
            0.50,
        );
        board.add_trace(
            "VCC_3V3",
            PcbLayer::TopCopper,
            Point2D::new(45.0, 22.0),
            Point2D::new(50.0, 35.0),
            0.50,
        );
        board.add_multilayer_via(
            "VCC_3V3",
            Point2D::new(45.0, 22.0),
            0.40,
            0.80,
            PcbLayer::TopCopper,
            PcbLayer::InnerCopper2,
        );

        board.add_trace(
            "USART1_TX",
            PcbLayer::TopCopper,
            Point2D::new(25.0, 42.0),
            Point2D::new(48.0, 42.0),
            0.25,
        );
        board.add_multilayer_via(
            "USART1_TX",
            Point2D::new(48.0, 42.0),
            0.30,
            0.60,
            PcbLayer::TopCopper,
            PcbLayer::BottomCopper,
        );
        board.add_trace(
            "USART1_TX",
            PcbLayer::BottomCopper,
            Point2D::new(48.0, 42.0),
            Point2D::new(55.0, 45.0),
            0.25,
        );

        board.update_ratsnest_connectivity();

        let bom_doc = Some(BomDocument::generate(&studio_project, &multi_sheet));

        Self {
            board,
            studio_project,
            multi_sheet,
            selected_footprint_id: None,
            selected_footprint_ids: Vec::new(),
            selected_pad: None,
            dragging_footprint_id: None,
            drag_start_mouse_pos: None,
            drag_start_fp_pos: None,
            active_tool: PcbTool::Select,
            left_panel_tab: LeftPanelTab::Projects,
            routing_active: false,
            route_start_point: None,
            route_current_net: None,
            route_via_mode: false,
            move_to_x: 50.0,
            move_to_y: 40.0,
            view_3d_mode: false,
            orbit_azimuth: 45.0,
            orbit_elevation: 35.0,
            show_stackup_dialog: false,
            bom_doc,
            kicad_import_text: String::new(),
            kicad_preview_footprint: None,
            kicad_error: None,
            kicad_status: KiCadStatus::NotInstalled {
                download_url: "https://www.kicad.org/download/",
                message: "Detecting KiCad...".into(),
            },
            drc_violations: Vec::new(),
            drc_has_run: false,
            selected_violation_idx: None,
            drc_filter: PcbDrcFilter::All,
            drc_search_query: String::new(),
            show_gerber_dialog: false,
            exported_gerber_files: HashMap::new(),
            exported_file_paths: Vec::new(),
            export_output_dir: None,
            gerber_verify_message: None,
            gerber_verify_success: false,
            via_target_layer: PcbLayer::BottomCopper,
            show_net_labels: true,
            pan_offset: vec2(60.0, 40.0),
            zoom_scale: 8.0,
            needs_auto_fit: true,
            show_minimap: true,
            status_message: "Ready - Select footprint or start routing".into(),
        }
    }
}

impl PcbViewState {
    /// Compute bounding box of board outline and all placed footprints in mm
    pub fn compute_bounding_box(&self) -> (f64, f64, f64, f64) {
        let mut min_x = 0.0_f64;
        let mut min_y = 0.0_f64;
        let mut max_x = self.board.outline.width;
        let mut max_y = self.board.outline.height;

        for fp in &self.board.footprints {
            let bb = fp.bounding_box();
            min_x = min_x.min(bb.min_x);
            min_y = min_y.min(bb.min_y);
            max_x = max_x.max(bb.max_x);
            max_y = max_y.max(bb.max_y);
        }
        (min_x, min_y, max_x, max_y)
    }

    /// Zoom to Fit: centers and scales the board to comfortably fill the viewport
    pub fn zoom_to_fit(&mut self, canvas_rect: Rect) {
        let (min_x, min_y, max_x, max_y) = self.compute_bounding_box();
        let design_w = (max_x - min_x).max(10.0) as f32;
        let design_h = (max_y - min_y).max(10.0) as f32;
        let margin = 50.0_f32;
        let usable_w = (canvas_rect.width() - margin * 2.0).max(100.0);
        let usable_h = (canvas_rect.height() - margin * 2.0).max(100.0);

        let fit_scale = (usable_w / design_w).min(usable_h / design_h);
        self.zoom_scale = fit_scale.clamp(2.0, 32.0);

        let cx = ((min_x + max_x) * 0.5) as f32;
        let cy = ((min_y + max_y) * 0.5) as f32;

        self.pan_offset = vec2(
            (canvas_rect.width() * 0.5) - cx * self.zoom_scale,
            (canvas_rect.height() * 0.5) - cy * self.zoom_scale,
        );
        self.needs_auto_fit = false;
    }

    /// Zoom to Selection: frames currently selected footprint
    pub fn zoom_to_selection(&mut self, canvas_rect: Rect) {
        if let Some(sel_id) = self.selected_footprint_id {
            if let Some(fp) = self.board.footprints.iter().find(|f| f.id == sel_id) {
                let bb = fp.bounding_box();
                let design_w = (bb.max_x - bb.min_x).max(6.0) as f32;
                let design_h = (bb.max_y - bb.min_y).max(6.0) as f32;
                let margin = 80.0_f32;
                let usable_w = (canvas_rect.width() - margin * 2.0).max(100.0);
                let usable_h = (canvas_rect.height() - margin * 2.0).max(100.0);

                let fit_scale = (usable_w / design_w).min(usable_h / design_h);
                self.zoom_scale = fit_scale.clamp(4.0, 40.0);

                let cx = ((bb.min_x + bb.max_x) * 0.5) as f32;
                let cy = ((bb.min_y + bb.max_y) * 0.5) as f32;

                self.pan_offset = vec2(
                    (canvas_rect.width() * 0.5) - cx * self.zoom_scale,
                    (canvas_rect.height() * 0.5) - cy * self.zoom_scale,
                );
                return;
            }
        }
        self.zoom_to_fit(canvas_rect);
    }

    /// Reset zoom to standard 100% (8 pixels per mm)
    pub fn reset_zoom(&mut self, canvas_rect: Rect) {
        self.zoom_scale = 8.0;
        let cx = (self.board.outline.width * 0.5) as f32;
        let cy = (self.board.outline.height * 0.5) as f32;
        self.pan_offset = vec2(
            (canvas_rect.width() * 0.5) - cx * self.zoom_scale,
            (canvas_rect.height() * 0.5) - cy * self.zoom_scale,
        );
    }
}

pub struct PcbView;

impl PcbView {
    /// Render top EDA toolbar for PCB mode
    pub fn render_toolbar(
        ui: &mut Ui,
        state: &mut PcbViewState,
        schematic: Option<&SchematicDocument>,
        mcu_config: Option<&McuConfig>,
    ) {
        ui.horizontal(|ui| {
            ui.add_space(MatteBlackTheme::SPACE_8);

            // Mode Label
            ui.label(
                RichText::new("🔌 PCB Design")
                    .color(MatteBlackTheme::TEXT_PRIMARY)
                    .strong(),
            );
            ui.separator();

            // 2D / 3D Mode Toggle
            if ui
                .selectable_label(!state.view_3d_mode, "📐 2D Layout")
                .on_hover_text("Standard 2D vector EDA canvas for trace routing and footprint placement")
                .clicked()
            {
                state.view_3d_mode = false;
            }
            if ui
                .selectable_label(state.view_3d_mode, "🧊 3D Board View")
                .on_hover_text("Dimensional 3D preview with extruded component bodies from curated library")
                .clicked()
            {
                state.view_3d_mode = true;
            }

            ui.separator();

            // Active Layer Selector
            ui.label(RichText::new("Layer:").color(MatteBlackTheme::TEXT_SECONDARY));
            let layer_text = match state.board.active_layer {
                PcbLayer::TopCopper => "🔴 F.Cu (Top)",
                PcbLayer::InnerCopper1 => "🟠 In1.Cu (GND)",
                PcbLayer::InnerCopper2 => "🟣 In2.Cu (PWR)",
                PcbLayer::InnerCopper3 => "🟢 In3.Cu",
                PcbLayer::InnerCopper4 => "🟡 In4.Cu",
                PcbLayer::BottomCopper => "🔵 B.Cu (Bottom)",
                _ => state.board.active_layer.short_name(),
            };
            egui::ComboBox::from_id_salt("pcb_active_layer")
                .selected_text(layer_text)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut state.board.active_layer, PcbLayer::TopCopper, "🔴 F.Cu (Top Copper - L1)");
                    ui.selectable_value(&mut state.board.active_layer, PcbLayer::InnerCopper1, "🟠 In1.Cu (GND Plane - L2)");
                    ui.selectable_value(&mut state.board.active_layer, PcbLayer::InnerCopper2, "🟣 In2.Cu (PWR Plane - L3)");
                    ui.selectable_value(&mut state.board.active_layer, PcbLayer::BottomCopper, "🔵 B.Cu (Bottom Copper - L4)");
                });

            ui.separator();

            // Grid Selector
            ui.label(RichText::new("Grid:").color(MatteBlackTheme::TEXT_SECONDARY));
            let grid_label = format!("{:.2} mm", state.board.grid_step);
            egui::ComboBox::from_id_salt("pcb_grid_step")
                .selected_text(grid_label)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut state.board.grid_step, 0.10, "0.10 mm");
                    ui.selectable_value(&mut state.board.grid_step, 0.25, "0.25 mm");
                    ui.selectable_value(&mut state.board.grid_step, 0.50, "0.50 mm (Default)");
                    ui.selectable_value(&mut state.board.grid_step, 1.00, "1.00 mm");
                    ui.selectable_value(&mut state.board.grid_step, 2.54, "2.54 mm (0.1 in)");
                });
            ui.checkbox(&mut state.board.snap_to_grid, "Snap");

            ui.separator();

            // Tools
            let select_active = state.active_tool == PcbTool::Select;
            if ui
                .selectable_label(select_active, "👆 Select")
                .on_hover_text("Select and drag footprints, inspect pads (Key: S)")
                .clicked()
            {
                state.active_tool = PcbTool::Select;
                state.routing_active = false;
            }

            let route_active = state.active_tool == PcbTool::RouteTrace;
            if ui
                .selectable_label(route_active, "⚡ Route Trace")
                .on_hover_text("Manual track routing with net class rules (Key: X). Autorouting explicitly deferred.")
                .clicked()
            {
                state.active_tool = PcbTool::RouteTrace;
                state.status_message = "Click a pad or trace to start route".into();
            }

            let via_active = state.active_tool == PcbTool::PlaceVia;
            if ui
                .selectable_label(via_active, "🔘 Place Via")
                .on_hover_text("Place multi-layer transition via (Key: V)")
                .clicked()
            {
                state.active_tool = PcbTool::PlaceVia;
                state.status_message = "Click to place multi-layer via at coordinates".into();
            }
            if via_active {
                egui::ComboBox::from_id_salt("pcb_via_target_layer")
                    .selected_text(format!("To: {}", state.via_target_layer.short_name()))
                    .width(95.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut state.via_target_layer, PcbLayer::TopCopper, "F.Cu");
                        if state.board.stackup.copper_layers >= 4 {
                            ui.selectable_value(&mut state.via_target_layer, PcbLayer::InnerCopper1, "In1.Cu");
                            ui.selectable_value(&mut state.via_target_layer, PcbLayer::InnerCopper2, "In2.Cu");
                        }
                        if state.board.stackup.copper_layers >= 6 {
                            ui.selectable_value(&mut state.via_target_layer, PcbLayer::InnerCopper3, "In3.Cu");
                            ui.selectable_value(&mut state.via_target_layer, PcbLayer::InnerCopper4, "In4.Cu");
                        }
                        ui.selectable_value(&mut state.via_target_layer, PcbLayer::BottomCopper, "B.Cu");
                    });
            }

            ui.separator();

            // 2D Alignment & Distribution Tools
            ui.label(RichText::new("Align:").color(MatteBlackTheme::TEXT_SECONDARY));
            if ui.button("⇥ Left").on_hover_text("Align selected components to leftmost edge").clicked() {
                Self::apply_alignment(state, AlignMode::Left);
            }
            if ui.button("⇤ Right").on_hover_text("Align selected components to rightmost edge").clicked() {
                Self::apply_alignment(state, AlignMode::Right);
            }
            if ui.button("⤒ Top").on_hover_text("Align selected components to top edge").clicked() {
                Self::apply_alignment(state, AlignMode::Top);
            }
            if ui.button("⤓ Bottom").on_hover_text("Align selected components to bottom edge").clicked() {
                Self::apply_alignment(state, AlignMode::Bottom);
            }
            if ui.button("⇹ Center X").on_hover_text("Center components horizontally").clicked() {
                Self::apply_alignment(state, AlignMode::CenterHorizontal);
            }
            if ui.button("⇳ Center Y").on_hover_text("Center components vertically").clicked() {
                Self::apply_alignment(state, AlignMode::CenterVertical);
            }
            if ui.button("↔ Distribute H").on_hover_text("Even horizontal spacing between components").clicked() {
                Self::apply_distribution(state, DistributeMode::Horizontal);
            }
            if ui.button("↕ Distribute V").on_hover_text("Even vertical spacing between components").clicked() {
                Self::apply_distribution(state, DistributeMode::Vertical);
            }

            ui.separator();

            // Stackup Manager Button
            if ui
                .button(RichText::new("📚 Stackup Manager").color(MatteBlackTheme::TEXT_PRIMARY))
                .on_hover_text("Configure 2, 4, or 6 layer stackup, copper thicknesses, and dielectric cores")
                .clicked()
            {
                state.show_stackup_dialog = true;
            }

            // DRC Button (Orchestrates real KiCad CLI)
            if ui
                .button(RichText::new("🔍 Run KiCad DRC").color(MatteBlackTheme::TEXT_PRIMARY))
                .on_hover_text("Execute Design Rule Checks via official KiCad CLI (kicad-cli pcb drc)")
                .clicked()
            {
                let status = KiCadCli::detect();
                state.kicad_status = status.clone();
                match status {
                    KiCadStatus::Available {
                        version,
                        binary_path,
                    } => match KiCadCli::new(binary_path) {
                        Ok(cli) => {
                            let temp_dir = std::env::temp_dir().join("embedded_studio_pcb");
                            let _ = std::fs::create_dir_all(&temp_dir);
                            let pcb_path = temp_dir.join("board.kicad_pcb");
                            let report_path = temp_dir.join("drc_report.json");
                            let pcb_content = export_kicad_pcb(&state.board);
                            if let Err(e) = std::fs::write(&pcb_path, pcb_content) {
                                state.status_message =
                                    format!("Failed to write board for KiCad DRC: {}", e);
                            } else {
                                match cli.run_drc(&pcb_path, &report_path) {
                                    Ok(violations) => {
                                        state.drc_violations = violations;
                                        state.drc_has_run = true;
                                        state.status_message = format!(
                                            "KiCad {} DRC complete: {} violation(s) found",
                                            version,
                                            state.drc_violations.len()
                                        );
                                    }
                                    Err(e) => {
                                        state.status_message =
                                            format!("KiCad DRC execution failed: {}", e);
                                    }
                                }
                            }
                        }
                        Err(e) => {
                            state.status_message = format!("Failed to initialize KiCad CLI: {}", e);
                        }
                    },
                    KiCadStatus::NotInstalled { download_url, .. } => {
                        state.drc_violations.clear();
                        state.drc_has_run = true;
                        state.status_message = format!(
                            "KiCad is not installed. Please install official KiCad from {}",
                            download_url
                        );
                    }
                }
            }

            // Export Button (Orchestrates real KiCad CLI)
            if ui
                .button(
                    RichText::new("📦 Export KiCad Gerbers / Drill")
                        .color(MatteBlackTheme::TEXT_PRIMARY),
                )
                .on_hover_text(
                    "Export standard RS-274X Gerber and Excellon drill files via real KiCad CLI",
                )
                .clicked()
            {
                let status = KiCadCli::detect();
                state.kicad_status = status.clone();
                match status {
                    KiCadStatus::Available {
                        version,
                        binary_path,
                    } => match KiCadCli::new(binary_path) {
                        Ok(cli) => {
                            let temp_dir = std::env::temp_dir().join("embedded_studio_pcb_export");
                            let _ = std::fs::create_dir_all(&temp_dir);
                            let pcb_path = temp_dir.join("board.kicad_pcb");
                            if let Some(doc) = schematic {
                                let sch_path = temp_dir.join("board.kicad_sch");
                                let _ = std::fs::write(&sch_path, export_kicad_sch(doc));
                            }
                            let pcb_content = export_kicad_pcb(&state.board);
                            if let Err(e) = std::fs::write(&pcb_path, pcb_content) {
                                state.status_message =
                                    format!("Failed to write board for KiCad export: {}", e);
                            } else {
                                let gerber_dir = temp_dir.join("gerbers");
                                let drill_dir = temp_dir.join("drill");
                                let g_res = cli.export_gerbers(&pcb_path, &gerber_dir);
                                let d_res = cli.export_drill(&pcb_path, &drill_dir);
                                state.exported_gerber_files.clear();
                                state.exported_file_paths.clear();
                                state.export_output_dir = Some(temp_dir.clone());
                                if let Ok(files) = g_res {
                                    for f in files {
                                        if let Ok(content) = std::fs::read_to_string(&f) {
                                            let fname = f
                                                .file_name()
                                                .and_then(|n| n.to_str())
                                                .unwrap_or("layer.gbr");
                                            state
                                                .exported_gerber_files
                                                .insert(fname.to_string(), content);
                                            state.exported_file_paths.push(f);
                                        }
                                    }
                                }
                                if let Ok(drills) = d_res {
                                    for f in drills {
                                        if let Ok(content) = std::fs::read_to_string(&f) {
                                            let fname = f
                                                .file_name()
                                                .and_then(|n| n.to_str())
                                                .unwrap_or("board.drl");
                                            state
                                                .exported_gerber_files
                                                .insert(fname.to_string(), content);
                                            state.exported_file_paths.push(f);
                                        }
                                    }
                                }
                                state.show_gerber_dialog = true;
                                state.gerber_verify_message = None;
                                state.status_message = format!(
                                    "KiCad {} plotted {} Gerber & drill files",
                                    version,
                                    state.exported_gerber_files.len()
                                );
                            }
                        }
                        Err(e) => {
                            state.status_message = format!("Failed to initialize KiCad CLI: {}", e);
                        }
                    },
                    KiCadStatus::NotInstalled { download_url, .. } => {
                        state.show_gerber_dialog = true;
                        state.status_message = format!(
                            "KiCad not installed. Cannot export Gerbers without KiCad. Download: {}",
                            download_url
                        );
                    }
                }
            }


            // Right-aligned status and variant selector
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                // Variant Selector Dropdown
                let current_variant = state.studio_project.active_variant.clone();
                egui::ComboBox::from_id_salt("pcb_variant_selector")
                    .selected_text(format!("Variant: [{}]", current_variant))
                    .show_ui(ui, |ui| {
                        for v in &state.studio_project.variants {
                            let is_sel = state.studio_project.active_variant == v.name;
                            if ui.selectable_label(is_sel, &v.name).clicked() {
                                state.studio_project.active_variant = v.name.clone();
                                state.bom_doc = Some(BomDocument::generate(&state.studio_project, &state.multi_sheet));
                                state.status_message = format!("Active design variant changed to [{}]", v.name);
                            }
                        }
                    });

                if let Some(doc) = schematic {
                    if ui
                        .button(RichText::new("🔄 Sync from Simulation").color(MatteBlackTheme::ACCENT_TEXT))
                        .on_hover_text("Import active Simulation schematic netlist and write .kicad_pcb / .kicad_sch")
                        .clicked()
                    {
                        sync_schematic_to_board(doc, &mut state.board, mcu_config);
                        let export_dir = std::env::temp_dir().join("embedded_studio_pcb");
                        let _ = std::fs::create_dir_all(&export_dir);
                        let _ = std::fs::write(export_dir.join("board.kicad_pcb"), export_kicad_pcb(&state.board));
                        let _ = std::fs::write(export_dir.join("board.kicad_sch"), export_kicad_sch(doc));
                        state.bom_doc = Some(BomDocument::generate(&state.studio_project, &state.multi_sheet));
                        state.status_message = format!(
                            "Synced '{}' -> {} footprints, {} nets (.kicad_pcb & .kicad_sch updated)",
                            doc.title,
                            state.board.footprints.len(),
                            state.board.ratsnest.len()
                        );
                    }
                }
            });
        });
    }

    fn apply_alignment(state: &mut PcbViewState, mode: AlignMode) {
        let selected_ids = if !state.selected_footprint_ids.is_empty() {
            state.selected_footprint_ids.clone()
        } else if let Some(id) = state.selected_footprint_id {
            vec![id]
        } else {
            Vec::new()
        };

        if selected_ids.len() < 2 {
            // If fewer than 2 selected, align all active passive components for demonstration
            let mut ptrs: Vec<&mut PcbFootprint> = state.board.footprints.iter_mut().collect();
            PcbAlignmentEngine::align(&mut ptrs, mode);
            state.board.update_ratsnest_connectivity();
            state.status_message = format!(
                "Aligned {} components ({:?})",
                state.board.footprints.len(),
                mode
            );
            return;
        }

        let mut ptrs: Vec<&mut PcbFootprint> = state
            .board
            .footprints
            .iter_mut()
            .filter(|fp| selected_ids.contains(&fp.id))
            .collect();
        PcbAlignmentEngine::align(&mut ptrs, mode);
        state.board.update_ratsnest_connectivity();
        state.status_message = format!(
            "Aligned {} selected components ({:?})",
            selected_ids.len(),
            mode
        );
    }

    fn apply_distribution(state: &mut PcbViewState, mode: DistributeMode) {
        let mut ptrs: Vec<&mut PcbFootprint> = state.board.footprints.iter_mut().collect();
        PcbAlignmentEngine::distribute(&mut ptrs, mode);
        state.board.update_ratsnest_connectivity();
        state.status_message = format!("Distributed components evenly ({:?})", mode);
    }

    /// Render status bar at bottom of window
    pub fn render_status_bar(ui: &mut Ui, state: &PcbViewState) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(&state.status_message)
                    .color(MatteBlackTheme::TEXT_PRIMARY)
                    .size(12.0),
            );
            ui.separator();
            ui.label(
                RichText::new(format!(
                    "Footprints: {} | Traces: {} | Vias: {} | Stackup: {} | Variant: [{}]",
                    state.board.footprints.len(),
                    state.board.traces.len(),
                    state.board.vias.len(),
                    state.board.stackup.name,
                    state.studio_project.active_variant
                ))
                .color(MatteBlackTheme::TEXT_SECONDARY)
                .size(12.0),
            );

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (kicad_txt, kicad_col) = match &state.kicad_status {
                    KiCadStatus::Available { version, .. } => {
                        (format!("KiCad {}", version), MatteBlackTheme::OK_TEXT)
                    }
                    KiCadStatus::NotInstalled { message, .. } => {
                        if message.contains("Detecting") {
                            (
                                "KiCad: Detecting...".to_string(),
                                MatteBlackTheme::TEXT_DISABLED,
                            )
                        } else {
                            ("KiCad: Not Found".to_string(), MatteBlackTheme::WARN_TEXT)
                        }
                    }
                };
                ui.label(RichText::new(kicad_txt).color(kicad_col).size(12.0));
                ui.separator();

                if state.drc_has_run {
                    if state.drc_violations.is_empty() {
                        ui.label(
                            RichText::new("✓ DRC: 0 Violations (Clean)")
                                .color(MatteBlackTheme::OK_TEXT)
                                .size(12.0),
                        );
                    } else {
                        ui.label(
                            RichText::new(format!(
                                "⚠ DRC: {} Violations",
                                state.drc_violations.len()
                            ))
                            .color(MatteBlackTheme::ERR_TEXT)
                            .size(12.0),
                        );
                    }
                } else {
                    ui.label(
                        RichText::new("DRC: Ready (4-Layer Rules)")
                            .color(MatteBlackTheme::TEXT_DISABLED)
                            .size(12.0),
                    );
                }
            });
        });
    }

    /// Central render method for PCB workbench
    pub fn render(
        ui: &mut Ui,
        state: &mut PcbViewState,
        schematic: Option<&SchematicDocument>,
        mcu_config: Option<&McuConfig>,
    ) {
        // Keyboard nudging & shortcuts
        let grid_step = state.board.grid_step;
        let shift_down = ui.input(|i| i.modifiers.shift);
        let step = if shift_down {
            grid_step * 10.0
        } else {
            grid_step
        };

        if ui.input(|i| i.key_pressed(Key::ArrowLeft)) {
            Self::nudge_selection(state, -step, 0.0);
        }
        if ui.input(|i| i.key_pressed(Key::ArrowRight)) {
            Self::nudge_selection(state, step, 0.0);
        }
        if ui.input(|i| i.key_pressed(Key::ArrowUp)) {
            Self::nudge_selection(state, 0.0, -step);
        }
        if ui.input(|i| i.key_pressed(Key::ArrowDown)) {
            Self::nudge_selection(state, 0.0, step);
        }

        if ui.input(|i| i.key_pressed(Key::R)) {
            if let Some(fp_id) = state.selected_footprint_id {
                let mut rotated_info = None;
                if let Some(fp) = state.board.footprints.iter_mut().find(|f| f.id == fp_id) {
                    fp.rotate_90();
                    rotated_info = Some((fp.ref_des.clone(), fp.rotation_deg));
                }
                if let Some((ref_des, deg)) = rotated_info {
                    state.board.update_ratsnest_connectivity();
                    state.status_message = format!("Rotated {} to {:.0}°", ref_des, deg);
                }
            }
        }
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            state.routing_active = false;
            state.route_start_point = None;
            state.active_tool = PcbTool::Select;
            state.status_message = "Routing cancelled".into();
        }
        if ui.input(|i| i.key_pressed(Key::X)) {
            state.active_tool = PcbTool::RouteTrace;
            state.status_message = "Route Trace tool selected".into();
        }
        if ui.input(|i| i.key_pressed(Key::V)) {
            state.board.active_layer = match state.board.active_layer {
                PcbLayer::TopCopper => PcbLayer::InnerCopper1,
                PcbLayer::InnerCopper1 => PcbLayer::InnerCopper2,
                PcbLayer::InnerCopper2 => PcbLayer::BottomCopper,
                _ => PcbLayer::TopCopper,
            };
            state.status_message = format!(
                "Switched active layer to {}",
                state.board.active_layer.short_name()
            );
        }

        // Layout: Left Panel + Center Canvas + Bottom DRC/Export Drawer
        egui::SidePanel::left("pcb_left_panel")
            .resizable(true)
            .default_width(280.0)
            .min_width(240.0)
            .max_width(400.0)
            .frame(
                egui::Frame::NONE
                    .fill(Theme::panel_bg())
                    .stroke(Stroke::new(1.0_f32, Theme::border())),
            )
            .show_inside(ui, |ui| {
                Self::render_left_panel(ui, state, schematic, mcu_config);
            });

        // DRC & Export Drawer at Bottom
        if state.drc_has_run || state.show_gerber_dialog {
            egui::TopBottomPanel::bottom("pcb_bottom_panel")
                .resizable(true)
                .default_height(160.0)
                .min_height(120.0)
                .max_height(320.0)
                .frame(
                    egui::Frame::NONE
                        .fill(Theme::panel_bg())
                        .stroke(Stroke::new(1.0_f32, Theme::border())),
                )
                .show_inside(ui, |ui| {
                    Self::render_bottom_panel(ui, state);
                });
        }

        // Modal Stackup Manager Dialog
        if state.show_stackup_dialog {
            Self::render_stackup_dialog(ui, state);
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(Theme::window_bg()))
            .show_inside(ui, |ui| {
                if state.view_3d_mode {
                    Self::render_3d_canvas(ui, state);
                } else {
                    Self::render_canvas(ui, state);
                }
            });
    }

    fn nudge_selection(state: &mut PcbViewState, dx: f64, dy: f64) {
        let mut count = 0;
        for fp in &mut state.board.footprints {
            if state.selected_footprint_ids.contains(&fp.id)
                || state.selected_footprint_id == Some(fp.id)
            {
                fp.pos_x += dx;
                fp.pos_y += dy;
                count += 1;
            }
        }
        if count > 0 {
            state.board.update_ratsnest_connectivity();
            state.status_message =
                format!("Nudged {} component(s) by ({:.2}, {:.2}) mm", count, dx, dy);
        }
    }

    /// Render Left Explorer Panel (Projects Tree, Footprint Library, Symbol Library, Board)
    fn render_left_panel(
        ui: &mut Ui,
        state: &mut PcbViewState,
        _schematic: Option<&SchematicDocument>,
        mcu_config: Option<&McuConfig>,
    ) {
        ui.add_space(MatteBlackTheme::SPACE_4);
        ui.horizontal(|ui| {
            ui.selectable_value(
                &mut state.left_panel_tab,
                LeftPanelTab::Projects,
                "Projects",
            );
            ui.selectable_value(
                &mut state.left_panel_tab,
                LeftPanelTab::FootprintLib,
                "Footprints",
            );
            ui.selectable_value(
                &mut state.left_panel_tab,
                LeftPanelTab::SymbolLib,
                "Symbols",
            );
            ui.selectable_value(&mut state.left_panel_tab, LeftPanelTab::BoardStats, "Board");
        });
        ui.separator();

        egui::ScrollArea::vertical().show(ui, |ui| {
            match state.left_panel_tab {
                LeftPanelTab::Projects | LeftPanelTab::Schematic => {
                    // Project Root Node
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("📁").size(14.0));
                        ui.label(RichText::new(format!("{}.studioproj", state.studio_project.project_name)).strong().color(MatteBlackTheme::TEXT_PRIMARY));
                    });

                    // Active Variant Selector in tree
                    ui.group(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Active Variant:").color(MatteBlackTheme::TEXT_SECONDARY).size(11.0));
                            let cur_var = state.studio_project.active_variant.clone();
                            egui::ComboBox::from_id_salt("tree_variant_combo")
                                .selected_text(RichText::new(format!("[{}]", cur_var)).color(MatteBlackTheme::ACCENT_TEXT).size(11.0))
                                .show_ui(ui, |ui| {
                                    for v in &state.studio_project.variants {
                                        let is_sel = state.studio_project.active_variant == v.name;
                                        if ui.selectable_label(is_sel, &v.name).clicked() {
                                            state.studio_project.active_variant = v.name.clone();
                                            state.bom_doc = Some(BomDocument::generate(&state.studio_project, &state.multi_sheet));
                                        }
                                    }
                                });
                        });
                    });

                    ui.add_space(MatteBlackTheme::SPACE_4);

                    // 1. Source Documents
                    egui::CollapsingHeader::new(RichText::new("📂 Source Documents").strong().color(MatteBlackTheme::TEXT_PRIMARY))
                        .default_open(true)
                        .show(ui, |ui| {
                            for sheet in &state.studio_project.source_documents.schematic_sheets {
                                ui.horizontal(|ui| {
                                    ui.label("📄");
                                    ui.label(RichText::new(&sheet.file_path).color(MatteBlackTheme::TEXT_PRIMARY).size(11.0));
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.label(RichText::new(&sheet.id).color(MatteBlackTheme::TEXT_DISABLED).size(10.0));
                                    });
                                });
                            }
                            if let Some(pcb_doc) = &state.studio_project.source_documents.pcb_document {
                                ui.horizontal(|ui| {
                                    ui.label("🔲");
                                    ui.label(RichText::new(pcb_doc).color(MatteBlackTheme::OK_TEXT).size(11.0));
                                });
                            }
                            if let Some(bom_doc) = &state.studio_project.source_documents.bom_document {
                                ui.horizontal(|ui| {
                                    ui.label("📋");
                                    ui.label(RichText::new(bom_doc).color(MatteBlackTheme::ACCENT_TEXT).size(11.0));
                                });
                            }
                        });

                    // 2. Curated Libraries
                    egui::CollapsingHeader::new(RichText::new("📚 Libraries").strong().color(MatteBlackTheme::TEXT_PRIMARY))
                        .default_open(true)
                        .show(ui, |ui| {
                            ui.label(RichText::new("Curated Real-World Parts:").color(MatteBlackTheme::TEXT_SECONDARY).size(11.0));
                            for c in CuratedLibrary::all_components() {
                                ui.horizontal(|ui| {
                                    ui.label("📦");
                                    ui.label(RichText::new(&c.mpn).color(MatteBlackTheme::TEXT_PRIMARY).size(11.0));
                                    ui.label(RichText::new(format!("H: {:.2}mm", c.component_height_mm)).color(MatteBlackTheme::TEXT_DISABLED).size(10.0));
                                });
                            }
                            ui.add_space(MatteBlackTheme::SPACE_4);
                            // Explicit disabled search online parts database button
                            ui.add_enabled_ui(false, |ui| {
                                let btn = ui.button("🔍 Search Online Parts Database (Octopart/DigiKey)");
                                btn.on_disabled_hover_text("Third-party Octopart / Mouser / DigiKey API integration requires API key configuration in Settings.");
                            });
                        });

                    // 3. Components
                    egui::CollapsingHeader::new(RichText::new("🧩 Components").strong().color(MatteBlackTheme::TEXT_PRIMARY))
                        .default_open(true)
                        .show(ui, |ui| {
                            for fp in &state.board.footprints {
                                let is_fitted = state.studio_project.is_component_fitted(&fp.ref_des);
                                let is_sel = state.selected_footprint_id == Some(fp.id);
                                let status_text = if is_fitted { "Fitted" } else { "DNP (Not Fitted)" };
                                let status_col = if is_fitted { MatteBlackTheme::OK_TEXT } else { MatteBlackTheme::ERR_TEXT };

                                ui.group(|ui| {
                                    ui.horizontal(|ui| {
                                        if ui.selectable_label(is_sel, &fp.ref_des).clicked() {
                                            state.selected_footprint_id = Some(fp.id);
                                            state.move_to_x = fp.pos_x;
                                            state.move_to_y = fp.pos_y;
                                        }
                                        ui.label(RichText::new(&fp.value).color(MatteBlackTheme::TEXT_SECONDARY).size(11.0));
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            ui.label(RichText::new(status_text).color(status_col).size(10.0));
                                        });
                                    });
                                    let h = CuratedLibrary::lookup_height_mm(&fp.package_name);
                                    ui.label(RichText::new(format!("Pkg: {} | H: {:.2}mm", fp.package_name, h)).color(MatteBlackTheme::TEXT_DISABLED).size(10.0));
                                });
                            }
                        });

                    // 4. Nets
                    egui::CollapsingHeader::new(RichText::new("🌐 Nets").strong().color(MatteBlackTheme::TEXT_PRIMARY))
                        .default_open(false)
                        .show(ui, |ui| {
                            let mut net_names: Vec<String> = state.board.ratsnest.iter().map(|r| r.net.clone()).collect();
                            for t in &state.board.traces {
                                if !net_names.contains(&t.net) {
                                    net_names.push(t.net.clone());
                                }
                            }
                            net_names.sort();
                            net_names.dedup();
                            for net in net_names {
                                ui.horizontal(|ui| {
                                    ui.label("⚡");
                                    ui.label(RichText::new(net).color(MatteBlackTheme::TEXT_PRIMARY).size(11.0));
                                });
                            }
                        });

                    // Selected Footprint Properties & Numeric Move
                    let selected_fp_info = state.selected_footprint_id.and_then(|fp_id| {
                        state.board.footprints.iter().find(|f| f.id == fp_id).map(|f| (f.id, f.ref_des.clone(), f.package_name.clone()))
                    });

                    if let Some((fp_id, ref_des, package_name)) = selected_fp_info {
                        ui.separator();
                        ui.label(RichText::new("Footprint Properties").strong().color(MatteBlackTheme::TEXT_PRIMARY));
                        ui.label(format!("Designator: {}", ref_des));
                        ui.label(format!("Package: {}", package_name));
                        let height = CuratedLibrary::lookup_height_mm(&package_name);
                        ui.label(format!("Component Height: {:.2} mm", height));

                        // Move to X/Y numeric inputs
                        ui.horizontal(|ui| {
                            ui.label("Move to X:");
                            ui.add(egui::DragValue::new(&mut state.move_to_x).speed(0.5).suffix(" mm"));
                            ui.label("Y:");
                            ui.add(egui::DragValue::new(&mut state.move_to_y).speed(0.5).suffix(" mm"));
                            if ui.button("Apply").clicked() {
                                if let Some(fp_mut) = state.board.footprints.iter_mut().find(|f| f.id == fp_id) {
                                    fp_mut.pos_x = state.move_to_x;
                                    fp_mut.pos_y = state.move_to_y;
                                }
                                state.board.update_ratsnest_connectivity();
                                state.status_message = format!("Moved {} to ({:.1}, {:.1}) mm", ref_des, state.move_to_x, state.move_to_y);
                            }
                        });
                    }
                }
                LeftPanelTab::FootprintLib => {
                    // Header & Attribution
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("KiCad Footprints").strong().color(MatteBlackTheme::TEXT_PRIMARY));
                        ui.label(RichText::new("[CC-BY-SA 4.0]").size(10.0).color(MatteBlackTheme::ACCENT_TEXT));
                    });
                    ui.label(RichText::new("KiCad EDA Library Team & Contributors (CC-BY-SA 4.0)").size(10.0).color(MatteBlackTheme::TEXT_DISABLED));
                    ui.add_space(MatteBlackTheme::SPACE_4);

                    // 1. Official KiCad Footprints (Literal parsed KiCad geometry)
                    let kicad_fps = SharedLibrary::kicad_footprints();
                    for fp in &kicad_fps {
                        ui.group(|ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(&fp.package_name).strong().color(MatteBlackTheme::TEXT_PRIMARY).size(12.0));
                                ui.label(RichText::new("[CC-BY-SA 4.0]").size(9.0).color(MatteBlackTheme::ACCENT_TEXT));
                            });
                            ui.label(RichText::new(format!("Pads: {}  |  Silk: {} segments", fp.pads.len(), fp.silkscreen_lines.len())).color(MatteBlackTheme::TEXT_SECONDARY).size(11.0));
                            if let Some(first_pad) = fp.pads.first() {
                                let (w, h) = match first_pad.shape {
                                    PadShape::Rect { width, height } | PadShape::Oval { width, height } => (width, height),
                                    PadShape::Circle { diameter } => (diameter, diameter),
                                };
                                ui.label(RichText::new(format!("Pad 1: {:.2} x {:.2} mm (at {:.3}, {:.3})", w, h, first_pad.offset_x, first_pad.offset_y)).color(MatteBlackTheme::TEXT_DISABLED).size(10.0));
                            }
                            if ui.button("+ Place Footprint").clicked() {
                                let mut to_add = fp.clone();
                                let id = state.board.next_id;
                                to_add.id = id;
                                to_add.ref_des = format!("U{}", id);
                                to_add.pos_x = 50.0;
                                to_add.pos_y = 50.0;
                                state.board.add_footprint(to_add);
                                state.status_message = format!("Placed KiCad footprint {}", fp.package_name);
                            }
                        });
                    }

                    ui.add_space(MatteBlackTheme::SPACE_8);
                    ui.separator();

                    // 2. Curated Manufacturer Parts
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Curated Parts").strong().color(MatteBlackTheme::TEXT_PRIMARY));
                        ui.label(RichText::new("[Verified Part]").size(10.0).color(MatteBlackTheme::OK_TEXT));
                    });
                    ui.label(RichText::new("Verified manufacturer part specifications & datasheets").size(10.0).color(MatteBlackTheme::TEXT_DISABLED));
                    ui.add_space(MatteBlackTheme::SPACE_4);

                    let curated_parts = SharedLibrary::curated_components();
                    for part in &curated_parts {
                        ui.group(|ui| {
                            ui.label(RichText::new(&part.mpn).strong().color(MatteBlackTheme::TEXT_PRIMARY).size(12.0));
                            ui.label(RichText::new(format!("{} | {}", part.manufacturer, part.description)).color(MatteBlackTheme::TEXT_SECONDARY).size(11.0));
                            ui.label(RichText::new(format!("Pkg: {} | Height: {:.2} mm", part.package, part.component_height_mm)).color(MatteBlackTheme::TEXT_DISABLED).size(10.0));
                            if ui.button(format!("+ Place {}", part.default_ref_des_prefix)).clicked() {
                                let id = state.board.next_id;
                                let fp = match part.footprint_name.as_str() {
                                    "R_0603_1608Metric" => generate_resistor_0603(id, &format!("{}{}", part.default_ref_des_prefix, id), "10k", 50.0, 50.0),
                                    "C_0603_1608Metric" => generate_capacitor_0603(id, &format!("{}{}", part.default_ref_des_prefix, id), "100n", 50.0, 50.0),
                                    "SOIC-8_3.9x4.9mm_P1.27mm" => generate_soic8(id, &format!("{}{}", part.default_ref_des_prefix, id), "LM358", 50.0, 50.0),
                                    "LQFP-64_10x10mm_P0.5mm" => generate_mcu_footprint(id, &format!("{}{}", part.default_ref_des_prefix, id), "STM32F401RE", 50.0, 50.0, mcu_config),
                                    _ => generate_mcu_footprint(id, &format!("{}{}", part.default_ref_des_prefix, id), "ESP32", 50.0, 50.0, mcu_config),
                                };
                                state.board.add_footprint(fp);
                                state.status_message = format!("Placed curated part {}", part.mpn);
                            }
                        });
                    }

                    ui.add_space(MatteBlackTheme::SPACE_8);
                    ui.separator();

                    // 3. KiCad .kicad_mod Importer
                    ui.label(RichText::new("KiCad .kicad_mod S-Expr Importer").strong().color(MatteBlackTheme::TEXT_PRIMARY));
                    ui.label(RichText::new("Paste KiCad S-expression below:").color(MatteBlackTheme::TEXT_SECONDARY).size(11.0));

                    ui.add(
                        egui::TextEdit::multiline(&mut state.kicad_import_text)
                            .desired_rows(4)
                            .hint_text("(footprint \"Package_SO:SOIC-8\" ... (pad 1 ...))"),
                    );

                    if ui.button("Parse & Preview").clicked() {
                        match parse_kicad_mod(&state.kicad_import_text) {
                            Ok(fp) => {
                                state.status_message = format!("Successfully parsed: {}", fp.package_name);
                                state.kicad_preview_footprint = Some(fp);
                                state.kicad_error = None;
                            }
                            Err(e) => {
                                state.kicad_error = Some(e);
                                state.kicad_preview_footprint = None;
                            }
                        }
                    }

                    if let Some(err) = &state.kicad_error {
                        ui.label(RichText::new(format!("Parse error: {}", err)).color(MatteBlackTheme::ERR_TEXT).size(11.0));
                    }

                    if let Some(preview) = &state.kicad_preview_footprint {
                        ui.group(|ui| {
                            ui.label(RichText::new("Preview:").strong().color(MatteBlackTheme::OK_TEXT));
                            ui.label(format!("Name: {}", preview.package_name));
                            ui.label(format!("Pads: {}", preview.pads.len()));
                            ui.label(format!("Silk lines: {}", preview.silkscreen_lines.len()));
                            if ui.button("Place on Board").clicked() {
                                let mut to_add = preview.clone();
                                to_add.pos_x = 50.0;
                                to_add.pos_y = 50.0;
                                state.board.add_footprint(to_add);
                                state.status_message = "Placed imported KiCad footprint".into();
                            }
                        });
                    }
                }
                LeftPanelTab::SymbolLib => {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("KiCad Symbols").strong().color(MatteBlackTheme::TEXT_PRIMARY));
                        ui.label(RichText::new("[CC-BY-SA 4.0]").size(10.0).color(MatteBlackTheme::ACCENT_TEXT));
                    });
                    ui.label(RichText::new("KiCad EDA Library Team & Contributors (CC-BY-SA 4.0)").size(10.0).color(MatteBlackTheme::TEXT_DISABLED));
                    ui.add_space(MatteBlackTheme::SPACE_4);

                    let symbols = SharedLibrary::kicad_symbols();
                    for sym in &symbols {
                        ui.group(|ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(&sym.name).strong().color(MatteBlackTheme::TEXT_PRIMARY).size(12.0));
                                ui.label(RichText::new("[CC-BY-SA 4.0]").size(9.0).color(MatteBlackTheme::ACCENT_TEXT));
                            });
                            ui.label(RichText::new(format!("Ref: {} | Pins: {} | {}", sym.reference_prefix, sym.pins.len(), sym.description)).color(MatteBlackTheme::TEXT_SECONDARY).size(11.0));
                            ui.label(RichText::new(format!("Default Footprint: {}", sym.default_footprint)).color(MatteBlackTheme::TEXT_DISABLED).size(10.0));
                            if ui.button("+ Place Matching Footprint").clicked() {
                                let id = state.board.next_id;
                                let fp = match sym.name.as_str() {
                                    "Device:R" => generate_resistor_0603(id, &format!("{}{}", sym.reference_prefix, id), "10k", 50.0, 50.0),
                                    "Device:C" => generate_capacitor_0603(id, &format!("{}{}", sym.reference_prefix, id), "100n", 50.0, 50.0),
                                    "Device:D" => generate_resistor_0603(id, &format!("{}{}", sym.reference_prefix, id), "1N4148", 50.0, 50.0),
                                    "Amplifier_Operational:LM358" => generate_soic8(id, &format!("{}{}", sym.reference_prefix, id), "LM358", 50.0, 50.0),
                                    _ => generate_mcu_footprint(id, &format!("{}{}", sym.reference_prefix, id), "U1", 50.0, 50.0, mcu_config),
                                };
                                state.board.add_footprint(fp);
                                state.status_message = format!("Placed matching footprint for symbol {}", sym.name);
                            }
                        });
                    }

                    ui.add_space(MatteBlackTheme::SPACE_8);

                    ui.separator();
                    ui.label(RichText::new("MCU Pin & Peripheral Registry").strong().color(MatteBlackTheme::TEXT_PRIMARY));
                    ui.add_space(MatteBlackTheme::SPACE_4);
                    ui.label(
                        RichText::new(
                            "Schematic symbols and pin configurations are synchronized from the Simulation module's unified device database registry.\n\nMicrocontroller pin roles (e.g. USART1_TX, SPI1_SCK, ADC1_IN0) map directly to physical package pad numbers with zero drift.",
                        )
                        .color(MatteBlackTheme::TEXT_SECONDARY),
                    );
                }

                LeftPanelTab::BoardStats => {
                    ui.label(RichText::new("Board Specifications").strong().color(MatteBlackTheme::TEXT_PRIMARY));
                    ui.add_space(MatteBlackTheme::SPACE_4);
                    ui.label(format!("Outline: {:.1} x {:.1} mm", state.board.outline.width, state.board.outline.height));
                    ui.label(format!("Stackup: {}", state.board.stackup.name));
                    ui.label(format!("Thickness: {:.2} mm", state.board.stackup.total_thickness_mm));
                    ui.label(format!("Copper Layers: {}", state.board.stackup.copper_layers));
                    ui.label(format!("Footprints: {}", state.board.footprints.len()));
                    ui.label(format!("Traces: {}", state.board.traces.len()));
                    ui.label(format!("Vias: {}", state.board.vias.len()));
                    ui.label(format!("Ratsnest Connections: {}", state.board.ratsnest.len()));
                    ui.separator();
                    ui.label(RichText::new("Layer Visibility:").strong().color(MatteBlackTheme::TEXT_PRIMARY));
                    ui.checkbox(&mut state.board.layer_visibility.top_copper, "🔴 F.Cu (Top Copper)");
                    ui.checkbox(&mut state.board.layer_visibility.inner_copper_1, "🟠 In1.Cu (GND Plane)");
                    ui.checkbox(&mut state.board.layer_visibility.inner_copper_2, "🟣 In2.Cu (PWR Plane)");
                    ui.checkbox(&mut state.board.layer_visibility.bottom_copper, "🔵 B.Cu (Bottom Copper)");
                    ui.checkbox(&mut state.board.layer_visibility.top_silkscreen, "⚪ F.SilkS (Top Silkscreen)");
                    ui.checkbox(&mut state.board.layer_visibility.edge_cuts, "🟡 Edge.Cuts (Board Outline)");
                    ui.checkbox(&mut state.show_net_labels, "🏷 Show Net Labels on Pads");

                    ui.separator();
                    ui.label(RichText::new("Net Classes & Rules").strong().color(MatteBlackTheme::TEXT_PRIMARY));
                    let mut class_keys: Vec<String> = state.board.net_classes.keys().cloned().collect();
                    class_keys.sort();
                    for cname in &class_keys {
                        if let Some(nc) = state.board.net_classes.get_mut(cname) {
                            ui.group(|ui| {
                                ui.label(RichText::new(&nc.name).strong().color(MatteBlackTheme::ACCENT_TEXT).size(11.0));
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("Width:").size(10.0));
                                    ui.add(egui::DragValue::new(&mut nc.trace_width).speed(0.01).range(0.1..=5.0).suffix(" mm"));
                                    ui.label(RichText::new("Clr:").size(10.0));
                                    ui.add(egui::DragValue::new(&mut nc.clearance).speed(0.01).range(0.1..=2.0).suffix(" mm"));
                                });
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("Via Ø:").size(10.0));
                                    ui.add(egui::DragValue::new(&mut nc.via_diameter).speed(0.01).range(0.3..=3.0).suffix(" mm"));
                                    ui.label(RichText::new("Drill:").size(10.0));
                                    ui.add(egui::DragValue::new(&mut nc.via_drill).speed(0.01).range(0.15..=2.0).suffix(" mm"));
                                });
                            });
                        }
                    }

                    // Active Net Assignments
                    let mut unique_nets: Vec<String> = state
                        .board
                        .footprints
                        .iter()
                        .flat_map(|fp| fp.pads.iter().filter_map(|p| p.net.clone()))
                        .collect();
                    unique_nets.sort();
                    unique_nets.dedup();
                    if !unique_nets.is_empty() {
                        ui.add_space(MatteBlackTheme::SPACE_4);
                        ui.label(RichText::new("Net Labels & Class Assignment:").strong().color(MatteBlackTheme::TEXT_PRIMARY));
                        for net in unique_nets.iter().take(16) {
                            let cur_class = state
                                .board
                                .net_class_assignments
                                .get(net)
                                .cloned()
                                .unwrap_or_else(|| state.board.get_net_class_for_net(net).name.clone());
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(net).size(10.0).color(MatteBlackTheme::TEXT_SECONDARY));
                                egui::ComboBox::from_id_salt(format!("net_cls_{}", net))
                                    .selected_text(&cur_class)
                                    .width(85.0)
                                    .show_ui(ui, |ui| {
                                        for cn in &class_keys {
                                            if ui.selectable_label(&cur_class == cn, cn).clicked() {
                                                state.board.net_class_assignments.insert(net.clone(), cn.clone());
                                            }
                                        }
                                    });
                            });
                        }
                    }
                }
            }
        });
    }

    /// Render Layer Stackup Manager modal dialog
    fn render_stackup_dialog(ui: &mut Ui, state: &mut PcbViewState) {
        egui::Window::new("📚 Layer Stackup Manager")
            .collapsible(false)
            .resizable(true)
            .default_width(520.0)
            .show(ui.ctx(), |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("Current Stackup: {}", state.board.stackup.name))
                            .strong()
                            .color(MatteBlackTheme::TEXT_PRIMARY),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("✕ Close").clicked() {
                            state.show_stackup_dialog = false;
                        }
                    });
                });
                ui.separator();

                ui.horizontal(|ui| {
                    ui.label("Presets:");
                    if ui.button("2-Layer FR4 (1.6mm)").clicked() {
                        state.board.stackup = StackupDefinition::standard_2layer_fr4();
                    }
                    if ui.button("4-Layer FR4 (1.6mm)").clicked() {
                        state.board.stackup = StackupDefinition::standard_4layer_fr4();
                    }
                    if ui.button("6-Layer FR4 (1.6mm)").clicked() {
                        state.board.stackup = StackupDefinition::standard_6layer_fr4();
                    }
                });

                ui.add_space(MatteBlackTheme::SPACE_4);

                egui::Grid::new("stackup_grid")
                    .striped(true)
                    .min_col_width(90.0)
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new("Layer Name")
                                .strong()
                                .color(MatteBlackTheme::TEXT_PRIMARY),
                        );
                        ui.label(
                            RichText::new("Type")
                                .strong()
                                .color(MatteBlackTheme::TEXT_PRIMARY),
                        );
                        ui.label(
                            RichText::new("Material")
                                .strong()
                                .color(MatteBlackTheme::TEXT_PRIMARY),
                        );
                        ui.label(
                            RichText::new("Thickness")
                                .strong()
                                .color(MatteBlackTheme::TEXT_PRIMARY),
                        );
                        ui.label(
                            RichText::new("Dielectric (εr)")
                                .strong()
                                .color(MatteBlackTheme::TEXT_PRIMARY),
                        );
                        ui.end_row();

                        for (idx, item) in state.board.stackup.layers.iter_mut().enumerate() {
                            let type_str = format!("{:?}", item.kind);
                            ui.label(&item.name);
                            ui.label(type_str);
                            ui.add(
                                egui::TextEdit::singleline(&mut item.material)
                                    .id_salt(format!("stackup_mat_{}", idx))
                                    .desired_width(110.0),
                            );
                            ui.add(
                                egui::DragValue::new(&mut item.thickness_mm)
                                    .speed(0.005)
                                    .range(0.01..=3.2)
                                    .suffix(" mm"),
                            );
                            if let Some(ref mut er) = item.dielectric_constant {
                                ui.add(egui::DragValue::new(er).speed(0.05).range(1.0..=12.0));
                            } else {
                                ui.label("-");
                            }
                            ui.end_row();
                        }
                    });

                state.board.stackup.total_thickness_mm = state
                    .board
                    .stackup
                    .layers
                    .iter()
                    .map(|l| l.thickness_mm)
                    .sum();

                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "Total Board Substrate Thickness: {:.3} mm",
                            state.board.stackup.total_thickness_mm
                        ))
                        .strong()
                        .color(MatteBlackTheme::OK_TEXT),
                    );
                });
            });
    }

    /// Render 2D EDA Canvas
    fn render_canvas(ui: &mut Ui, state: &mut PcbViewState) {
        let (response, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
        let canvas_rect = response.rect;

        // Auto-run Zoom to Fit on first open
        if state.needs_auto_fit && canvas_rect.width() > 100.0 && canvas_rect.height() > 100.0 {
            state.zoom_to_fit(canvas_rect);
        }

        // Mouse wheel zooming centered at pointer
        if response.hovered() {
            let scroll_delta = ui.input(|i| i.raw_scroll_delta.y);
            if scroll_delta != 0.0 {
                let factor = if scroll_delta > 0.0 { 1.15 } else { 1.0 / 1.15 };
                let new_scale = (state.zoom_scale * factor).clamp(1.5, 50.0);
                if let Some(mpos) = ui.ctx().pointer_latest_pos() {
                    let origin = canvas_rect.min + state.pan_offset;
                    let world_x = (mpos.x - origin.x) / state.zoom_scale;
                    let world_y = (mpos.y - origin.y) / state.zoom_scale;
                    state.pan_offset.x = mpos.x - canvas_rect.min.x - world_x * new_scale;
                    state.pan_offset.y = mpos.y - canvas_rect.min.y - world_y * new_scale;
                    state.zoom_scale = new_scale;
                } else {
                    state.zoom_scale = new_scale;
                }
            }
        }

        // Keyboard zoom & fit shortcuts
        if response.hovered() {
            if ui.input(|i| i.key_pressed(egui::Key::Plus) || i.key_pressed(egui::Key::Equals)) {
                state.zoom_scale = (state.zoom_scale * 1.15).clamp(1.5, 50.0);
            }
            if ui.input(|i| i.key_pressed(egui::Key::Minus)) {
                state.zoom_scale = (state.zoom_scale / 1.15).clamp(1.5, 50.0);
            }
            if ui.input(|i| i.key_pressed(egui::Key::F) || i.key_pressed(egui::Key::Home)) {
                state.zoom_to_fit(canvas_rect);
            }
            if ui.input(|i| i.key_pressed(egui::Key::Num0) || i.key_pressed(egui::Key::Num1)) {
                state.reset_zoom(canvas_rect);
            }
        }

        painter.rect_filled(canvas_rect, CornerRadius::ZERO, Theme::window_bg());

        let origin = canvas_rect.min + state.pan_offset;
        let scale = state.zoom_scale;

        let to_screen = |pt: Point2D| -> Pos2 {
            pos2(
                origin.x + (pt.x as f32) * scale,
                origin.y + (pt.y as f32) * scale,
            )
        };

        let from_screen = |pos: Pos2| -> Point2D {
            Point2D::new(
                ((pos.x - origin.x) / scale) as f64,
                ((pos.y - origin.y) / scale) as f64,
            )
        };

        let is_space = ui.input(|i| i.key_down(egui::Key::Space));
        if response.dragged_by(egui::PointerButton::Middle)
            || response.dragged_by(egui::PointerButton::Secondary)
            || (is_space && response.dragged())
        {
            state.pan_offset += response.drag_delta();
        } else if response.dragged()
            && state.selected_footprint_id.is_none()
            && state.selected_footprint_ids.is_empty()
            && !state.routing_active
            && state.dragging_footprint_id.is_none()
        {
            state.pan_offset += response.drag_delta();
        }

        // Draw Grid dots
        if state.board.snap_to_grid && state.board.grid_step > 0.0 {
            let step_px = state.board.grid_step as f32 * scale;
            if step_px >= 6.0 {
                let start_x = ((canvas_rect.min.x - origin.x) / step_px).floor() as i32;
                let end_x = ((canvas_rect.max.x - origin.x) / step_px).ceil() as i32;
                let start_y = ((canvas_rect.min.y - origin.y) / step_px).floor() as i32;
                let end_y = ((canvas_rect.max.y - origin.y) / step_px).ceil() as i32;

                for gx in start_x..=end_x {
                    for gy in start_y..=end_y {
                        let dot_pos = pos2(
                            origin.x + gx as f32 * step_px,
                            origin.y + gy as f32 * step_px,
                        );
                        painter.circle_filled(dot_pos, 0.75, MatteBlackTheme::PCB_GRID);
                    }
                }
            }
        }

        // Draw Board Outline and FR4 substrate
        let board_top_left = to_screen(Point2D::new(0.0, 0.0));
        let board_bot_right = to_screen(Point2D::new(
            state.board.outline.width,
            state.board.outline.height,
        ));
        let board_screen_rect = Rect::from_two_pos(board_top_left, board_bot_right);

        painter.rect_filled(
            board_screen_rect,
            CornerRadius::same(state.board.outline.corner_radius as u8),
            MatteBlackTheme::PCB_SUBSTRATE,
        );

        if state.board.layer_visibility.edge_cuts {
            painter.rect_stroke(
                board_screen_rect,
                CornerRadius::same(state.board.outline.corner_radius as u8),
                Stroke::new(1.5_f32, MatteBlackTheme::PCB_EDGE_CUTS),
                egui::StrokeKind::Middle,
            );
        }

        // Draw Ratsnest
        for r in &state.board.ratsnest {
            if !r.is_routed {
                let p1 = to_screen(r.from_pos);
                let p2 = to_screen(r.to_pos);
                painter.line_segment(
                    [p1, p2],
                    Stroke::new(1.0_f32, MatteBlackTheme::PCB_RATSNEST),
                );
            }
        }

        // Draw Traces on all visible layers
        for trace in &state.board.traces {
            if state.board.layer_visibility.is_visible(trace.layer) {
                let col = match trace.layer {
                    PcbLayer::TopCopper => MatteBlackTheme::PCB_TOP_COPPER,
                    PcbLayer::InnerCopper1 => MatteBlackTheme::PCB_INNER_COPPER_1,
                    PcbLayer::InnerCopper2 => MatteBlackTheme::PCB_INNER_COPPER_2,
                    PcbLayer::BottomCopper => MatteBlackTheme::PCB_BOTTOM_COPPER,
                    _ => MatteBlackTheme::PCB_TOP_COPPER,
                };
                let p1 = to_screen(trace.start);
                let p2 = to_screen(trace.end);
                let stroke_w = (trace.width as f32 * scale).max(1.5_f32);
                painter.line_segment([p1, p2], Stroke::new(stroke_w, col));
            }
        }

        // Draw Vias
        for via in &state.board.vias {
            let center = to_screen(via.pos);
            let outer_r = (via.pad_diameter as f32 / 2.0) * scale;
            let inner_r = (via.drill_diameter as f32 / 2.0) * scale;
            painter.circle_filled(center, outer_r, MatteBlackTheme::PCB_PAD_COPPER);
            painter.circle_filled(center, inner_r, MatteBlackTheme::PCB_PAD_THRU);
        }

        // Draw Footprints
        for fp in &state.board.footprints {
            let is_selected = state.selected_footprint_id == Some(fp.id)
                || state.selected_footprint_ids.contains(&fp.id);
            let is_fitted = state.studio_project.is_component_fitted(&fp.ref_des);

            // Courtyard
            if !fp.courtyard.is_empty() {
                let cy_pts: Vec<Pos2> = fp
                    .courtyard
                    .iter()
                    .map(|(cx, cy)| {
                        let pt = Point2D::new(fp.pos_x + cx, fp.pos_y + cy).rotate_around(
                            Point2D::new(fp.pos_x, fp.pos_y),
                            fp.rotation_deg.to_radians(),
                        );
                        to_screen(pt)
                    })
                    .collect();
                for i in 0..cy_pts.len() {
                    let next = (i + 1) % cy_pts.len();
                    painter.line_segment(
                        [cy_pts[i], cy_pts[next]],
                        Stroke::new(1.0_f32, MatteBlackTheme::PCB_COURTYARD),
                    );
                }
            }

            // Silkscreen
            if state.board.layer_visibility.top_silkscreen {
                for ((x1, y1), (x2, y2)) in &fp.silkscreen_lines {
                    let pt1 = Point2D::new(fp.pos_x + x1, fp.pos_y + y1).rotate_around(
                        Point2D::new(fp.pos_x, fp.pos_y),
                        fp.rotation_deg.to_radians(),
                    );
                    let pt2 = Point2D::new(fp.pos_x + x2, fp.pos_y + y2).rotate_around(
                        Point2D::new(fp.pos_x, fp.pos_y),
                        fp.rotation_deg.to_radians(),
                    );
                    painter.line_segment(
                        [to_screen(pt1), to_screen(pt2)],
                        Stroke::new(1.2_f32, MatteBlackTheme::PCB_SILKSCREEN),
                    );
                }

                let label_pos = to_screen(Point2D::new(fp.pos_x, fp.pos_y - 2.5));
                painter.text(
                    label_pos,
                    egui::Align2::CENTER_CENTER,
                    &fp.ref_des,
                    egui::FontId::monospace(11.0),
                    MatteBlackTheme::PCB_SILKSCREEN,
                );
            }

            // Pads
            for pad in &fp.pads {
                let pad_abs = fp.pad_absolute_position(pad);
                let pad_screen = to_screen(pad_abs);

                let is_pad_selected = state.selected_pad == Some((fp.id, pad.number.clone()));
                let pad_color = if is_pad_selected {
                    MatteBlackTheme::PCB_SELECTION
                } else {
                    MatteBlackTheme::PCB_PAD_COPPER
                };

                match pad.shape {
                    PadShape::Rect { width, height } => {
                        let (screen_w, screen_h) =
                            if (fp.rotation_deg / 90.0).round() as i32 % 2 == 1 {
                                (height as f32 * scale, width as f32 * scale)
                            } else {
                                (width as f32 * scale, height as f32 * scale)
                            };
                        let half_w = screen_w / 2.0;
                        let half_h = screen_h / 2.0;
                        let pad_rect = Rect::from_two_pos(
                            pos2(pad_screen.x - half_w, pad_screen.y - half_h),
                            pos2(pad_screen.x + half_w, pad_screen.y + half_h),
                        );
                        painter.rect_filled(pad_rect, CornerRadius::same(1), pad_color);
                    }
                    PadShape::Circle { diameter } => {
                        let r = (diameter as f32 / 2.0) * scale;
                        painter.circle_filled(pad_screen, r, pad_color);
                    }
                    PadShape::Oval { width, height } => {
                        let r = (width.max(height) as f32 / 2.0) * scale;
                        painter.circle_filled(pad_screen, r, pad_color);
                    }
                }

                if let PadType::ThroughHole { drill_diameter } = pad.pad_type {
                    let drill_r = (drill_diameter as f32 / 2.0) * scale;
                    painter.circle_filled(pad_screen, drill_r, MatteBlackTheme::PCB_PAD_THRU);
                }

                if state.show_net_labels && scale >= 5.0 {
                    if let Some(ref net_name) = pad.net {
                        if !net_name.is_empty() {
                            painter.text(
                                pad_screen + vec2(0.0, -5.0),
                                egui::Align2::CENTER_BOTTOM,
                                net_name,
                                egui::FontId::monospace(8.5),
                                MatteBlackTheme::TEXT_PRIMARY,
                            );
                        }
                    }
                }
            }

            // DNP indicator overlay if Not Fitted in active variant
            if !is_fitted {
                let center = to_screen(Point2D::new(fp.pos_x, fp.pos_y));
                let sz = 10.0_f32;
                painter.line_segment(
                    [center - vec2(sz, sz), center + vec2(sz, sz)],
                    Stroke::new(2.0_f32, MatteBlackTheme::PCB_DNP_OVERLAY),
                );
                painter.line_segment(
                    [center - vec2(sz, -sz), center + vec2(sz, -sz)],
                    Stroke::new(2.0_f32, MatteBlackTheme::PCB_DNP_OVERLAY),
                );
                painter.text(
                    center + vec2(0.0, 12.0),
                    egui::Align2::CENTER_TOP,
                    "DNP",
                    egui::FontId::proportional(10.0),
                    MatteBlackTheme::PCB_DNP_OVERLAY,
                );
            }

            if is_selected {
                let center = to_screen(Point2D::new(fp.pos_x, fp.pos_y));
                painter.circle_stroke(
                    center,
                    12.0,
                    Stroke::new(1.5_f32, MatteBlackTheme::PCB_SELECTION),
                );
            }
        }

        // Draw Active Route preview line
        if state.routing_active {
            if let Some(start_pt) = state.route_start_point {
                if let Some(mouse_screen) = response.hover_pos() {
                    let mouse_mm = state.board.snap(from_screen(mouse_screen));
                    let p1 = to_screen(start_pt);
                    let p2 = to_screen(mouse_mm);
                    let route_color = match state.board.active_layer {
                        PcbLayer::TopCopper => MatteBlackTheme::PCB_TOP_COPPER,
                        PcbLayer::InnerCopper1 => MatteBlackTheme::PCB_INNER_COPPER_1,
                        PcbLayer::InnerCopper2 => MatteBlackTheme::PCB_INNER_COPPER_2,
                        _ => MatteBlackTheme::PCB_BOTTOM_COPPER,
                    };
                    painter.line_segment([p1, p2], Stroke::new(2.5_f32, route_color));
                }
            }
        }

        // Interactive Mouse Input on Canvas
        if let Some(mouse_pos) = response.hover_pos() {
            let mouse_mm = from_screen(mouse_pos);
            let snapped_mm = state.board.snap(mouse_mm);

            if response.clicked() {
                match state.active_tool {
                    PcbTool::Select => {
                        let shift = ui.input(|i| i.modifiers.shift);
                        let mut hit_fp = None;
                        for fp in &state.board.footprints {
                            if Point2D::new(fp.pos_x, fp.pos_y).distance_to(mouse_mm) <= 8.0 {
                                hit_fp = Some(fp.id);
                                break;
                            }
                        }
                        if let Some(id) = hit_fp {
                            if shift {
                                if state.selected_footprint_ids.contains(&id) {
                                    state.selected_footprint_ids.retain(|&x| x != id);
                                } else {
                                    state.selected_footprint_ids.push(id);
                                }
                            } else {
                                state.selected_footprint_id = Some(id);
                                state.selected_footprint_ids = vec![id];
                            }
                            if let Some(fp) = state.board.footprints.iter().find(|f| f.id == id) {
                                state.move_to_x = fp.pos_x;
                                state.move_to_y = fp.pos_y;
                            }
                            state.status_message = format!("Selected footprint #{}", id);
                        } else if !shift {
                            state.selected_footprint_id = None;
                            state.selected_footprint_ids.clear();
                        }
                    }
                    PcbTool::RouteTrace => {
                        let mut clicked_pad_pos = None;
                        let mut clicked_net = None;
                        for fp in &state.board.footprints {
                            for pad in &fp.pads {
                                let p_pos = fp.pad_absolute_position(pad);
                                if p_pos.distance_to(mouse_mm) <= 2.0 {
                                    clicked_pad_pos = Some(p_pos);
                                    clicked_net = pad.net.clone();
                                    break;
                                }
                            }
                            if clicked_pad_pos.is_some() {
                                break;
                            }
                        }

                        if !state.routing_active {
                            let start = clicked_pad_pos.unwrap_or(snapped_mm);
                            state.routing_active = true;
                            state.route_start_point = Some(start);
                            state.route_current_net =
                                clicked_net.or_else(|| Some("Net_Signal".into()));
                            state.status_message = format!(
                                "Routing on layer {}",
                                state.board.active_layer.short_name()
                            );
                        } else if let Some(start) = state.route_start_point {
                            let end = clicked_pad_pos.unwrap_or(snapped_mm);
                            let net = state
                                .route_current_net
                                .clone()
                                .unwrap_or_else(|| "Net_Signal".into());
                            let class = state.board.get_net_class_for_net(&net);
                            state.board.add_trace(
                                &net,
                                state.board.active_layer,
                                start,
                                end,
                                class.trace_width,
                            );

                            if clicked_pad_pos.is_some() {
                                state.routing_active = false;
                                state.route_start_point = None;
                                state.status_message = "Route segment completed".into();
                            } else {
                                state.route_start_point = Some(end);
                            }
                        }
                    }
                    PcbTool::PlaceVia => {
                        let net = state
                            .route_current_net
                            .clone()
                            .unwrap_or_else(|| "Net_Signal".into());
                        let class = state.board.get_net_class_for_net(&net);
                        let start_layer = state.board.active_layer;
                        let end_layer = if state.via_target_layer != start_layer {
                            state.via_target_layer
                        } else if start_layer == PcbLayer::TopCopper {
                            PcbLayer::BottomCopper
                        } else {
                            PcbLayer::TopCopper
                        };
                        state.board.add_multilayer_via(
                            &net,
                            snapped_mm,
                            class.via_drill,
                            class.via_diameter,
                            start_layer,
                            end_layer,
                        );
                        state.board.active_layer = end_layer;
                        state.status_message = format!(
                            "Placed multi-layer via ({} -> {}) at ({:.1}, {:.1})",
                            start_layer.short_name(),
                            end_layer.short_name(),
                            snapped_mm.x,
                            snapped_mm.y
                        );
                    }
                }
            }

            // Dragging footprint handling
            if response.drag_started_by(egui::PointerButton::Primary)
                && state.active_tool == PcbTool::Select
            {
                for fp in &state.board.footprints {
                    if Point2D::new(fp.pos_x, fp.pos_y).distance_to(mouse_mm) <= 8.0 {
                        state.dragging_footprint_id = Some(fp.id);
                        state.drag_start_mouse_pos = Some(mouse_mm);
                        state.drag_start_fp_pos = Some(Point2D::new(fp.pos_x, fp.pos_y));
                        break;
                    }
                }
            }

            if response.dragged_by(egui::PointerButton::Primary)
                && state.active_tool == PcbTool::Select
            {
                if let (Some(fp_id), Some(start_m), Some(start_fp)) = (
                    state.dragging_footprint_id,
                    state.drag_start_mouse_pos,
                    state.drag_start_fp_pos,
                ) {
                    let dx = mouse_mm.x - start_m.x;
                    let dy = mouse_mm.y - start_m.y;
                    let target = Point2D::new(start_fp.x + dx, start_fp.y + dy);
                    let snapped = state.board.snap(target);

                    if let Some(fp) = state.board.footprints.iter_mut().find(|f| f.id == fp_id) {
                        fp.pos_x = snapped.x;
                        fp.pos_y = snapped.y;
                        state.move_to_x = snapped.x;
                        state.move_to_y = snapped.y;
                        state.board.update_ratsnest_connectivity();
                    }
                }
            }

            if response.drag_stopped_by(egui::PointerButton::Primary) {
                state.dragging_footprint_id = None;
                state.drag_start_mouse_pos = None;
                state.drag_start_fp_pos = None;
            }
        }

        // --- 1. Persistent Floating Viewport Toolbar ---
        let toolbar_rect = Rect::from_min_size(
            pos2(canvas_rect.max.x - 274.0, canvas_rect.min.y + 12.0),
            vec2(262.0, 32.0),
        );
        painter.rect_filled(toolbar_rect, CornerRadius::same(6), Theme::panel_bg());
        painter.rect_stroke(
            toolbar_rect,
            CornerRadius::same(6),
            Stroke::new(1.0_f32, Theme::border()),
            egui::StrokeKind::Outside,
        );

        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(toolbar_rect), |ui| {
            ui.horizontal(|ui| {
                ui.add_space(4.0);
                if ui
                    .small_button("➖")
                    .on_hover_text("Zoom Out (-)")
                    .clicked()
                {
                    state.zoom_scale = (state.zoom_scale / 1.15).clamp(1.5, 50.0);
                }
                let pct_text = format!("{:.0}%", (state.zoom_scale / 8.0) * 100.0);
                if ui
                    .small_button(RichText::new(pct_text).strong())
                    .on_hover_text("Reset Zoom to 100% (0)")
                    .clicked()
                {
                    state.reset_zoom(canvas_rect);
                }
                if ui.small_button("➕").on_hover_text("Zoom In (+)").clicked() {
                    state.zoom_scale = (state.zoom_scale * 1.15).clamp(1.5, 50.0);
                }
                ui.separator();
                if ui
                    .small_button("⛶ Fit")
                    .on_hover_text("Zoom to Fit Board (F)")
                    .clicked()
                {
                    state.zoom_to_fit(canvas_rect);
                }
                let has_sel = state.selected_footprint_id.is_some()
                    || !state.selected_footprint_ids.is_empty();
                ui.add_enabled_ui(has_sel, |ui| {
                    if ui
                        .small_button("🎯 Sel")
                        .on_hover_text("Zoom to Selection")
                        .clicked()
                    {
                        state.zoom_to_selection(canvas_rect);
                    }
                });
                ui.separator();
                let map_label = if state.show_minimap { "🗺" } else { "◫" };
                if ui
                    .selectable_label(state.show_minimap, map_label)
                    .on_hover_text("Toggle Minimap Overview")
                    .clicked()
                {
                    state.show_minimap = !state.show_minimap;
                }
            });
        });

        // --- 2. Corner-docked Minimap Thumbnail ---
        if state.show_minimap {
            let map_w = 160.0_f32;
            let map_h = 115.0_f32;
            let map_rect = Rect::from_min_size(
                pos2(
                    canvas_rect.max.x - map_w - 12.0,
                    canvas_rect.max.y - map_h - 12.0,
                ),
                vec2(map_w, map_h),
            );
            painter.rect_filled(map_rect, CornerRadius::same(6), Theme::panel_bg());
            painter.rect_stroke(
                map_rect,
                CornerRadius::same(6),
                Stroke::new(1.0_f32, Theme::border()),
                egui::StrokeKind::Outside,
            );
            painter.text(
                pos2(map_rect.min.x + 8.0, map_rect.min.y + 6.0),
                egui::Align2::LEFT_TOP,
                "OVERVIEW",
                egui::FontId::proportional(8.5),
                Theme::text_secondary(),
            );

            let (min_x, min_y, max_x, max_y) = state.compute_bounding_box();
            let margin = 10.0_f64;
            let dw = (max_x - min_x + margin * 2.0).max(20.0) as f32;
            let dh = (max_y - min_y + margin * 2.0).max(20.0) as f32;
            let inner = map_rect.shrink(10.0);
            let map_scale = (inner.width() / dw).min(inner.height() / dh);

            let map_to_screen = |wx: f64, wy: f64| -> Pos2 {
                pos2(
                    inner.center().x + ((wx - (min_x + max_x) * 0.5) as f32) * map_scale,
                    inner.center().y + ((wy - (min_y + max_y) * 0.5) as f32) * map_scale,
                )
            };

            // Draw board substrate outline on minimap
            let b_tl = map_to_screen(0.0, 0.0);
            let b_br = map_to_screen(state.board.outline.width, state.board.outline.height);
            let b_rect = Rect::from_two_pos(b_tl, b_br);
            painter.rect_filled(
                b_rect,
                CornerRadius::same(2),
                MatteBlackTheme::PCB_SUBSTRATE,
            );
            painter.rect_stroke(
                b_rect,
                CornerRadius::same(2),
                Stroke::new(1.0_f32, MatteBlackTheme::PCB_SILKSCREEN),
                egui::StrokeKind::Outside,
            );

            // Draw footprints on minimap
            for fp in &state.board.footprints {
                let p = map_to_screen(fp.pos_x, fp.pos_y);
                let bb = fp.bounding_box();
                let fw = ((bb.max_x - bb.min_x) as f32 * map_scale).clamp(3.0, 24.0);
                let fh = ((bb.max_y - bb.min_y) as f32 * map_scale).clamp(3.0, 24.0);
                let col = if state.selected_footprint_id == Some(fp.id)
                    || state.selected_footprint_ids.contains(&fp.id)
                {
                    MatteBlackTheme::ACCENT
                } else {
                    Theme::text_secondary()
                };
                painter.rect_filled(
                    Rect::from_center_size(p, vec2(fw, fh)),
                    CornerRadius::same(1),
                    col,
                );
            }

            // Draw viewport rect on minimap
            let origin = canvas_rect.min + state.pan_offset;
            let vw_min_x = -((origin.x - canvas_rect.min.x) / state.zoom_scale) as f64;
            let vw_min_y = -((origin.y - canvas_rect.min.y) / state.zoom_scale) as f64;
            let vw_max_x = vw_min_x + (canvas_rect.width() / state.zoom_scale) as f64;
            let vw_max_y = vw_min_y + (canvas_rect.height() / state.zoom_scale) as f64;

            let vp1 = map_to_screen(vw_min_x, vw_min_y);
            let vp2 = map_to_screen(vw_max_x, vw_max_y);
            let vp_rect = Rect::from_two_pos(vp1, vp2).intersect(map_rect);
            if vp_rect.is_positive() {
                painter.rect_filled(vp_rect, CornerRadius::ZERO, MatteBlackTheme::SELECTION_BG);
                painter.rect_stroke(
                    vp_rect,
                    CornerRadius::ZERO,
                    Stroke::new(1.0_f32, MatteBlackTheme::ACCENT),
                    egui::StrokeKind::Outside,
                );
            }
        }
    }

    /// Render Scoped 3D Board Canvas (Axonometric projection with dimensional extruded bodies)
    fn render_3d_canvas(ui: &mut Ui, state: &mut PcbViewState) {
        let (response, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
        let canvas_rect = response.rect;

        painter.rect_filled(canvas_rect, CornerRadius::ZERO, Theme::window_bg());

        // Top prominent banner as required
        let banner_rect = Rect::from_min_size(
            canvas_rect.min + vec2(16.0, 12.0),
            vec2(canvas_rect.width() - 32.0, 48.0),
        );
        painter.rect_filled(banner_rect, CornerRadius::same(4), Theme::panel_bg());
        painter.rect_stroke(
            banner_rect,
            CornerRadius::same(4),
            Stroke::new(1.0_f32, Theme::border()),
            egui::StrokeKind::Middle,
        );

        painter.text(
            banner_rect.min + vec2(16.0, 14.0),
            egui::Align2::LEFT_CENTER,
            "Dimensional 3D Preview (Extruded Body Mockup)",
            egui::FontId::proportional(15.0),
            MatteBlackTheme::TEXT_PRIMARY,
        );
        painter.text(
            banner_rect.min + vec2(16.0, 32.0),
            egui::Align2::LEFT_CENTER,
            "Real package courtyard & nominal component heights from library | Interactive Orbit View",
            egui::FontId::proportional(11.0),
            MatteBlackTheme::TEXT_SECONDARY,
        );

        // Orbit rotation controls
        if response.dragged_by(egui::PointerButton::Primary)
            || response.dragged_by(egui::PointerButton::Secondary)
        {
            let delta = response.drag_delta();
            state.orbit_azimuth = (state.orbit_azimuth + delta.x * 0.5) % 360.0;
            state.orbit_elevation = (state.orbit_elevation - delta.y * 0.5).clamp(10.0, 85.0);
        }

        let center = canvas_rect.center() + vec2(0.0, 30.0);
        let scale = state.zoom_scale * 0.85;

        let board_cx = state.board.outline.width / 2.0;
        let board_cy = state.board.outline.height / 2.0;

        let rad_az = state.orbit_azimuth.to_radians();
        let rad_el = state.orbit_elevation.to_radians();

        // 3D projection function: (x_mm, y_mm, z_mm) -> screen Pos2
        let project = |x: f64, y: f64, z: f64| -> Pos2 {
            let rx =
                (x - board_cx) * (rad_az.cos() as f64) - (y - board_cy) * (rad_az.sin() as f64);
            let ry =
                (x - board_cx) * (rad_az.sin() as f64) + (y - board_cy) * (rad_az.cos() as f64);
            let rz = z;

            let sx = center.x + (rx as f32) * scale;
            let sy = center.y
                + ((-ry * (rad_el.sin() as f64) - rz * (rad_el.cos() as f64)) as f32) * scale;
            pos2(sx, sy)
        };

        // 1. Draw 1.6 mm Substrate Slab
        let bw = state.board.outline.width;
        let bh = state.board.outline.height;
        let thick = state.board.stackup.total_thickness_mm; // 1.60 mm

        // Bottom corners (z = 0)
        let b0 = project(0.0, 0.0, 0.0);
        let b1 = project(bw, 0.0, 0.0);
        let b2 = project(bw, bh, 0.0);
        let b3 = project(0.0, bh, 0.0);

        // Top corners (z = thick)
        let t0 = project(0.0, 0.0, thick);
        let t1 = project(bw, 0.0, thick);
        let t2 = project(bw, bh, thick);
        let t3 = project(0.0, bh, thick);

        // Sidewalls
        painter.line_segment(
            [b0, b1],
            Stroke::new(1.0_f32, MatteBlackTheme::PCB_3D_SUBSTRATE_SIDE),
        );
        painter.line_segment(
            [b1, b2],
            Stroke::new(1.0_f32, MatteBlackTheme::PCB_3D_SUBSTRATE_SIDE),
        );
        painter.line_segment(
            [b2, b3],
            Stroke::new(1.0_f32, MatteBlackTheme::PCB_3D_SUBSTRATE_SIDE),
        );
        painter.line_segment(
            [b3, b0],
            Stroke::new(1.0_f32, MatteBlackTheme::PCB_3D_SUBSTRATE_SIDE),
        );

        painter.line_segment(
            [b0, t0],
            Stroke::new(1.5_f32, MatteBlackTheme::PCB_3D_SUBSTRATE_SIDE),
        );
        painter.line_segment(
            [b1, t1],
            Stroke::new(1.5_f32, MatteBlackTheme::PCB_3D_SUBSTRATE_SIDE),
        );
        painter.line_segment(
            [b2, t2],
            Stroke::new(1.5_f32, MatteBlackTheme::PCB_3D_SUBSTRATE_SIDE),
        );
        painter.line_segment(
            [b3, t3],
            Stroke::new(1.5_f32, MatteBlackTheme::PCB_3D_SUBSTRATE_SIDE),
        );

        // Top face fill (FR4 Solder Mask Green)
        painter.line_segment(
            [t0, t1],
            Stroke::new(2.0_f32, MatteBlackTheme::PCB_EDGE_CUTS),
        );
        painter.line_segment(
            [t1, t2],
            Stroke::new(2.0_f32, MatteBlackTheme::PCB_EDGE_CUTS),
        );
        painter.line_segment(
            [t2, t3],
            Stroke::new(2.0_f32, MatteBlackTheme::PCB_EDGE_CUTS),
        );
        painter.line_segment(
            [t3, t0],
            Stroke::new(2.0_f32, MatteBlackTheme::PCB_EDGE_CUTS),
        );

        // Draw top copper traces in 3D (projected at z = thick)
        for trace in &state.board.traces {
            if trace.layer == PcbLayer::TopCopper {
                let p1 = project(trace.start.x, trace.start.y, thick);
                let p2 = project(trace.end.x, trace.end.y, thick);
                painter.line_segment(
                    [p1, p2],
                    Stroke::new(2.0_f32, MatteBlackTheme::PCB_TOP_COPPER),
                );
            }
        }

        // Draw Vias in 3D
        for via in &state.board.vias {
            let top_pos = project(via.pos.x, via.pos.y, thick);
            painter.circle_filled(top_pos, 4.0, MatteBlackTheme::PCB_PAD_COPPER);
            painter.circle_filled(top_pos, 2.0, MatteBlackTheme::PCB_PAD_THRU);
        }

        // 2. Draw 3D Component Blocks (Extruded Courtyard Bodies)
        for fp in &state.board.footprints {
            let is_fitted = state.studio_project.is_component_fitted(&fp.ref_des);
            let height = CuratedLibrary::lookup_height_mm(&fp.package_name);

            let bbox = fp.bounding_box();
            let min_x = bbox.min_x;
            let max_x = bbox.max_x;
            let min_y = bbox.min_y;
            let max_y = bbox.max_y;

            let z_base = thick;
            let z_top = thick + height;

            // Base 4 points on PCB surface
            let p_b0 = project(min_x, min_y, z_base);
            let p_b1 = project(max_x, min_y, z_base);
            let p_b2 = project(max_x, max_y, z_base);
            let p_b3 = project(min_x, max_y, z_base);

            // Top 4 points at component height
            let p_t0 = project(min_x, min_y, z_top);
            let p_t1 = project(max_x, min_y, z_top);
            let p_t2 = project(max_x, max_y, z_top);
            let p_t3 = project(min_x, max_y, z_top);

            // Choose color based on component category
            let body_color = if !is_fitted {
                MatteBlackTheme::BG_3
            } else if fp.package_name.contains("LQFP")
                || fp.package_name.contains("SOIC")
                || fp.package_name.contains("QFN")
            {
                MatteBlackTheme::PCB_3D_IC_BODY
            } else if fp.ref_des.starts_with('R') {
                MatteBlackTheme::PCB_3D_RESISTOR_BODY
            } else if fp.ref_des.starts_with('C') {
                MatteBlackTheme::PCB_3D_CAPACITOR_BODY
            } else if fp.ref_des.starts_with('D') && fp.value.to_lowercase().contains("green") {
                MatteBlackTheme::PCB_3D_LED_LENS
            } else {
                MatteBlackTheme::PCB_3D_DIODE_BODY
            };

            // Extrusion vertical pillars
            painter.line_segment(
                [p_b0, p_t0],
                Stroke::new(1.0_f32, MatteBlackTheme::PCB_COURTYARD),
            );
            painter.line_segment(
                [p_b1, p_t1],
                Stroke::new(1.0_f32, MatteBlackTheme::PCB_COURTYARD),
            );
            painter.line_segment(
                [p_b2, p_t2],
                Stroke::new(1.0_f32, MatteBlackTheme::PCB_COURTYARD),
            );
            painter.line_segment(
                [p_b3, p_t3],
                Stroke::new(1.0_f32, MatteBlackTheme::PCB_COURTYARD),
            );

            // Top cap outline
            painter.line_segment([p_t0, p_t1], Stroke::new(1.5_f32, body_color));
            painter.line_segment([p_t1, p_t2], Stroke::new(1.5_f32, body_color));
            painter.line_segment([p_t2, p_t3], Stroke::new(1.5_f32, body_color));
            painter.line_segment([p_t3, p_t0], Stroke::new(1.5_f32, body_color));

            // Center label on top of component
            let top_center = project(fp.pos_x, fp.pos_y, z_top);
            painter.text(
                top_center,
                egui::Align2::CENTER_CENTER,
                &fp.ref_des,
                egui::FontId::monospace(9.0),
                if is_fitted {
                    MatteBlackTheme::TEXT_PRIMARY
                } else {
                    MatteBlackTheme::ERR_TEXT
                },
            );

            // DNP indicator in 3D
            if !is_fitted {
                painter.line_segment(
                    [p_t0, p_t2],
                    Stroke::new(2.0_f32, MatteBlackTheme::PCB_DNP_OVERLAY),
                );
                painter.line_segment(
                    [p_t1, p_t3],
                    Stroke::new(2.0_f32, MatteBlackTheme::PCB_DNP_OVERLAY),
                );
            }
        }
    }

    /// Verify all exported RS-274X Gerber layers via real `GerberParser::parse()`
    pub fn verify_exported_gerbers(exported_files: &HashMap<String, String>) -> (usize, usize) {
        let mut verified_layers = 0usize;
        let mut total_prims = 0usize;
        for (fname, content) in exported_files {
            let lower = fname.to_lowercase();
            if lower.ends_with(".gbr") || lower.ends_with(".gtl") || lower.ends_with(".gbl") {
                if let Ok(parsed) = GerberParser::parse(content) {
                    verified_layers += 1;
                    total_prims += parsed.len();
                }
            }
        }
        (verified_layers, total_prims)
    }

    /// Reusable `present_files` panel for exported manufacturing artifacts (Gerbers & Excellon)
    fn present_files(
        ui: &mut Ui,
        paths: &[std::path::PathBuf],
        contents: &HashMap<String, String>,
        output_dir: Option<&std::path::PathBuf>,
    ) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!(
                    "Exported Manufacturing Files ({}):",
                    contents.len()
                ))
                .strong()
                .color(MatteBlackTheme::TEXT_PRIMARY),
            );
            if let Some(dir) = output_dir {
                if ui.button("📂 Open Output Folder").clicked() {
                    #[cfg(windows)]
                    let _ = std::process::Command::new("explorer").arg(dir).spawn();
                }
                ui.label(
                    RichText::new(dir.display().to_string())
                        .size(10.0)
                        .color(MatteBlackTheme::TEXT_DISABLED),
                );
            }
        });

        ui.horizontal_wrapped(|ui| {
            if !paths.is_empty() {
                for p in paths {
                    let fname = p.file_name().and_then(|n| n.to_str()).unwrap_or("artifact");
                    let content = contents.get(fname);
                    let bytes = content.map(|c| c.len()).unwrap_or(0);
                    let lines = content.map(|c| c.lines().count()).unwrap_or(0);
                    ui.group(|ui| {
                        ui.label(
                            RichText::new(fname)
                                .strong()
                                .color(MatteBlackTheme::TEXT_PRIMARY),
                        );
                        ui.label(
                            RichText::new(format!("{} B ({} lines)", bytes, lines))
                                .size(11.0)
                                .color(MatteBlackTheme::TEXT_SECONDARY),
                        );
                    });
                }
            } else {
                for (fname, content) in contents {
                    ui.group(|ui| {
                        ui.label(
                            RichText::new(fname)
                                .strong()
                                .color(MatteBlackTheme::TEXT_PRIMARY),
                        );
                        ui.label(format!(
                            "Size: {} bytes ({} lines)",
                            content.len(),
                            content.lines().count()
                        ));
                    });
                }
            }
        });
    }

    /// Render Bottom Panel (Problems-style KiCad DRC Table and Gerber Export Drawer)
    fn render_bottom_panel(ui: &mut Ui, state: &mut PcbViewState) {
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
                                }
                                ui.label(&v.net_name);
                                ui.label(format!("({:.2}, {:.2}) mm", v.location.0, v.location.1));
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
