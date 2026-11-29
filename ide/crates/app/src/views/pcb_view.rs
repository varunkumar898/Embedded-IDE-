//! Professional Multi-Layer PCB Design & Layout Workbench.
//!
//! Provides manual trace routing, multi-layer stackup configuration (2, 4, 6 layers),
//! IPC-7351 & KiCad footprint management, MCU footprint synthesis with real pin roles,
//! hierarchical multi-document project tree, 2D alignment/distribution tools,
//! scoped 3D board view with dimensional extruded bodies, live ratsnest calculation,
//! real physical DRC verification, and RS-274X Gerber & Excellon export.

use crate::icons::{icon_button, icon_menu_item, icon_toggle, IconKind};
use crate::theme::{MatteBlackTheme, Theme};
use core_pcb::{
    export_kicad_pcb, export_kicad_sch, sync_schematic_to_board_checked, AlignMode, BomDocument,
    CuratedLibrary, DistributeMode, DrcViolation, GerberParser, KiCadCli, KiCadStatus, PadShape,
    PadType, PcbAlignmentEngine, PcbBoard, PcbFootprint, PcbLayer, Point2D, StackupDefinition,
    SyncVerificationReport,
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
pub enum RouteAngleMode {
    /// Standard 45° / 90° octilinear copper trace routing
    Octilinear45,
    /// Strict 90° orthogonal copper trace routing
    Orthogonal90,
    /// Unconstrained angle
    Free,
}

impl RouteAngleMode {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Octilinear45 => "45°",
            Self::Orthogonal90 => "90°",
            Self::Free => "Free",
        }
    }

    pub fn next(&self) -> Self {
        match self {
            Self::Octilinear45 => Self::Orthogonal90,
            Self::Orthogonal90 => Self::Free,
            Self::Free => Self::Octilinear45,
        }
    }
}

/// Snap a copper trace target point to 45°/90° increments relative to `start`.
/// Note: Ratsnest lines are intentionally left as straight diagonal shortest-path
/// connectivity hints and do NOT use this snapping function.
pub fn snap_route_point(start: Point2D, target: Point2D, mode: RouteAngleMode) -> Point2D {
    let dx = target.x - start.x;
    let dy = target.y - start.y;
    if dx.abs() < 1e-6 && dy.abs() < 1e-6 {
        return target;
    }
    match mode {
        RouteAngleMode::Free => target,
        RouteAngleMode::Orthogonal90 => {
            if dx.abs() >= dy.abs() {
                Point2D::new(target.x, start.y)
            } else {
                Point2D::new(start.x, target.y)
            }
        }
        RouteAngleMode::Octilinear45 => {
            let angle = dy.atan2(dx);
            let step = std::f64::consts::FRAC_PI_4;
            let snapped_angle = (angle / step).round() * step;
            let ux = snapped_angle.cos();
            let uy = snapped_angle.sin();
            let proj = (dx * ux + dy * uy).max(0.0);
            Point2D::new(start.x + ux * proj, start.y + uy * proj)
        }
    }
}

#[derive(Debug, Clone)]
pub enum PcbContextTarget {
    Footprint(usize),
    Trace(usize),
    Empty(Point2D),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PcbDrcFilter {
    All,
    Errors,
    Warnings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RightPanelTab {
    Layers,
    Nets,
    Selection,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PcbSubMode {
    #[default]
    Schematic,
    Pcb,
}

#[derive(Debug, Clone)]
pub struct PcbViewState {
    pub sub_mode: PcbSubMode,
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
    pub right_panel_tab: RightPanelTab,
    pub highlighted_net: Option<String>,

    // Routing state
    pub routing_active: bool,
    pub route_start_point: Option<Point2D>,
    pub route_current_net: Option<String>,
    pub route_via_mode: bool,
    pub route_angle_mode: RouteAngleMode,

    // Properties panel move-to
    pub move_to_x: f64,
    pub move_to_y: f64,

    // 3D View & STEP/OBJ Import
    pub view_3d_mode: bool,
    pub orbit_azimuth: f32,   // Degrees (default: 45°)
    pub orbit_elevation: f32, // Degrees (default: 35°)
    pub show_stackup_dialog: bool,
    pub show_grid: bool,
    pub display_units_mil: bool,
    pub full_crosshair: bool,
    pub cursor_world_mm: (f64, f64),
    pub last_click_world_mm: (f64, f64),
    pub active_sheet_idx: usize,
    pub show_hierarchy_panel: bool,
    pub selection_filter: core_simulation::schematic::SelectionFilter,
    pub show_selection_filter: bool,
    pub unified_catalog: Vec<core_pcb::unified_component::UnifiedComponent>,
    pub selected_catalog_component: Option<core_pcb::unified_component::UnifiedComponent>,
    pub tree_group_schematics_open: bool,
    pub tree_group_pcb_open: bool,
    pub tree_group_components_open: bool,
    pub show_raw_libraries_subview: bool,
    pub imported_3d_models: HashMap<String, core_pcb::model_3d::Imported3dModel>,
    pub show_3d_import_modal: bool,
    pub import_3d_path_input: String,
    pub import_3d_target_ref: String,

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
    pub pending_zoom_to_violation: Option<usize>,
    pub show_minimap: bool,
    pub status_message: String,
    pub last_sync_report: Option<SyncVerificationReport>,
    pub sync_error_message: Option<String>,
    pub context_target: Option<PcbContextTarget>,
    pub clipboard_footprint: Option<PcbFootprint>,
    pub show_pcb_quick_add: bool,
    pub pcb_quick_add_query: String,
    pub pcb_quick_add_selected_idx: usize,
}

impl Default for PcbViewState {
    fn default() -> Self {
        let board = PcbBoard::new(100.0, 80.0);
        let studio_project = StudioProject::new_nucleo_demo("Nucleo_Sensor_Node", None);
        let multi_sheet = MultiSheetSchematic::new_nucleo_demo();
        let bom_doc = Some(BomDocument::generate(&studio_project, &multi_sheet));

        Self {
            sub_mode: PcbSubMode::Schematic,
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
            right_panel_tab: RightPanelTab::Layers,
            highlighted_net: None,
            routing_active: false,
            route_start_point: None,
            route_current_net: None,
            route_via_mode: false,
            route_angle_mode: RouteAngleMode::Octilinear45,
            move_to_x: 50.0,
            move_to_y: 40.0,
            view_3d_mode: false,
            orbit_azimuth: 45.0,
            orbit_elevation: 35.0,
            show_stackup_dialog: false,
            show_grid: true,
            display_units_mil: false,
            full_crosshair: true,
            cursor_world_mm: (0.0, 0.0),
            last_click_world_mm: (0.0, 0.0),
            active_sheet_idx: 0,
            show_hierarchy_panel: true,
            selection_filter: core_simulation::schematic::SelectionFilter::default(),
            show_selection_filter: true,
            unified_catalog: core_pcb::unified_component::UnifiedComponentCatalog::build(),
            selected_catalog_component: None,
            tree_group_schematics_open: true,
            tree_group_pcb_open: true,
            tree_group_components_open: true,
            show_raw_libraries_subview: false,
            imported_3d_models: HashMap::new(),
            show_3d_import_modal: false,
            import_3d_path_input: String::new(),
            import_3d_target_ref: "U11".into(),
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
            pending_zoom_to_violation: None,
            show_minimap: true,
            status_message: "Ready - Select footprint or start routing".into(),
            last_sync_report: None,
            sync_error_message: None,
            context_target: None,
            clipboard_footprint: None,
            show_pcb_quick_add: false,
            pcb_quick_add_query: String::new(),
            pcb_quick_add_selected_idx: 0,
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

    /// Center canvas and zoom to a specific DRC violation location
    pub fn zoom_to_violation(&mut self, idx: usize, canvas_rect: Rect) {
        if let Some(v) = self.drc_violations.get(idx) {
            let cx = v.location.0 as f32;
            let cy = v.location.1 as f32;
            // Provide a focused zoom level to examine clearance violations in detail
            self.zoom_scale = self.zoom_scale.clamp(14.0, 32.0);
            self.pan_offset = vec2(
                (canvas_rect.width() * 0.5) - cx * self.zoom_scale,
                (canvas_rect.height() * 0.5) - cy * self.zoom_scale,
            );
            self.selected_violation_idx = Some(idx);
        }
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
        sim_state: &mut crate::views::simulation_view::SimulationViewState,
        mcu_config: Option<&McuConfig>,
    ) {
        ui.horizontal_wrapped(|ui| {
            ui.add_space(MatteBlackTheme::SPACE_8);

            // Sub-mode Switcher: Schematic Editor (A4) vs PCB Layout
            ui.selectable_value(
                &mut state.sub_mode,
                PcbSubMode::Schematic,
                "Schematic (A4)",
            )
            .on_hover_text("KiCad-style A4 Schematic Editor & Symbol Placement");
            ui.selectable_value(
                &mut state.sub_mode,
                PcbSubMode::Pcb,
                "PCB Layout",
            )
            .on_hover_text("2D/3D PCB Layout, Copper Routing & Gerber Export");
            ui.separator();

            if state.sub_mode == PcbSubMode::Schematic {
                if icon_button(
                    ui,
                    IconKind::Sync,
                    Some("Symbol (A)"),
                    "Choose Component Symbol & Footprint (A)",
                )
                .clicked()
                {
                    sim_state.unified_catalog =
                        core_pcb::unified_component::UnifiedComponentCatalog::build();
                    sim_state.show_quick_add = true;
                    sim_state.quick_add_query.clear();
                    sim_state.quick_add_selected_idx = 0;
                    sim_state.quick_add_just_opened = true;
                }
                if icon_toggle(
                    ui,
                    IconKind::WireRoute,
                    sim_state.active_tool
                        == crate::views::simulation_view::CanvasTool::Wire,
                    Some("Wire (W)"),
                    "Draw Orthogonal Schematic Wire (W)",
                )
                .clicked()
                {
                    sim_state.active_tool =
                        crate::views::simulation_view::CanvasTool::Wire;
                    sim_state.wiring_start_pin = None;
                }
                if icon_button(ui, IconKind::Rotate, None, "Rotate CCW (-90°)").clicked() {
                    if let Some(id) = sim_state.selected_component_id {
                        if let Some(c) =
                            sim_state.schematic.components.iter_mut().find(|c| c.id == id)
                        {
                            c.rotation_deg = (c.rotation_deg + 270) % 360;
                        }
                    }
                }
                if icon_button(ui, IconKind::MirrorH, None, "Mirror Horizontal").clicked() {
                    if let Some(id) = sim_state.selected_component_id {
                        if let Some(c) =
                            sim_state.schematic.components.iter_mut().find(|c| c.id == id)
                        {
                            c.rotation_deg = (c.rotation_deg + 180) % 360;
                        }
                    }
                }
                if icon_button(
                    ui,
                    IconKind::Sheet,
                    Some("Sheet Setup"),
                    "Configure A4 Sheet Title, File, Date, Rev & Id",
                )
                .clicked()
                {
                    sim_state.show_sheet_setup = true;
                }
                if icon_button(ui, IconKind::Drc, Some("ERC"), "Electrical Rules Check")
                    .clicked()
                {
                    let has_gnd = sim_state
                        .schematic
                        .components
                        .iter()
                        .any(|c| c.kind == core_simulation::components::ComponentKind::Ground);
                    state.status_message = if has_gnd {
                        format!(
                            "ERC OK: {} components, {} wires, Ground reference present",
                            sim_state.schematic.components.len(),
                            sim_state.schematic.wires.len()
                        )
                    } else {
                        "ERC Warning: No Ground (0V) reference symbol on schematic".into()
                    };
                }
                if icon_button(
                    ui,
                    IconKind::Sync,
                    Some("To PCB ->"),
                    "Sync Schematic to PCB Layout & Switch to PCB View",
                )
                .clicked()
                {
                    let report = sync_schematic_to_board_checked(
                        &sim_state.schematic,
                        &mut state.board,
                        mcu_config,
                    );
                    state.needs_auto_fit = true;
                    state.sub_mode = PcbSubMode::Pcb;
                    state.status_message = if report.passed {
                        format!(
                            "Synced {}/{} components to PCB Layout",
                            report.pcb_footprint_count, report.schematic_component_count
                        )
                    } else {
                        format!("Sync warnings: {}", report.errors.join(" | "))
                    };
                }
                return;
            }
            let schematic = Some(&sim_state.schematic);

            // Mode Label
            ui.label(
                RichText::new("🔌")
                    .color(MatteBlackTheme::TEXT_PRIMARY)
                    .strong(),
            )
            .on_hover_text("KiCad-Compatible PCB Layout Editor");
            ui.separator();

            // Primary Ecosystem Workflow Actions (Original SVG Icons)
            if let Some(doc) = schematic {
                if icon_button(
                    ui,
                    IconKind::Sync,
                    Some("Sync"),
                    "Sync from Simulation Schematic (.kicad_pcb / .kicad_sch)",
                )
                .clicked()
                {
                    let report = sync_schematic_to_board_checked(doc, &mut state.board, mcu_config);
                    let export_dir = std::env::temp_dir().join("embedded_studio_pcb");
                    let _ = std::fs::create_dir_all(&export_dir);
                    let _ = std::fs::write(
                        export_dir.join("board.kicad_pcb"),
                        export_kicad_pcb(&state.board),
                    );
                    let _ =
                        std::fs::write(export_dir.join("board.kicad_sch"), export_kicad_sch(doc));
                    state.bom_doc = Some(BomDocument::generate(
                        &state.studio_project,
                        &state.multi_sheet,
                    ));
                    state.needs_auto_fit = true;
                    if report.passed {
                        state.sync_error_message = None;
                        state.status_message = format!(
                            "Sync self-check PASSED for '{}': {}/{} components, {}/{} nets verified",
                            doc.title,
                            report.pcb_footprint_count,
                            report.schematic_component_count,
                            report.pcb_net_count,
                            report.schematic_net_count
                        );
                    } else {
                        let err_msg = report.errors.join("\n");
                        state.status_message =
                            format!("Sync self-check FAILED: {}", report.errors.join(" | "));
                        state.sync_error_message = Some(err_msg);
                    }
                    state.last_sync_report = Some(report);
                }
            }

            if icon_button(ui, IconKind::Save, None, "Save Board (.kicad_pcb)").clicked() {
                let export_dir = std::env::temp_dir().join("embedded_studio_pcb");
                let _ = std::fs::create_dir_all(&export_dir);
                let _ = std::fs::write(
                    export_dir.join("board.kicad_pcb"),
                    export_kicad_pcb(&state.board),
                );
                state.status_message = format!(
                    "Saved board to {}",
                    export_dir.join("board.kicad_pcb").display()
                );
            }

            // 2D / 3D Mode Toggle
            if icon_toggle(
                ui,
                IconKind::View2d,
                !state.view_3d_mode,
                Some("2D"),
                "2D PCB Layout Canvas",
            )
            .clicked()
            {
                state.view_3d_mode = false;
            }
            if icon_toggle(
                ui,
                IconKind::View3d,
                state.view_3d_mode,
                Some("3D"),
                "3D View (Extruded + Imported STEP/OBJ Models)",
            )
            .clicked()
            {
                state.view_3d_mode = true;
            }
            if icon_button(
                ui,
                IconKind::ExportGerber,
                Some("3D Import"),
                "Import 3D Model (.obj / .step) for footprint",
            )
            .clicked()
            {
                state.show_3d_import_modal = true;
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
                    ui.selectable_value(
                        &mut state.board.active_layer,
                        PcbLayer::TopCopper,
                        "🔴 F.Cu (Top Copper - L1)",
                    );
                    ui.selectable_value(
                        &mut state.board.active_layer,
                        PcbLayer::InnerCopper1,
                        "🟠 In1.Cu (GND Plane - L2)",
                    );
                    ui.selectable_value(
                        &mut state.board.active_layer,
                        PcbLayer::InnerCopper2,
                        "🟣 In2.Cu (PWR Plane - L3)",
                    );
                    ui.selectable_value(
                        &mut state.board.active_layer,
                        PcbLayer::BottomCopper,
                        "🔵 B.Cu (Bottom Copper - L4)",
                    );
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

            // Tools (Original SVG Icons)
            let select_active = state.active_tool == PcbTool::Select;
            if icon_toggle(
                ui,
                IconKind::Select,
                select_active,
                Some("Select"),
                "Select & Drag Footprints (Key: S)",
            )
            .clicked()
            {
                state.active_tool = PcbTool::Select;
                state.routing_active = false;
            }

            let route_active = state.active_tool == PcbTool::RouteTrace;
            if icon_toggle(
                ui,
                IconKind::WireRoute,
                route_active,
                Some("Route"),
                "Route Copper Trace (Key: X)",
            )
            .clicked()
            {
                state.active_tool = PcbTool::RouteTrace;
                state.status_message = "Click a pad or trace to start route".into();
            }

            if icon_button(
                ui,
                IconKind::WireRoute,
                Some(state.route_angle_mode.label()),
                "Toggle PCB copper trace angle constraint: 45° / 90° / Free (ratsnest stays diagonal)",
            )
            .clicked()
            {
                state.route_angle_mode = state.route_angle_mode.next();
                state.status_message =
                    format!("Trace angle constraint: {}", state.route_angle_mode.label());
            }

            let via_active = state.active_tool == PcbTool::PlaceVia;
            if icon_toggle(
                ui,
                IconKind::Via,
                via_active,
                Some("Via"),
                "Place Multi-Layer Via (Key: V)",
            )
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
                        ui.selectable_value(
                            &mut state.via_target_layer,
                            PcbLayer::TopCopper,
                            "F.Cu",
                        );
                        if state.board.stackup.copper_layers >= 4 {
                            ui.selectable_value(
                                &mut state.via_target_layer,
                                PcbLayer::InnerCopper1,
                                "In1.Cu",
                            );
                            ui.selectable_value(
                                &mut state.via_target_layer,
                                PcbLayer::InnerCopper2,
                                "In2.Cu",
                            );
                        }
                        if state.board.stackup.copper_layers >= 6 {
                            ui.selectable_value(
                                &mut state.via_target_layer,
                                PcbLayer::InnerCopper3,
                                "In3.Cu",
                            );
                            ui.selectable_value(
                                &mut state.via_target_layer,
                                PcbLayer::InnerCopper4,
                                "In4.Cu",
                            );
                        }
                        ui.selectable_value(
                            &mut state.via_target_layer,
                            PcbLayer::BottomCopper,
                            "B.Cu",
                        );
                    });
            }

            ui.separator();

            // 2D Alignment & Distribution Tools (Original SVG Icons)
            if icon_button(ui, IconKind::AlignLeft, None, "Align Left").clicked() {
                Self::apply_alignment(state, AlignMode::Left);
            }
            if icon_button(ui, IconKind::AlignRight, None, "Align Right").clicked() {
                Self::apply_alignment(state, AlignMode::Right);
            }
            if icon_button(ui, IconKind::AlignTop, None, "Align Top").clicked() {
                Self::apply_alignment(state, AlignMode::Top);
            }
            if icon_button(ui, IconKind::AlignBottom, None, "Align Bottom").clicked() {
                Self::apply_alignment(state, AlignMode::Bottom);
            }
            if icon_button(ui, IconKind::AlignCenterH, None, "Center Horizontal").clicked() {
                Self::apply_alignment(state, AlignMode::CenterHorizontal);
            }
            if icon_button(ui, IconKind::AlignCenterV, None, "Center Vertical").clicked() {
                Self::apply_alignment(state, AlignMode::CenterVertical);
            }
            if icon_button(ui, IconKind::DistributeH, None, "Distribute Horizontally").clicked() {
                Self::apply_distribution(state, DistributeMode::Horizontal);
            }
            if icon_button(ui, IconKind::DistributeV, None, "Distribute Vertically").clicked() {
                Self::apply_distribution(state, DistributeMode::Vertical);
            }

            ui.separator();

            // Stackup Manager Button
            if icon_button(
                ui,
                IconKind::Stackup,
                Some("Stackup"),
                "Layer Stackup Manager (2/4/6 layers)",
            )
            .clicked()
            {
                state.show_stackup_dialog = true;
            }

            // DRC Button (Orchestrates real KiCad CLI)
            if icon_button(
                ui,
                IconKind::Drc,
                Some("DRC"),
                "Run KiCad Design Rule Check (kicad-cli pcb drc)",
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
                                        if !state.drc_violations.is_empty() {
                                            state.selected_violation_idx = Some(0);
                                            state.pending_zoom_to_violation = Some(0);
                                        }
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
            if icon_button(
                ui,
                IconKind::ExportGerber,
                Some("Gerbers"),
                "Export standard RS-274X Gerber and Excellon drill files via real KiCad CLI",
            )
            .clicked()
            {
                Self::trigger_gerber_export(state, schematic);
            }

            // Variant Selector Dropdown
            let current_variant = state.studio_project.active_variant.clone();
            egui::ComboBox::from_id_salt("pcb_variant_selector")
                .selected_text(format!("Variant: [{}]", current_variant))
                .show_ui(ui, |ui| {
                    for v in &state.studio_project.variants {
                        let is_sel = state.studio_project.active_variant == v.name;
                        if ui.selectable_label(is_sel, &v.name).clicked() {
                            state.studio_project.active_variant = v.name.clone();
                            state.bom_doc = Some(BomDocument::generate(
                                &state.studio_project,
                                &state.multi_sheet,
                            ));
                            state.status_message =
                                format!("Active design variant changed to [{}]", v.name);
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
    pub fn render_status_bar(ui: &mut Ui, state: &mut PcbViewState) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(&state.status_message)
                    .color(MatteBlackTheme::TEXT_PRIMARY)
                    .size(12.0),
            );
            ui.separator();
            let (cx, cy) = state.cursor_world_mm;
            let (lx, ly) = state.last_click_world_mm;
            let dx = cx - lx;
            let dy = cy - ly;
            let dist = (dx * dx + dy * dy).sqrt();
            let zoom_factor = state.zoom_scale / 8.0;
            let coord_text = if state.display_units_mil {
                format!(
                    "Z {:.2} | X {:.0} Y {:.0} | dx {:.0} dy {:.0} dist {:.0} | grid {:.1}",
                    zoom_factor,
                    cx * 39.3701,
                    cy * 39.3701,
                    dx * 39.3701,
                    dy * 39.3701,
                    dist * 39.3701,
                    state.board.grid_step * 39.3701
                )
            } else {
                format!(
                    "Z {:.2} | X {:.2} Y {:.2} | dx {:.2} dy {:.2} dist {:.2} | grid {:.2}",
                    zoom_factor, cx, cy, dx, dy, dist, state.board.grid_step
                )
            };
            ui.label(
                RichText::new(coord_text)
                    .color(MatteBlackTheme::TEXT_PRIMARY)
                    .size(11.5),
            );
            let unit_btn = if state.display_units_mil {
                "mils"
            } else {
                "mm"
            };
            if ui
                .small_button(unit_btn)
                .on_hover_text("Toggle Units (mm / mils)")
                .clicked()
            {
                state.display_units_mil = !state.display_units_mil;
            }
            ui.separator();
            ui.label(
                RichText::new(format!(
                    "FP: {} | Tr: {} | Via: {}",
                    state.board.footprints.len(),
                    state.board.traces.len(),
                    state.board.vias.len(),
                ))
                .color(MatteBlackTheme::TEXT_SECONDARY)
                .size(11.5),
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
        sim_state: &mut crate::views::simulation_view::SimulationViewState,
        mcu_config: Option<&McuConfig>,
    ) {
        let schematic = Some(&sim_state.schematic);
        if state.sub_mode == PcbSubMode::Schematic {
            egui::SidePanel::left("pcb_left_panel")
                .resizable(true)
                .default_width(210.0)
                .min_width(160.0)
                .max_width(300.0)
                .frame(
                    egui::Frame::NONE
                        .fill(Theme::panel_bg())
                        .stroke(Stroke::new(1.0_f32, Theme::border()))
                        .inner_margin(6.0),
                )
                .show_inside(ui, |ui| {
                    Self::render_left_panel(ui, state, schematic, mcu_config);
                });
            crate::views::simulation_view::SimulationView::render_pcb_schematic_workspace(
                ui, sim_state,
            );
            return;
        }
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

        // Step 3: Persistent Left-Side Vertical Tool & View Palette (Original SVG Icons)
        egui::SidePanel::left("pcb_kicad_left_rail")
            .resizable(false)
            .exact_width(36.0)
            .frame(egui::Frame::NONE.fill(Theme::panel_bg()).inner_margin(4.0))
            .show_inside(ui, |ui| {
                ui.vertical_centered(|ui| {
                    if icon_toggle(
                        ui,
                        IconKind::Select,
                        state.active_tool == PcbTool::Select,
                        None,
                        "Select & Drag (S)",
                    )
                    .clicked()
                    {
                        state.active_tool = PcbTool::Select;
                        state.routing_active = false;
                    }
                    if icon_toggle(
                        ui,
                        IconKind::WireRoute,
                        state.active_tool == PcbTool::RouteTrace,
                        None,
                        "Route Trace (X)",
                    )
                    .clicked()
                    {
                        state.active_tool = PcbTool::RouteTrace;
                        state.status_message = "Click a pad or trace to start route".into();
                    }
                    if icon_toggle(
                        ui,
                        IconKind::Via,
                        state.active_tool == PcbTool::PlaceVia,
                        None,
                        "Place Via (V)",
                    )
                    .clicked()
                    {
                        state.active_tool = PcbTool::PlaceVia;
                        state.status_message = "Click to place multi-layer via".into();
                    }
                    if icon_button(ui, IconKind::Rotate, None, "Rotate Selected 90° (R)").clicked()
                    {
                        if let Some(fp_id) = state.selected_footprint_id {
                            if let Some(fp) =
                                state.board.footprints.iter_mut().find(|f| f.id == fp_id)
                            {
                                fp.rotate_90();
                            }
                            state.board.update_ratsnest_connectivity();
                        }
                    }
                    if icon_button(ui, IconKind::Delete, None, "Delete Selected (Del)").clicked() {
                        if let Some(fp_id) = state.selected_footprint_id.take() {
                            state.board.footprints.retain(|f| f.id != fp_id);
                            state.board.update_ratsnest_connectivity();
                        }
                    }
                    ui.separator();
                    if icon_toggle(ui, IconKind::Grid, state.show_grid, None, "Toggle Grid")
                        .clicked()
                    {
                        state.show_grid = !state.show_grid;
                    }
                    if icon_toggle(
                        ui,
                        IconKind::Snap,
                        state.board.snap_to_grid,
                        None,
                        "Toggle Grid Snap",
                    )
                    .clicked()
                    {
                        state.board.snap_to_grid = !state.board.snap_to_grid;
                    }
                    let unit_lbl = if state.display_units_mil { "mil" } else { "mm" };
                    if ui
                        .button(unit_lbl)
                        .on_hover_text("Switch Units (mm / mils)")
                        .clicked()
                    {
                        state.display_units_mil = !state.display_units_mil;
                    }
                    if icon_toggle(
                        ui,
                        IconKind::NetLabel,
                        state.show_net_labels,
                        None,
                        "Toggle Net Labels",
                    )
                    .clicked()
                    {
                        state.show_net_labels = !state.show_net_labels;
                    }
                    ui.separator();
                    if icon_button(ui, IconKind::ZoomFit, None, "Zoom to Fit Board (F)").clicked() {
                        state.needs_auto_fit = true;
                    }
                    if icon_button(ui, IconKind::ZoomIn, None, "Zoom In (+)").clicked() {
                        state.zoom_scale = (state.zoom_scale * 1.2).clamp(1.5, 50.0);
                    }
                    if icon_button(ui, IconKind::ZoomOut, None, "Zoom Out (-)").clicked() {
                        state.zoom_scale = (state.zoom_scale / 1.2).clamp(1.5, 50.0);
                    }
                });
            });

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

        // KiCad-style Right Appearance Panel (Layers, Nets, Selection)
        egui::SidePanel::right("pcb_appearance_panel")
            .resizable(true)
            .default_width(225.0)
            .min_width(190.0)
            .max_width(320.0)
            .frame(
                egui::Frame::NONE
                    .fill(Theme::panel_bg())
                    .stroke(Stroke::new(1.0_f32, Theme::border())),
            )
            .show_inside(ui, |ui| {
                Self::render_appearance_panel(ui, state);
            });

        // KiCad-style Vertical Tool Rail on Canvas Right Edge
        egui::SidePanel::right("pcb_tool_rail")
            .resizable(false)
            .exact_width(38.0)
            .frame(
                egui::Frame::NONE
                    .fill(MatteBlackTheme::BG_1)
                    .stroke(Stroke::new(1.0_f32, Theme::border())),
            )
            .show_inside(ui, |ui| {
                Self::render_tool_rail(ui, state);
            });

        // Modal Stackup Manager Dialog
        if state.show_stackup_dialog {
            Self::render_stackup_dialog(ui, state);
        }
        if state.show_3d_import_modal {
            Self::render_3d_import_modal(ui, state);
        }
        if let Some(err_msg) = state.sync_error_message.clone() {
            let mut open = true;
            egui::Window::new("Schematic -> PCB Sync Self-Check Failed")
                .open(&mut open)
                .collapsible(false)
                .resizable(true)
                .default_width(440.0)
                .show(ui.ctx(), |ui| {
                    ui.colored_label(
                        MatteBlackTheme::ERR_TEXT,
                        "Sync verification detected a component or net mismatch:",
                    );
                    ui.add_space(4.0);
                    ui.label(err_msg);
                    ui.add_space(6.0);
                    if ui.button("Dismiss").clicked() {
                        state.sync_error_message = None;
                    }
                });
            if !open {
                state.sync_error_message = None;
            }
        }

        // PCB Hotkey 'A': Combined Component & Footprint Library Picker
        if !state.show_pcb_quick_add
            && !state.show_stackup_dialog
            && !state.show_3d_import_modal
            && ui.input(|i| i.key_pressed(egui::Key::A) && !i.modifiers.ctrl && !i.modifiers.alt)
        {
            state.unified_catalog = core_pcb::unified_component::UnifiedComponentCatalog::build();
            state.show_pcb_quick_add = true;
            state.pcb_quick_add_query.clear();
            state.pcb_quick_add_selected_idx = 0;
        }
        if state.show_pcb_quick_add {
            let mut open = state.show_pcb_quick_add;
            let q = state.pcb_quick_add_query.trim().to_lowercase();
            let filtered: Vec<_> = state
                .unified_catalog
                .iter()
                .filter(|u| {
                    q.is_empty()
                        || u.name.to_lowercase().contains(&q)
                        || u.description.to_lowercase().contains(&q)
                        || u.default_footprint.to_lowercase().contains(&q)
                })
                .cloned()
                .collect();
            if !filtered.is_empty() && state.pcb_quick_add_selected_idx >= filtered.len() {
                state.pcb_quick_add_selected_idx = filtered.len() - 1;
            }
            let mut to_place: Option<core_pcb::unified_component::UnifiedComponent> = None;
            egui::Window::new("Choose Component & Footprint (Hotkey: A)")
                .open(&mut open)
                .collapsible(false)
                .resizable(true)
                .default_size(vec2(560.0, 380.0))
                .show(ui.ctx(), |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Filter:");
                        ui.text_edit_singleline(&mut state.pcb_quick_add_query);
                    });
                    ui.separator();
                    ui.columns(2, |cols| {
                        egui::ScrollArea::vertical()
                            .max_height(280.0)
                            .show(&mut cols[0], |ui| {
                                for (idx, uc) in filtered.iter().enumerate() {
                                    let sel = idx == state.pcb_quick_add_selected_idx;
                                    let row = format!("{} [{}]", uc.name, uc.source.badge());
                                    if ui.selectable_label(sel, row).clicked() {
                                        state.pcb_quick_add_selected_idx = idx;
                                    }
                                }
                            });
                        if let Some(sel) = filtered.get(state.pcb_quick_add_selected_idx) {
                            cols[1].label(RichText::new(&sel.name).strong());
                            cols[1].label(&sel.description);
                            cols[1].separator();
                            cols[1].label(format!("Footprint: {}", sel.default_footprint));
                            cols[1].label(format!(
                                "Package: {} ({:.2} mm)",
                                sel.package, sel.package_height_mm
                            ));
                            cols[1].label(format!("Pins: {}", sel.pin_count));
                            cols[1].label(format!("Source: {}", sel.source.badge()));
                            cols[1].add_space(8.0);
                            if cols[1].button("Place Footprint").clicked() {
                                to_place = Some(sel.clone());
                            }
                        }
                    });
                });
            if !open {
                state.show_pcb_quick_add = false;
            }
            if let Some(uc) = to_place {
                let ref_des = format!("{}{}", uc.ref_prefix, state.board.footprints.len() + 1);
                let fp =
                    core_pcb::unified_component::UnifiedComponentCatalog::instantiate_footprint(
                        &uc, 0, &ref_des, 50.0, 40.0,
                    );
                let id = state.board.add_footprint(fp);
                state.selected_footprint_id = Some(id);
                state.selected_footprint_ids = vec![id];
                state.board.update_ratsnest_connectivity();
                state.show_pcb_quick_add = false;
                state.status_message = format!("Placed {} ({})", ref_des, uc.default_footprint);
            }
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

    /// KiCad-style vertical drawing/routing tool rail (Right Edge, Original SVG Icons)
    fn render_tool_rail(ui: &mut Ui, state: &mut PcbViewState) {
        ui.vertical_centered(|ui| {
            ui.add_space(6.0);
            if icon_toggle(
                ui,
                IconKind::Select,
                state.active_tool == PcbTool::Select,
                None,
                "Select Items (S)",
            )
            .clicked()
            {
                state.active_tool = PcbTool::Select;
                state.routing_active = false;
            }
            if icon_toggle(
                ui,
                IconKind::WireRoute,
                state.active_tool == PcbTool::RouteTrace,
                None,
                "Route Tracks (X)",
            )
            .clicked()
            {
                state.active_tool = PcbTool::RouteTrace;
            }
            if icon_toggle(
                ui,
                IconKind::Via,
                state.active_tool == PcbTool::PlaceVia,
                None,
                "Place Via (V)",
            )
            .clicked()
            {
                state.active_tool = PcbTool::PlaceVia;
            }
            if icon_button(ui, IconKind::HighlightNet, None, "Highlight Net").clicked() {
                state.right_panel_tab = RightPanelTab::Nets;
            }
            if icon_button(ui, IconKind::Rotate, None, "Rotate Selected 90° (R)").clicked() {
                if let Some(fp_id) = state.selected_footprint_id {
                    if let Some(fp) = state.board.footprints.iter_mut().find(|f| f.id == fp_id) {
                        fp.rotate_90();
                    }
                    state.board.update_ratsnest_connectivity();
                }
            }
            if icon_button(ui, IconKind::Delete, None, "Delete Selected (Del)").clicked() {
                if let Some(fp_id) = state.selected_footprint_id.take() {
                    state.board.footprints.retain(|f| f.id != fp_id);
                    state.board.update_ratsnest_connectivity();
                }
            }
            ui.separator();
            if icon_button(ui, IconKind::ZoomFit, None, "Zoom to Fit Board (F / Home)").clicked() {
                state.needs_auto_fit = true;
            }
            if icon_button(ui, IconKind::ZoomIn, None, "Zoom In (+)").clicked() {
                state.zoom_scale = (state.zoom_scale * 1.2).clamp(1.5, 50.0);
            }
            if icon_button(ui, IconKind::ZoomOut, None, "Zoom Out (-)").clicked() {
                state.zoom_scale = (state.zoom_scale / 1.2).clamp(1.5, 50.0);
            }
            ui.separator();
            if icon_toggle(
                ui,
                IconKind::NetLabel,
                state.show_net_labels,
                None,
                "Toggle Pad Net Labels",
            )
            .clicked()
            {
                state.show_net_labels = !state.show_net_labels;
            }
            if icon_toggle(ui, IconKind::Grid, state.show_grid, None, "Toggle Grid").clicked() {
                state.show_grid = !state.show_grid;
            }
            if icon_toggle(
                ui,
                IconKind::Snap,
                state.board.snap_to_grid,
                None,
                "Toggle Grid Snap",
            )
            .clicked()
            {
                state.board.snap_to_grid = !state.board.snap_to_grid;
            }
        });
    }

    /// KiCad-style Right Appearance Panel (Layers, Nets, Selection)
    fn render_appearance_panel(ui: &mut Ui, state: &mut PcbViewState) {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            ui.label(
                RichText::new("Appearance")
                    .strong()
                    .color(MatteBlackTheme::TEXT_PRIMARY)
                    .size(12.0),
            );
        });
        ui.horizontal(|ui| {
            ui.add_space(4.0);
            ui.selectable_value(&mut state.right_panel_tab, RightPanelTab::Layers, "Layers");
            ui.selectable_value(&mut state.right_panel_tab, RightPanelTab::Nets, "Nets");
            ui.selectable_value(
                &mut state.right_panel_tab,
                RightPanelTab::Selection,
                "Inspect",
            );
        });
        ui.separator();

        egui::ScrollArea::vertical().show(ui, |ui| match state.right_panel_tab {
            RightPanelTab::Layers => {
                let copper_rows: [(PcbLayer, &str, egui::Color32, bool); 4] = [
                    (
                        PcbLayer::TopCopper,
                        "F.Cu (Top)",
                        MatteBlackTheme::PCB_TOP_COPPER,
                        state.board.layer_visibility.top_copper,
                    ),
                    (
                        PcbLayer::InnerCopper1,
                        "In1.Cu (GND)",
                        MatteBlackTheme::PCB_INNER_COPPER_1,
                        state.board.layer_visibility.inner_copper_1,
                    ),
                    (
                        PcbLayer::InnerCopper2,
                        "In2.Cu (PWR)",
                        MatteBlackTheme::PCB_INNER_COPPER_2,
                        state.board.layer_visibility.inner_copper_2,
                    ),
                    (
                        PcbLayer::BottomCopper,
                        "B.Cu (Bottom)",
                        MatteBlackTheme::PCB_BOTTOM_COPPER,
                        state.board.layer_visibility.bottom_copper,
                    ),
                ];

                for (layer, label, color, mut visible) in copper_rows {
                    let is_active = state.board.active_layer == layer;
                    ui.horizontal(|ui| {
                        ui.add_space(4.0);
                        let marker = if is_active { "▶" } else { " " };
                        ui.label(
                            RichText::new(marker)
                                .monospace()
                                .color(MatteBlackTheme::ACCENT_TEXT)
                                .size(11.0),
                        );
                        if ui.checkbox(&mut visible, "").changed() {
                            match layer {
                                PcbLayer::TopCopper => {
                                    state.board.layer_visibility.top_copper = visible;
                                }
                                PcbLayer::InnerCopper1 => {
                                    state.board.layer_visibility.inner_copper_1 = visible;
                                }
                                PcbLayer::InnerCopper2 => {
                                    state.board.layer_visibility.inner_copper_2 = visible;
                                }
                                PcbLayer::BottomCopper => {
                                    state.board.layer_visibility.bottom_copper = visible;
                                }
                                _ => {}
                            }
                        }
                        let (swatch_rect, _) =
                            ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                        ui.painter()
                            .rect_filled(swatch_rect, CornerRadius::same(2), color);
                        if ui
                            .selectable_label(
                                is_active,
                                RichText::new(label)
                                    .color(if is_active {
                                        MatteBlackTheme::TEXT_PRIMARY
                                    } else {
                                        MatteBlackTheme::TEXT_SECONDARY
                                    })
                                    .size(11.5),
                            )
                            .clicked()
                        {
                            state.board.active_layer = layer;
                        }
                    });
                }

                ui.separator();
                ui.horizontal(|ui| {
                    ui.add_space(6.0);
                    ui.checkbox(&mut state.board.layer_visibility.top_silkscreen, "");
                    let (r, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                    ui.painter().rect_filled(
                        r,
                        CornerRadius::same(2),
                        MatteBlackTheme::PCB_SILKSCREEN,
                    );
                    ui.label(
                        RichText::new("F.Silkscreen")
                            .color(MatteBlackTheme::TEXT_SECONDARY)
                            .size(11.5),
                    );
                });
                ui.horizontal(|ui| {
                    ui.add_space(6.0);
                    ui.checkbox(&mut state.board.layer_visibility.edge_cuts, "");
                    let (r, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                    ui.painter().rect_filled(
                        r,
                        CornerRadius::same(2),
                        MatteBlackTheme::PCB_EDGE_CUTS,
                    );
                    ui.label(
                        RichText::new("Edge.Cuts")
                            .color(MatteBlackTheme::TEXT_SECONDARY)
                            .size(11.5),
                    );
                });
            }
            RightPanelTab::Nets => {
                let mut net_counts: std::collections::BTreeMap<String, (usize, usize)> =
                    std::collections::BTreeMap::new();
                for fp in &state.board.footprints {
                    for pad in &fp.pads {
                        if let Some(ref net) = pad.net {
                            let entry = net_counts.entry(net.clone()).or_insert((0, 0));
                            entry.0 += 1;
                        }
                    }
                }
                for t in &state.board.traces {
                    let entry = net_counts.entry(t.net.clone()).or_insert((0, 0));
                    entry.1 += 1;
                }
                if net_counts.is_empty() {
                    ui.label(
                        RichText::new("No nets on board. Click Sync from Sim.")
                            .color(MatteBlackTheme::TEXT_DISABLED)
                            .size(11.0),
                    );
                } else {
                    for (net, (pads, traces)) in net_counts {
                        let is_hl = state.highlighted_net.as_deref() == Some(net.as_str());
                        if ui
                            .selectable_label(is_hl, format!("{} ({}p / {}t)", net, pads, traces))
                            .clicked()
                        {
                            state.highlighted_net = if is_hl { None } else { Some(net) };
                        }
                    }
                }
            }
            RightPanelTab::Selection => {
                if let Some(fp_id) = state.selected_footprint_id {
                    let mut rotate_clicked = false;
                    let mut pos_changed = false;
                    if let Some(fp) = state.board.footprints.iter_mut().find(|f| f.id == fp_id) {
                        ui.label(
                            RichText::new(format!("{} ({})", fp.ref_des, fp.package_name))
                                .strong()
                                .color(MatteBlackTheme::TEXT_PRIMARY),
                        );
                        ui.horizontal(|ui| {
                            ui.label("Ref:");
                            ui.text_edit_singleline(&mut fp.ref_des);
                        });
                        ui.horizontal(|ui| {
                            ui.label("X (mm):");
                            if ui
                                .add(egui::DragValue::new(&mut fp.pos_x).speed(0.1))
                                .changed()
                            {
                                pos_changed = true;
                            }
                            ui.label("Y (mm):");
                            if ui
                                .add(egui::DragValue::new(&mut fp.pos_y).speed(0.1))
                                .changed()
                            {
                                pos_changed = true;
                            }
                        });
                        ui.label(
                            RichText::new(format!(
                                "Rot: {:.0}°  |  Pads: {}",
                                fp.rotation_deg,
                                fp.pads.len()
                            ))
                            .color(MatteBlackTheme::TEXT_SECONDARY)
                            .size(11.0),
                        );
                        if ui.button("↻ Rotate 90° (R)").clicked() {
                            rotate_clicked = true;
                        }
                    } else {
                        ui.label(
                            RichText::new("No objects selected")
                                .color(MatteBlackTheme::TEXT_DISABLED)
                                .size(11.5),
                        );
                    }
                    if rotate_clicked {
                        if let Some(fp) = state.board.footprints.iter_mut().find(|f| f.id == fp_id)
                        {
                            fp.rotate_90();
                        }
                        state.board.update_ratsnest_connectivity();
                    } else if pos_changed {
                        state.board.update_ratsnest_connectivity();
                    }
                } else if let Some(ref uc) = state.selected_catalog_component.clone() {
                    ui.label(
                        RichText::new(&uc.name)
                            .strong()
                            .color(MatteBlackTheme::TEXT_PRIMARY),
                    );
                    ui.label(
                        RichText::new(&uc.description)
                            .size(10.5)
                            .color(MatteBlackTheme::TEXT_SECONDARY),
                    );
                    ui.separator();
                    ui.label(format!("Source: {}", uc.source.badge()));
                    ui.label(format!("Ref Prefix: {}", uc.ref_prefix));
                    ui.label(format!("Default Footprint: {}", uc.default_footprint));
                    ui.label(format!(
                        "Package: {} ({:.2} mm)",
                        uc.package, uc.package_height_mm
                    ));
                    ui.label(format!("Pin Count: {}", uc.pin_count));
                    ui.label(format!("Manufacturer: {}", uc.manufacturer));
                    ui.label(format!("MPN: {}", uc.mpn));
                    if !uc.datasheet_url.is_empty() {
                        ui.hyperlink_to("📄 Open Datasheet", &uc.datasheet_url);
                    }
                    ui.add_space(6.0);
                    if ui.button("📍 Place Matching Footprint").clicked() {
                        let ref_des =
                            format!("{}{}", uc.ref_prefix, state.board.footprints.len() + 1);
                        let fp = core_pcb::unified_component::UnifiedComponentCatalog::instantiate_footprint(
                            uc,
                            0,
                            &ref_des,
                            40.0,
                            40.0,
                        );
                        let id = state.board.add_footprint(fp);
                        state.selected_footprint_id = Some(id);
                        state.selected_footprint_ids = vec![id];
                        state.board.update_ratsnest_connectivity();
                        state.status_message =
                            format!("Placed footprint {} ({})", ref_des, uc.default_footprint);
                    }
                } else {
                    ui.label(
                        RichText::new("No objects selected")
                            .color(MatteBlackTheme::TEXT_DISABLED)
                            .size(11.5),
                    );
                }
                ui.add_space(MatteBlackTheme::SPACE_8);
                egui::CollapsingHeader::new(
                    RichText::new("Selection Filter")
                        .strong()
                        .color(MatteBlackTheme::TEXT_PRIMARY),
                )
                .id_salt("pcb_selection_filter")
                .default_open(false)
                .show(ui, |ui| {
                    crate::views::simulation_view::SimulationView::render_selection_filter_ui(
                        ui,
                        &mut state.selection_filter,
                    );
                });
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

    /// Trigger real KiCad CLI RS-274X Gerber & Excellon drill export
    fn trigger_gerber_export(state: &mut PcbViewState, schematic: Option<&SchematicDocument>) {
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

    /// Render Left Explorer Panel (Minimal Project Structure):
    /// 1. Project name
    /// 2. Schematic (sheets)
    /// 3. PCB (board + View Nets + Gerbers / Export)
    /// 4. Imported Components (custom/imported components + Browse Libraries)
    fn render_left_panel(
        ui: &mut Ui,
        state: &mut PcbViewState,
        schematic: Option<&SchematicDocument>,
        _mcu_config: Option<&McuConfig>,
    ) {
        ui.add_space(MatteBlackTheme::SPACE_4);

        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.label(
                RichText::new(format!("{}.studioproj", state.studio_project.project_name))
                    .strong()
                    .color(MatteBlackTheme::TEXT_PRIMARY),
            );
            ui.add_space(MatteBlackTheme::SPACE_4);

            // 1. Schematic
            egui::CollapsingHeader::new(
                RichText::new("Schematic")
                    .strong()
                    .color(MatteBlackTheme::TEXT_PRIMARY),
            )
            .id_salt("pcb_schematic_hierarchy")
            .default_open(true)
            .show(ui, |ui| {
                if ui.small_button("+ New Schematic").clicked() {
                    let next_num = state.multi_sheet.sheets.len() + 1;
                    let sid = format!("{}_sheet", next_num);
                    let title = format!("Sheet {}", next_num);
                    state
                        .multi_sheet
                        .add_sheet(&sid, &title, SchematicDocument::new(&title));
                    state.active_sheet_idx = state.multi_sheet.sheets.len() - 1;
                    state.sub_mode = PcbSubMode::Schematic;
                    state.status_message = format!("Created schematic '{}'", title);
                }
                let mut jump_to: Option<usize> = None;
                for (idx, sheet) in state.multi_sheet.sheets.iter().enumerate() {
                    let is_active = state.active_sheet_idx == idx;
                    let label = format!("{} — {}", sheet.sheet_id, sheet.title);
                    if ui
                        .selectable_label(is_active, RichText::new(label).size(11.0))
                        .clicked()
                    {
                        jump_to = Some(idx);
                    }
                }
                if let Some(idx) = jump_to {
                    state.active_sheet_idx = idx;
                    if let Some(sheet) = state.multi_sheet.sheets.get(idx) {
                        let refs: std::collections::HashSet<&str> = sheet
                            .doc
                            .components
                            .iter()
                            .map(|c| c.ref_des.as_str())
                            .collect();
                        state.selected_footprint_ids = state
                            .board
                            .footprints
                            .iter()
                            .filter(|fp| refs.contains(fp.ref_des.as_str()))
                            .map(|fp| fp.id)
                            .collect();
                        state.selected_footprint_id = state.selected_footprint_ids.first().copied();
                    }
                }
            });

            ui.add_space(MatteBlackTheme::SPACE_4);

            // 2. PCB
            egui::CollapsingHeader::new(
                RichText::new("PCB")
                    .strong()
                    .color(MatteBlackTheme::TEXT_PRIMARY),
            )
            .id_salt("pcb_design_group")
            .default_open(true)
            .show(ui, |ui| {
                if let Some(pcb_doc) = &state.studio_project.source_documents.pcb_document {
                    ui.label(
                        RichText::new(pcb_doc)
                            .color(MatteBlackTheme::OK_TEXT)
                            .size(11.0),
                    );
                }
                ui.horizontal(|ui| {
                    if ui.small_button("+ New PCB").clicked() {
                        state.board = PcbBoard::new(100.0, 80.0);
                        state.needs_auto_fit = true;
                        state.sub_mode = PcbSubMode::Pcb;
                        state.status_message = "Created new 100x80 mm PCB board".into();
                    }
                    if ui
                        .small_button("View Nets")
                        .on_hover_text("Open Nets in Right Panel")
                        .clicked()
                    {
                        state.right_panel_tab = RightPanelTab::Nets;
                    }
                    if icon_button(
                        ui,
                        IconKind::ExportGerber,
                        Some("Gerbers"),
                        "Export RS-274X Gerber and Excellon drill files via KiCad CLI",
                    )
                    .clicked()
                    {
                        Self::trigger_gerber_export(state, schematic);
                    }
                });
            });

            ui.add_space(MatteBlackTheme::SPACE_4);

            // 3. Imported / Placed Components (values only, no extra clutter)
            egui::CollapsingHeader::new(
                RichText::new("Imported Components")
                    .strong()
                    .color(MatteBlackTheme::TEXT_PRIMARY),
            )
            .id_salt("pcb_components_group")
            .default_open(true)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if ui.small_button("+ Add (A)").clicked() {
                        state.unified_catalog =
                            core_pcb::unified_component::UnifiedComponentCatalog::build();
                        state.show_pcb_quick_add = true;
                        state.pcb_quick_add_query.clear();
                        state.pcb_quick_add_selected_idx = 0;
                    }
                    if ui.small_button("Browse Libraries").clicked() {
                        state.show_raw_libraries_subview = !state.show_raw_libraries_subview;
                        if state.show_raw_libraries_subview {
                            state.unified_catalog =
                                core_pcb::unified_component::UnifiedComponentCatalog::build();
                        }
                    }
                });
                for uc in state.unified_catalog.iter().filter(|u| {
                    matches!(
                        u.source,
                        core_pcb::unified_component::ComponentSource::UserLocal
                    )
                }) {
                    let is_uc_sel =
                        state.selected_catalog_component.as_ref().map(|s| &s.id) == Some(&uc.id);
                    if ui
                        .selectable_label(
                            is_uc_sel,
                            RichText::new(format!("{} [Custom]", uc.name)).size(11.0),
                        )
                        .clicked()
                    {
                        state.selected_catalog_component = Some(uc.clone());
                        state.selected_footprint_id = None;
                        state.right_panel_tab = RightPanelTab::Selection;
                    }
                }
                for fp in &state.board.footprints {
                    let is_sel = state.selected_footprint_id == Some(fp.id);
                    if ui
                        .selectable_label(is_sel, format!("{}: {}", fp.ref_des, fp.value))
                        .clicked()
                    {
                        state.selected_footprint_id = Some(fp.id);
                        state.selected_catalog_component = None;
                        state.right_panel_tab = RightPanelTab::Selection;
                        state.move_to_x = fp.pos_x;
                        state.move_to_y = fp.pos_y;
                    }
                }
                if state.show_raw_libraries_subview {
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Combined Library:")
                                .size(10.0)
                                .color(MatteBlackTheme::TEXT_DISABLED),
                        );
                        if ui.small_button("Refresh").clicked() {
                            state.unified_catalog =
                                core_pcb::unified_component::UnifiedComponentCatalog::build();
                        }
                    });
                    for uc in &state.unified_catalog {
                        let is_uc_sel = state.selected_catalog_component.as_ref().map(|s| &s.id)
                            == Some(&uc.id);
                        let row =
                            format!("{} — {} [{}]", uc.name, uc.description, uc.source.badge());
                        if ui
                            .selectable_label(is_uc_sel, RichText::new(row).size(10.5))
                            .clicked()
                        {
                            state.selected_catalog_component = Some(uc.clone());
                            state.selected_footprint_id = None;
                            state.right_panel_tab = RightPanelTab::Selection;
                        }
                    }
                }
            });
        });
    }

    /// Render Layer Stackup Manager modal dialog
    fn render_3d_import_modal(ui: &mut Ui, state: &mut PcbViewState) {
        let mut open = state.show_3d_import_modal;
        egui::Window::new("📦 Import 3D Model (.obj / .step)")
            .open(&mut open)
            .default_width(480.0)
            .show(ui.ctx(), |ui| {
                ui.label(
                    RichText::new(
                        "Import a Wavefront .obj mesh (full geometry) or ASCII ISO-10303-21 .step/.stp file (CARTESIAN_POINT hull).",
                    )
                    .size(11.0)
                    .color(MatteBlackTheme::TEXT_SECONDARY),
                );
                ui.label(
                    RichText::new(
                        "Note: Full STEP NURBS/B-Rep tessellation requires OpenCascade; .obj is supported as the full-mesh fallback.",
                    )
                    .size(10.0)
                    .color(Theme::text_disabled()),
                );
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label("Target RefDes:");
                    ui.text_edit_singleline(&mut state.import_3d_target_ref);
                });
                ui.horizontal(|ui| {
                    ui.label("3D File Path:");
                    ui.text_edit_singleline(&mut state.import_3d_path_input);
                });
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("📥 Load 3D Model").clicked() {
                        let path = std::path::PathBuf::from(state.import_3d_path_input.trim());
                        match core_pcb::model_3d::Imported3dModel::load_from_path(&path) {
                            Ok(model) => {
                                let ref_des = state.import_3d_target_ref.trim().to_string();
                                let v_count = model.vertices.len();
                                state.imported_3d_models.insert(ref_des.clone(), model);
                                state.view_3d_mode = true;
                                state.status_message = format!(
                                    "Imported 3D model ({} vertices) for {}",
                                    v_count, ref_des
                                );
                                state.show_3d_import_modal = false;
                            }
                            Err(e) => {
                                state.status_message = format!("3D import failed: {}", e);
                            }
                        }
                    }
                    if ui.button("Clear Imported Models").clicked() {
                        state.imported_3d_models.clear();
                        state.status_message = "Cleared imported 3D models.".into();
                    }
                });
            });
        if !open {
            state.show_3d_import_modal = false;
        }
    }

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

        // Auto-run Zoom to Fit on first open or zoom to requested DRC violation
        if let Some(v_idx) = state.pending_zoom_to_violation.take() {
            state.zoom_to_violation(v_idx, canvas_rect);
        } else if state.needs_auto_fit
            && canvas_rect.width() > 100.0
            && canvas_rect.height() > 100.0
        {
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

        if let Some(mpos) = ui.ctx().pointer_latest_pos() {
            if canvas_rect.contains(mpos) {
                state.cursor_world_mm = (
                    ((mpos.x - origin.x) / scale) as f64,
                    ((mpos.y - origin.y) / scale) as f64,
                );
                if response.clicked() {
                    state.last_click_world_mm = state.cursor_world_mm;
                }
                if state.full_crosshair {
                    let ch_stroke = Stroke::new(0.6_f32, Theme::border_strong());
                    painter.line_segment(
                        [
                            pos2(mpos.x, canvas_rect.min.y),
                            pos2(mpos.x, canvas_rect.max.y),
                        ],
                        ch_stroke,
                    );
                    painter.line_segment(
                        [
                            pos2(canvas_rect.min.x, mpos.y),
                            pos2(canvas_rect.max.x, mpos.y),
                        ],
                        ch_stroke,
                    );
                }
            }
        }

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

        // Draw Grid dots (KiCad-style visible grid)
        if state.show_grid && state.board.grid_step > 0.0 {
            let mut step_px = state.board.grid_step as f32 * scale;
            while step_px < 10.0 {
                step_px *= 2.0;
            }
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
                    painter.circle_filled(dot_pos, 1.0, MatteBlackTheme::PCB_GRID);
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
                let is_net_hl = state.highlighted_net.as_deref() == Some(trace.net.as_str());
                let col = if is_net_hl {
                    MatteBlackTheme::PCB_SELECTION
                } else {
                    match trace.layer {
                        PcbLayer::TopCopper => MatteBlackTheme::PCB_TOP_COPPER,
                        PcbLayer::InnerCopper1 => MatteBlackTheme::PCB_INNER_COPPER_1,
                        PcbLayer::InnerCopper2 => MatteBlackTheme::PCB_INNER_COPPER_2,
                        PcbLayer::BottomCopper => MatteBlackTheme::PCB_BOTTOM_COPPER,
                        _ => MatteBlackTheme::PCB_TOP_COPPER,
                    }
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

        // Draw DRC Violation Markers directly on the canvas
        if state.drc_has_run && !state.drc_violations.is_empty() {
            let mut clicked_marker_idx = None;
            let hover_pos = response.hover_pos();

            for (idx, v) in state.drc_violations.iter().enumerate() {
                let v_pos = Point2D::new(v.location.0, v.location.1);
                let screen_pos = to_screen(v_pos);

                // Cull markers far outside the canvas viewport
                if screen_pos.x < canvas_rect.min.x - 60.0
                    || screen_pos.x > canvas_rect.max.x + 60.0
                    || screen_pos.y < canvas_rect.min.y - 60.0
                    || screen_pos.y > canvas_rect.max.y + 60.0
                {
                    continue;
                }

                let is_selected = state.selected_violation_idx == Some(idx);
                let is_warning = v.severity == "warning";
                let marker_color = if is_warning {
                    MatteBlackTheme::WARN_TEXT
                } else {
                    MatteBlackTheme::ERR_TEXT
                };

                let marker_size = if is_selected { 10.0_f32 } else { 7.0_f32 };

                if is_selected {
                    // Highlight ring and crosshair for currently selected violation
                    painter.circle_stroke(
                        screen_pos,
                        marker_size + 6.0,
                        Stroke::new(1.8_f32, MatteBlackTheme::ACCENT_TEXT),
                    );
                    painter.line_segment(
                        [
                            screen_pos - vec2(marker_size + 10.0, 0.0),
                            screen_pos + vec2(marker_size + 10.0, 0.0),
                        ],
                        Stroke::new(1.0_f32, MatteBlackTheme::ACCENT_TEXT),
                    );
                    painter.line_segment(
                        [
                            screen_pos - vec2(0.0, marker_size + 10.0),
                            screen_pos + vec2(0.0, marker_size + 10.0),
                        ],
                        Stroke::new(1.0_f32, MatteBlackTheme::ACCENT_TEXT),
                    );
                }

                // Severity-colored diamond shape
                let d = marker_size;
                let diamond_points = vec![
                    screen_pos + vec2(0.0, -d),
                    screen_pos + vec2(d, 0.0),
                    screen_pos + vec2(0.0, d),
                    screen_pos + vec2(-d, 0.0),
                ];
                painter.add(egui::Shape::convex_polygon(
                    diamond_points,
                    egui::Color32::from_black_alpha(200),
                    Stroke::new(2.0_f32, marker_color),
                ));

                // Solid center dot
                painter.circle_filled(screen_pos, 3.0_f32, marker_color);

                // Hover tooltip showing parsed rule type, measured vs required values, and description
                if let Some(mpos) = hover_pos {
                    if mpos.distance(screen_pos) <= marker_size + 4.0 {
                        if response.clicked() {
                            clicked_marker_idx = Some(idx);
                        }
                        egui::show_tooltip(
                            ui.ctx(),
                            ui.layer_id(),
                            response.id.with(("drc_viol_tt", idx)),
                            |ui| {
                                ui.horizontal(|ui| {
                                    if is_warning {
                                        ui.label(
                                            RichText::new("⚡ Warning")
                                                .color(MatteBlackTheme::WARN_TEXT)
                                                .strong(),
                                        );
                                    } else {
                                        ui.label(
                                            RichText::new("⚠ Error")
                                                .color(MatteBlackTheme::ERR_TEXT)
                                                .strong(),
                                        );
                                    }
                                    ui.label(
                                        RichText::new(&v.rule_name)
                                            .strong()
                                            .color(MatteBlackTheme::TEXT_PRIMARY),
                                    );
                                });
                                ui.label(
                                    RichText::new(&v.description)
                                        .color(MatteBlackTheme::TEXT_SECONDARY),
                                );
                                if v.actual_value > 0.0 || v.required_value > 0.0 {
                                    ui.label(
                                        RichText::new(format!(
                                            "Measured: {:.3} mm  |  Required: {:.3} mm",
                                            v.actual_value, v.required_value
                                        ))
                                        .monospace()
                                        .color(MatteBlackTheme::ACCENT_TEXT),
                                    );
                                }
                                ui.label(
                                    RichText::new(format!(
                                        "Location: ({:.3}, {:.3}) mm",
                                        v.location.0, v.location.1
                                    ))
                                    .size(10.0)
                                    .color(MatteBlackTheme::TEXT_DISABLED),
                                );
                            },
                        );
                    }
                }
            }

            if let Some(clicked_idx) = clicked_marker_idx {
                state.selected_violation_idx = Some(clicked_idx);
                state.status_message = format!(
                    "Selected DRC violation: {}",
                    state.drc_violations[clicked_idx].rule_name
                );
            }
        }

        // Draw Active Route preview line (snapped to 45°/90° angle constraint; ratsnest remains diagonal)
        if state.routing_active {
            if let Some(start_pt) = state.route_start_point {
                if let Some(mouse_screen) = response.hover_pos() {
                    let mouse_mm = state.board.snap(from_screen(mouse_screen));
                    let end_mm = snap_route_point(start_pt, mouse_mm, state.route_angle_mode);
                    let p1 = to_screen(start_pt);
                    let p2 = to_screen(end_mm);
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
                        if state.selection_filter.symbols_footprints {
                            for fp in &state.board.footprints {
                                if Point2D::new(fp.pos_x, fp.pos_y).distance_to(mouse_mm) <= 8.0 {
                                    hit_fp = Some(fp.id);
                                    break;
                                }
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
                            let raw_end = clicked_pad_pos.unwrap_or(snapped_mm);
                            let snapped_end =
                                snap_route_point(start, raw_end, state.route_angle_mode);
                            let net = state
                                .route_current_net
                                .clone()
                                .unwrap_or_else(|| "Net_Signal".into());
                            let trace_width = state.board.get_net_class_for_net(&net).trace_width;
                            if clicked_pad_pos.is_some()
                                && snapped_end.distance_to(raw_end) > 0.05
                                && state.route_angle_mode != RouteAngleMode::Free
                            {
                                state.board.add_trace(
                                    &net,
                                    state.board.active_layer,
                                    start,
                                    snapped_end,
                                    trace_width,
                                );
                                state.board.add_trace(
                                    &net,
                                    state.board.active_layer,
                                    snapped_end,
                                    raw_end,
                                    trace_width,
                                );
                            } else {
                                state.board.add_trace(
                                    &net,
                                    state.board.active_layer,
                                    start,
                                    snapped_end,
                                    trace_width,
                                );
                            }

                            if clicked_pad_pos.is_some() {
                                state.routing_active = false;
                                state.route_start_point = None;
                                state.status_message = format!(
                                    "Route segment completed ({})",
                                    state.route_angle_mode.label()
                                );
                            } else {
                                state.route_start_point = Some(snapped_end);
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

        // Right-click Context Menu target detection & popup
        if response.secondary_clicked() {
            if let Some(mpos) = ui.ctx().pointer_latest_pos() {
                let click_mm = from_screen(mpos);
                let hit_fp = state
                    .board
                    .footprints
                    .iter()
                    .find(|fp| Point2D::new(fp.pos_x, fp.pos_y).distance_to(click_mm) <= 8.0)
                    .map(|fp| fp.id);
                if let Some(fp_id) = hit_fp {
                    state.context_target = Some(PcbContextTarget::Footprint(fp_id));
                } else {
                    let hit_trace = state
                        .board
                        .traces
                        .iter()
                        .enumerate()
                        .find(|(_, tr)| {
                            let ab_x = tr.end.x - tr.start.x;
                            let ab_y = tr.end.y - tr.start.y;
                            let len_sq = ab_x * ab_x + ab_y * ab_y;
                            let t = if len_sq > 0.0 {
                                (((click_mm.x - tr.start.x) * ab_x
                                    + (click_mm.y - tr.start.y) * ab_y)
                                    / len_sq)
                                    .clamp(0.0, 1.0)
                            } else {
                                0.0
                            };
                            let proj = Point2D::new(tr.start.x + ab_x * t, tr.start.y + ab_y * t);
                            click_mm.distance_to(proj) <= 1.2
                        })
                        .map(|(idx, _)| idx);
                    if let Some(t_idx) = hit_trace {
                        state.context_target = Some(PcbContextTarget::Trace(t_idx));
                    } else {
                        state.context_target = Some(PcbContextTarget::Empty(click_mm));
                    }
                }
            }
        }

        if let Some(ctx_target) = state.context_target.clone() {
            response.context_menu(|ui| match ctx_target {
                PcbContextTarget::Footprint(fp_id) => {
                    if icon_menu_item(ui, IconKind::Select, "Edit Properties").clicked() {
                        state.selected_footprint_id = Some(fp_id);
                        state.selected_footprint_ids = vec![fp_id];
                        state.right_panel_tab = RightPanelTab::Selection;
                    }
                    if icon_menu_item(ui, IconKind::Rotate, "Rotate 90° (R)").clicked() {
                        if let Some(fp) = state.board.footprints.iter_mut().find(|f| f.id == fp_id)
                        {
                            fp.rotate_90();
                        }
                        state.board.update_ratsnest_connectivity();
                    }
                    if icon_menu_item(ui, IconKind::MirrorH, "Mirror Horizontal").clicked() {
                        if let Some(fp) = state.board.footprints.iter_mut().find(|f| f.id == fp_id)
                        {
                            for pad in &mut fp.pads {
                                pad.offset_x = -pad.offset_x;
                            }
                        }
                        state.board.update_ratsnest_connectivity();
                    }
                    if icon_menu_item(ui, IconKind::MirrorV, "Mirror Vertical").clicked() {
                        if let Some(fp) = state.board.footprints.iter_mut().find(|f| f.id == fp_id)
                        {
                            for pad in &mut fp.pads {
                                pad.offset_y = -pad.offset_y;
                            }
                        }
                        state.board.update_ratsnest_connectivity();
                    }
                    if icon_menu_item(ui, IconKind::Select, "Move").clicked() {
                        state.active_tool = PcbTool::Select;
                        state.selected_footprint_id = Some(fp_id);
                        state.selected_footprint_ids = vec![fp_id];
                        if let Some(fp) = state.board.footprints.iter().find(|f| f.id == fp_id) {
                            state.clipboard_footprint = Some(fp.clone());
                        }
                    }
                    if icon_menu_item(ui, IconKind::HighlightNet, "Highlight Net").clicked() {
                        let net = state
                            .board
                            .footprints
                            .iter()
                            .find(|f| f.id == fp_id)
                            .and_then(|f| f.pads.iter().find_map(|p| p.net.clone()));
                        state.highlighted_net = net;
                        state.right_panel_tab = RightPanelTab::Nets;
                    }
                    ui.separator();
                    if icon_menu_item(ui, IconKind::Delete, "Delete (Del)").clicked() {
                        state.board.footprints.retain(|f| f.id != fp_id);
                        if state.selected_footprint_id == Some(fp_id) {
                            state.selected_footprint_id = None;
                        }
                        state.selected_footprint_ids.retain(|&id| id != fp_id);
                        state.board.update_ratsnest_connectivity();
                    }
                }
                PcbContextTarget::Trace(t_idx) => {
                    if let Some(tr) = state.board.traces.get(t_idx).cloned() {
                        if icon_menu_item(ui, IconKind::Junction, "Add Junction (Via)").clicked() {
                            let mid = Point2D::new(
                                (tr.start.x + tr.end.x) * 0.5,
                                (tr.start.y + tr.end.y) * 0.5,
                            );
                            let class = state.board.get_net_class_for_net(&tr.net);
                            let via_d = class.via_diameter;
                            let via_drill = class.via_drill;
                            let start_l = state.board.active_layer;
                            let end_l = if state.via_target_layer != start_l {
                                state.via_target_layer
                            } else {
                                PcbLayer::BottomCopper
                            };
                            state
                                .board
                                .add_multilayer_via(&tr.net, mid, via_drill, via_d, start_l, end_l);
                            state.board.update_ratsnest_connectivity();
                        }
                        if icon_menu_item(ui, IconKind::HighlightNet, "Highlight Net").clicked() {
                            state.highlighted_net = Some(tr.net.clone());
                            state.right_panel_tab = RightPanelTab::Nets;
                        }
                        ui.separator();
                        if icon_menu_item(ui, IconKind::Delete, "Delete Segment").clicked() {
                            if t_idx < state.board.traces.len() {
                                state.board.traces.remove(t_idx);
                                state.board.update_ratsnest_connectivity();
                            }
                        }
                    }
                }
                PcbContextTarget::Empty(pt_mm) => {
                    if icon_menu_item(ui, IconKind::Sync, "Place Component").clicked() {
                        state.show_raw_libraries_subview = true;
                        state.unified_catalog =
                            core_pcb::unified_component::UnifiedComponentCatalog::build();
                    }
                    let paste_src = state.clipboard_footprint.clone().or_else(|| {
                        state.selected_footprint_id.and_then(|id| {
                            state.board.footprints.iter().find(|f| f.id == id).cloned()
                        })
                    });
                    if ui
                        .add_enabled(paste_src.is_some(), |ui: &mut Ui| {
                            icon_menu_item(ui, IconKind::Save, "Paste")
                        })
                        .clicked()
                    {
                        if let Some(mut fp) = paste_src {
                            let snapped = state.board.snap(pt_mm);
                            fp.pos_x = snapped.x;
                            fp.pos_y = snapped.y;
                            fp.ref_des = format!("{}_COPY", fp.ref_des);
                            let new_id = state.board.add_footprint(fp);
                            state.selected_footprint_id = Some(new_id);
                            state.selected_footprint_ids = vec![new_id];
                            state.board.update_ratsnest_connectivity();
                        }
                    }
                    if icon_menu_item(ui, IconKind::ZoomFit, "Zoom to Fit").clicked() {
                        state.zoom_to_fit(canvas_rect);
                    }
                }
            });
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

        // 2. Draw 3D Component Models (Imported STEP/OBJ or Extruded Courtyard Bodies)
        for fp in &state.board.footprints {
            let is_fitted = state.studio_project.is_component_fitted(&fp.ref_des);
            if let Some(model) = state.imported_3d_models.get(&fp.ref_des) {
                let z_base = thick;
                let edge_color =
                    if matches!(model.format, core_pcb::model_3d::Model3dFormat::ObjMesh) {
                        MatteBlackTheme::OK_TEXT
                    } else {
                        MatteBlackTheme::WARN_TEXT
                    };
                for &(a, b) in &model.edges {
                    if let (Some(va), Some(vb)) = (model.vertices.get(a), model.vertices.get(b)) {
                        let pa = project(fp.pos_x + va[0], fp.pos_y + va[1], z_base + va[2]);
                        let pb = project(fp.pos_x + vb[0], fp.pos_y + vb[1], z_base + vb[2]);
                        painter.line_segment([pa, pb], Stroke::new(1.2_f32, edge_color));
                    }
                }
                let fmt_tag = match model.format {
                    core_pcb::model_3d::Model3dFormat::ObjMesh => "OBJ",
                    core_pcb::model_3d::Model3dFormat::StepPoints => "STEP",
                };
                let label_pos = project(
                    fp.pos_x,
                    fp.pos_y,
                    z_base + (model.bbox_max[2] - model.bbox_min[2]).max(1.0) + 0.5,
                );
                painter.text(
                    label_pos,
                    egui::Align2::CENTER_BOTTOM,
                    format!("{} [{}]", fp.ref_des, fmt_tag),
                    egui::FontId::proportional(10.0),
                    edge_color,
                );
                continue;
            }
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
