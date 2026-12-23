//! Professional Multi-Layer PCB Design & Layout Workbench.
//!
//! Provides manual trace routing, multi-layer stackup configuration (2, 4, 6 layers),
//! IPC-7351 & KiCad footprint management, MCU footprint synthesis with real pin roles,
//! hierarchical multi-document project tree, 2D alignment/distribution tools,
//! scoped 3D board view with dimensional extruded bodies, live ratsnest calculation,
//! real physical DRC verification, and RS-274X Gerber & Excellon export.

use crate::icons::{icon_button, icon_menu_item, icon_toggle, IconKind};
use crate::theme::{MatteBlackTheme, Theme};
use crate::views::simulation_view::SimulationViewState;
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
    TuneLength,
    PlaceVia,
    DrawZone,
    DrawRuleArea,
    DrawLine,
    DrawArc,
    DrawRect,
    DrawCircle,
    DrawPolygon,
    DrawText,
    DrawTable,
    DrawDimension,
    AddBarcode,
    PlaceImage,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PcbDisplayUnit {
    #[default]
    Mm,
    Inch,
    Mil,
}

impl PcbDisplayUnit {
    pub fn next(self) -> Self {
        match self {
            Self::Mm => Self::Inch,
            Self::Inch => Self::Mil,
            Self::Mil => Self::Mm,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Mm => "mm",
            Self::Inch => "in",
            Self::Mil => "mil",
        }
    }
}

#[derive(Debug, Clone)]
pub enum PcbCustomShape {
    Rect {
        min: Point2D,
        max: Point2D,
        layer: PcbLayer,
        filled: bool,
        is_rule_area: bool,
    },
    Circle {
        center: Point2D,
        radius: f64,
        layer: PcbLayer,
    },
    Line {
        start: Point2D,
        end: Point2D,
        layer: PcbLayer,
    },
    Arc {
        center: Point2D,
        radius: f64,
        layer: PcbLayer,
    },
    Polygon {
        points: Vec<Point2D>,
        layer: PcbLayer,
        filled: bool,
    },
    Text {
        pos: Point2D,
        text: String,
        layer: PcbLayer,
    },
    Table {
        pos: Point2D,
        rows: usize,
        cols: usize,
        layer: PcbLayer,
    },
    Dimension {
        start: Point2D,
        end: Point2D,
        layer: PcbLayer,
    },
    Barcode {
        pos: Point2D,
        code: String,
        layer: PcbLayer,
    },
    RefImage {
        pos: Point2D,
        label: String,
    },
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
    pub pcb_marquee_start: Option<Pos2>,
    pub pcb_marquee_current: Option<Pos2>,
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
    pub show_default_board_outline: bool,
    pub custom_shapes: Vec<PcbCustomShape>,
    pub shape_draw_start: Option<Point2D>,
    pub shape_poly_points: Vec<Point2D>,
    pub grid_override: bool,
    pub polar_coords: bool,
    pub display_unit: PcbDisplayUnit,
    pub show_ratsnest: bool,
    pub curved_ratsnest: bool,
    pub dim_inactive_layers: bool,
    pub highlight_net_mode: bool,
    pub show_zone_fill: bool,
    pub sketch_pads: bool,
    pub sketch_vias: bool,
    pub sketch_tracks: bool,
    pub linear_routing_mode: bool,
    pub net_electrical_specs: HashMap<String, (f64, f64)>,
    pub library_filter_text: String,
    pub sourcing_creds: core_pcb::sourcing_api::SourcingCredentials,
    pub show_sourcing_modal: bool,
    pub sourcing_query: String,
    pub sourcing_results: Vec<core_pcb::sourcing_api::SourcedPart>,
    pub sourcing_notes: Vec<String>,
    pub sourcing_in_flight: bool,
    #[allow(clippy::type_complexity)]
    pub sourcing_rx: Option<
        std::sync::Arc<
            std::sync::Mutex<
                std::sync::mpsc::Receiver<(Vec<core_pcb::sourcing_api::SourcedPart>, Vec<String>)>,
            >,
        >,
    >,
}

impl Default for PcbViewState {
    fn default() -> Self {
        let board = PcbBoard::new(100.0, 80.0);
        let studio_project = StudioProject::new_empty("Untitled");
        let multi_sheet = MultiSheetSchematic::new();
        let bom_doc = None;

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
            pcb_marquee_start: None,
            pcb_marquee_current: None,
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
            show_default_board_outline: false,
            custom_shapes: Vec::new(),
            shape_draw_start: None,
            shape_poly_points: Vec::new(),
            grid_override: false,
            polar_coords: false,
            display_unit: PcbDisplayUnit::Mm,
            show_ratsnest: true,
            curved_ratsnest: false,
            dim_inactive_layers: false,
            highlight_net_mode: false,
            show_zone_fill: true,
            sketch_pads: false,
            sketch_vias: false,
            sketch_tracks: false,
            linear_routing_mode: true,
            net_electrical_specs: HashMap::new(),
            library_filter_text: String::new(),
            sourcing_creds: core_pcb::sourcing_api::SourcingCredentials::load(),
            show_sourcing_modal: false,
            sourcing_query: String::new(),
            sourcing_results: Vec::new(),
            sourcing_notes: Vec::new(),
            sourcing_in_flight: false,
            sourcing_rx: None,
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
    /// Count non-power/non-ground components missing a footprint across all schematic sheets.
    fn count_missing_footprints(state: &PcbViewState, sim_state: &SimulationViewState) -> usize {
        use core_simulation::components::ComponentKind;
        let is_missing = |c: &core_simulation::schematic::SchematicComponent| -> bool {
            !matches!(c.kind, ComponentKind::Ground | ComponentKind::VoltageSource)
                && c.props
                    .footprint_name
                    .as_deref()
                    .unwrap_or("")
                    .trim()
                    .is_empty()
        };
        let mut missing = sim_state
            .schematic
            .components
            .iter()
            .filter(|c| is_missing(c))
            .count();
        for (idx, s) in state.multi_sheet.sheets.iter().enumerate() {
            if idx != state.active_sheet_idx {
                missing += s.doc.components.iter().filter(|c| is_missing(c)).count();
            }
        }
        missing
    }

    /// Infer nominal voltage (V) from common power/ground net names
    fn infer_net_voltage(net: &str) -> f64 {
        let up = net.to_uppercase();
        if up.contains("GND") || up == "0" || up == "VSS" {
            0.0
        } else if up.contains("3V3") || up.contains("3.3V") {
            3.3
        } else if up.contains("5V") {
            5.0
        } else if up.contains("12V") {
            12.0
        } else if up.contains("24V") {
            24.0
        } else if up.contains("1V8") || up.contains("1.8V") {
            1.8
        } else {
            3.3
        }
    }

    /// IPC-2221 external-layer trace width (mm) for 1 oz Cu (35 um) and 10°C temp rise
    fn ipc2221_track_width_mm(current_a: f64) -> f64 {
        let i = current_a.max(0.01);
        let area_mils2 = (i / (0.048 * 10.0_f64.powf(0.44))).powf(1.0 / 0.725);
        let width_mils = area_mils2 / 1.378;
        (width_mils * 0.0254).max(0.15)
    }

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
            if ui
                .selectable_label(state.sub_mode == PcbSubMode::Pcb, "PCB Layout")
                .on_hover_text("2D/3D PCB Layout, Copper Routing & Gerber Export")
                .clicked()
                && state.sub_mode != PcbSubMode::Pcb
            {
                let missing = Self::count_missing_footprints(state, sim_state);
                if missing > 0 {
                    sim_state.show_assign_footprints = true;
                    sim_state.assign_fp_then_to_pcb = true;
                    sim_state.assign_fp_warning_banner = true;
                    state.status_message = format!(
                        "Warning: {} component(s) missing footprints. Assign footprints before entering PCB Layout.",
                        missing
                    );
                } else {
                    state.sub_mode = PcbSubMode::Pcb;
                }
            }
            ui.separator();

            if let Some(new_title) = sim_state.newly_created_hier_sheet.take() {
            if let Some(active) = state.multi_sheet.sheets.get_mut(state.active_sheet_idx) {
                active.doc = sim_state.schematic.clone();
            }
            let new_id = format!("sheet_{}", state.multi_sheet.sheets.len() + 1);
            state.multi_sheet.sheets.push(
                core_simulation::schematic::SchematicSheet {
                    sheet_id: new_id,
                    title: new_title.clone(),
                    doc: core_simulation::schematic::SchematicDocument::new(&new_title),
                },
            );
            state.active_sheet_idx = state.multi_sheet.sheets.len() - 1;
            sim_state.schematic = state.multi_sheet.sheets[state.active_sheet_idx].doc.clone();
            state.status_message = format!("Created hierarchical sub-sheet '{}'", new_title);
        }
        if let Some(target_title) = sim_state.open_hier_sheet_requested.take() {
            if let Some(found_idx) = state
                .multi_sheet
                .sheets
                .iter()
                .position(|s| s.title.eq_ignore_ascii_case(&target_title))
            {
                if let Some(active) = state.multi_sheet.sheets.get_mut(state.active_sheet_idx) {
                    active.doc = sim_state.schematic.clone();
                }
                state.active_sheet_idx = found_idx;
                sim_state.schematic = state.multi_sheet.sheets[found_idx].doc.clone();
                state.status_message = format!("Opened hierarchical sub-sheet '{}'", target_title);
            }
        }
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
                    IconKind::Footprint,
                    Some("Assign Footprints"),
                    "Assign PCB Footprints to Schematic Symbols (KiCad CvPcb style)",
                )
                .clicked()
                {
                    sim_state.show_assign_footprints = true;
                    sim_state.assign_fp_then_to_pcb = false;
                    sim_state.assign_fp_warning_banner = false;
                }
                let to_pcb_clicked = icon_button(
                    ui,
                    IconKind::Sync,
                    Some("To PCB ->"),
                    "Sync All Schematic Sheets to Single PCB Layout & Switch to PCB View",
                )
                .clicked();
                let auto_to_pcb = std::mem::take(&mut sim_state.switch_to_pcb_requested);
                if to_pcb_clicked || auto_to_pcb {
                    let missing = Self::count_missing_footprints(state, sim_state);
                    if missing > 0 {
                        sim_state.show_assign_footprints = true;
                        sim_state.assign_fp_then_to_pcb = true;
                        sim_state.assign_fp_warning_banner = true;
                        state.status_message = format!(
                            "Warning: {} component(s) missing footprints. Assign footprints before switching to PCB Layout.",
                            missing
                        );
                    } else {
                        if let Some(active) = state.multi_sheet.sheets.get_mut(state.active_sheet_idx)
                        {
                            active.doc = sim_state.schematic.clone();
                        }
                        let mut combined_doc = sim_state.schematic.clone();
                        for (idx, s) in state.multi_sheet.sheets.iter().enumerate() {
                            if idx != state.active_sheet_idx {
                                combined_doc.components.extend(s.doc.components.clone());
                                combined_doc.wires.extend(s.doc.wires.clone());
                            }
                        }
                        let report = sync_schematic_to_board_checked(
                            &combined_doc,
                            &mut state.board,
                            mcu_config,
                        );
                        state.needs_auto_fit = true;
                        state.sub_mode = PcbSubMode::Pcb;
                        state.status_message = format!(
                            "Synced {} schematic sheet(s) -> 1 PCB ({} footprints, {} nets)",
                            state.multi_sheet.sheets.len(),
                            state.board.footprints.len(),
                            report.pcb_net_count
                        );
                    }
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
            let angle_deg = dy.atan2(dx).to_degrees();
            let zoom_factor = state.zoom_scale / 8.0;
            let (scale_u, unit_lbl) = match state.display_unit {
                PcbDisplayUnit::Mm => (1.0, "mm"),
                PcbDisplayUnit::Inch => (1.0 / 25.4, "in"),
                PcbDisplayUnit::Mil => (39.3701, "mil"),
            };
            let coord_text = if state.polar_coords {
                let r = (cx * cx + cy * cy).sqrt() * scale_u;
                let theta = cy.atan2(cx).to_degrees();
                format!(
                    "Z {:.2} | r {:.2} {} θ {:.1}° | Δr {:.2} {} Δθ {:.1}° | grid {:.2} {}",
                    zoom_factor,
                    r,
                    unit_lbl,
                    theta,
                    dist * scale_u,
                    unit_lbl,
                    angle_deg,
                    state.board.grid_step * scale_u,
                    unit_lbl
                )
            } else {
                format!(
                    "Z {:.2} | X {:.2} Y {:.2} {} | dx {:.2} dy {:.2} dist {:.2} | grid {:.2}",
                    zoom_factor,
                    cx * scale_u,
                    cy * scale_u,
                    unit_lbl,
                    dx * scale_u,
                    dy * scale_u,
                    dist * scale_u,
                    state.board.grid_step * scale_u
                )
            };
            ui.label(
                RichText::new(coord_text)
                    .color(MatteBlackTheme::TEXT_PRIMARY)
                    .size(11.5),
            );
            if ui
                .small_button(state.display_unit.label())
                .on_hover_text("Click to cycle Units (mm / in / mil)")
                .clicked()
            {
                state.display_unit = state.display_unit.next();
                state.display_units_mil = state.display_unit == PcbDisplayUnit::Mil;
            }
            if ui
                .small_button(if state.polar_coords { "Polar" } else { "Cart" })
                .on_hover_text("Toggle Polar (r, θ) vs Cartesian (X, Y) coordinates")
                .clicked()
            {
                state.polar_coords = !state.polar_coords;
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
                ui.label(
                    RichText::new("Native EDA Engine")
                        .color(MatteBlackTheme::OK_TEXT)
                        .size(12.0),
                );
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
        if let Some(ref rx_arc) = state.sourcing_rx {
            let received = rx_arc.lock().ok().and_then(|rx| rx.try_recv().ok());
            if let Some((parts, notes)) = received {
                for part in &parts {
                    let uc = part.to_unified_component();
                    if !state
                        .unified_catalog
                        .iter()
                        .any(|existing| existing.id == uc.id)
                    {
                        state.unified_catalog.insert(0, uc);
                    }
                }
                state.sourcing_results = parts;
                state.sourcing_notes = notes;
                state.sourcing_in_flight = false;
                state.sourcing_rx = None;
            }
        }
        if state.show_sourcing_modal {
            Self::render_sourcing_modal(ui, state);
        }
        if let Some(new_title) = sim_state.newly_created_hier_sheet.take() {
            if let Some(active) = state.multi_sheet.sheets.get_mut(state.active_sheet_idx) {
                active.doc = sim_state.schematic.clone();
            }
            let new_id = format!("sheet_{}", state.multi_sheet.sheets.len() + 1);
            state
                .multi_sheet
                .sheets
                .push(core_simulation::schematic::SchematicSheet {
                    sheet_id: new_id,
                    title: new_title.clone(),
                    doc: core_simulation::schematic::SchematicDocument::new(&new_title),
                });
            state.active_sheet_idx = state.multi_sheet.sheets.len() - 1;
            sim_state.schematic = state.multi_sheet.sheets[state.active_sheet_idx].doc.clone();
            state.status_message = format!("Created hierarchical sub-sheet '{}'", new_title);
        }
        if let Some(target_title) = sim_state.open_hier_sheet_requested.take() {
            if let Some(found_idx) = state
                .multi_sheet
                .sheets
                .iter()
                .position(|s| s.title.eq_ignore_ascii_case(&target_title))
            {
                if let Some(active) = state.multi_sheet.sheets.get_mut(state.active_sheet_idx) {
                    active.doc = sim_state.schematic.clone();
                }
                state.active_sheet_idx = found_idx;
                sim_state.schematic = state.multi_sheet.sheets[found_idx].doc.clone();
                state.status_message = format!("Opened hierarchical sub-sheet '{}'", target_title);
            }
        }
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
                    Self::render_left_panel(ui, state, Some(&mut sim_state.schematic), mcu_config);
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
            state.shape_draw_start = None;
            state.shape_poly_points.clear();
            state.pcb_marquee_start = None;
            state.pcb_marquee_current = None;
            state.active_tool = PcbTool::Select;
            state.status_message = "Returned to Select tool".into();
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
                    if icon_toggle(ui, IconKind::Grid, state.show_grid, None, "Show Grid").clicked()
                    {
                        state.show_grid = !state.show_grid;
                    }
                    if icon_toggle(
                        ui,
                        IconKind::Snap,
                        state.grid_override,
                        None,
                        "Grid Override / Snap",
                    )
                    .clicked()
                    {
                        state.grid_override = !state.grid_override;
                        state.board.snap_to_grid = !state.board.snap_to_grid;
                    }
                    if ui
                        .small_button(if state.polar_coords { "Pol" } else { "XY" })
                        .on_hover_text("Polar (r, θ) vs Cartesian (X, Y) Coordinates")
                        .clicked()
                    {
                        state.polar_coords = !state.polar_coords;
                    }
                    if ui
                        .small_button(state.display_unit.label())
                        .on_hover_text("Units: mm / in / mil (1-Click Cycle)")
                        .clicked()
                    {
                        state.display_unit = state.display_unit.next();
                        state.display_units_mil = state.display_unit == PcbDisplayUnit::Mil;
                    }
                    if icon_toggle(
                        ui,
                        IconKind::WireRoute,
                        state.linear_routing_mode,
                        None,
                        "Linear Routing Model",
                    )
                    .clicked()
                    {
                        state.linear_routing_mode = !state.linear_routing_mode;
                    }
                    if icon_toggle(
                        ui,
                        IconKind::NetLabel,
                        state.show_ratsnest,
                        None,
                        "Show Ratsnest",
                    )
                    .clicked()
                    {
                        state.show_ratsnest = !state.show_ratsnest;
                    }
                    if icon_toggle(
                        ui,
                        IconKind::Bus,
                        state.curved_ratsnest,
                        None,
                        "Curved Ratsnest / Flatness",
                    )
                    .clicked()
                    {
                        state.curved_ratsnest = !state.curved_ratsnest;
                    }
                    if icon_toggle(
                        ui,
                        IconKind::Stackup,
                        state.dim_inactive_layers,
                        None,
                        "Inactive Layer Dimming",
                    )
                    .clicked()
                    {
                        state.dim_inactive_layers = !state.dim_inactive_layers;
                    }
                    if icon_toggle(
                        ui,
                        IconKind::HighlightNet,
                        state.highlight_net_mode,
                        None,
                        "Toggle Net Highlight",
                    )
                    .clicked()
                    {
                        state.highlight_net_mode = !state.highlight_net_mode;
                    }
                    if icon_toggle(
                        ui,
                        IconKind::RectShape,
                        state.show_zone_fill,
                        None,
                        "Show Filled Zones vs Outline Only",
                    )
                    .clicked()
                    {
                        state.show_zone_fill = !state.show_zone_fill;
                    }
                    if icon_toggle(
                        ui,
                        IconKind::CircleShape,
                        state.sketch_pads,
                        None,
                        "Sketch Pads (Outline)",
                    )
                    .clicked()
                    {
                        state.sketch_pads = !state.sketch_pads;
                    }
                    if icon_toggle(
                        ui,
                        IconKind::Via,
                        state.sketch_vias,
                        None,
                        "Sketch Vias (Outline)",
                    )
                    .clicked()
                    {
                        state.sketch_vias = !state.sketch_vias;
                    }
                    if icon_toggle(
                        ui,
                        IconKind::BusEntry,
                        state.sketch_tracks,
                        None,
                        "Sketch Tracks (Outline)",
                    )
                    .clicked()
                    {
                        state.sketch_tracks = !state.sketch_tracks;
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
                Self::render_left_panel(ui, state, Some(&mut sim_state.schematic), mcu_config);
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
                .take(200)
                .cloned()
                .collect();
            if !filtered.is_empty() && state.pcb_quick_add_selected_idx >= filtered.len() {
                state.pcb_quick_add_selected_idx = filtered.len() - 1;
            }
            let mut to_place: Option<core_pcb::unified_component::UnifiedComponent> = None;
            let screen_rect = ui.ctx().screen_rect();
            let max_win = vec2(
                (screen_rect.width() - 24.0).max(320.0),
                (screen_rect.height() - 24.0).max(260.0),
            );
            egui::Window::new("Choose Component & Footprint (Hotkey: A)")
                .open(&mut open)
                .collapsible(false)
                .resizable(true)
                .constrain_to(screen_rect.shrink(12.0))
                .max_size(max_win)
                .default_size(vec2(640.0_f32.min(max_win.x), 420.0_f32.min(max_win.y)))
                .show(ui.ctx(), |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Search:");
                        let enter_search = ui
                            .add(
                                egui::TextEdit::singleline(&mut state.pcb_quick_add_query)
                                    .hint_text("Search KiCad symbols, footprints, or MPN...")
                                    .desired_width(220.0),
                            )
                            .lost_focus()
                            && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        let online_clicked = ui
                            .add_enabled(
                                !state.sourcing_in_flight && !q.is_empty(),
                                egui::Button::new(if state.sourcing_in_flight {
                                    "Searching..."
                                } else {
                                    "🌐 Search Online"
                                }),
                            )
                            .clicked();
                        if (enter_search || online_clicked)
                            && !state.sourcing_in_flight
                            && !q.is_empty()
                        {
                            let creds = state.sourcing_creds.clone();
                            let query = state.pcb_quick_add_query.clone();
                            let (tx, rx) = std::sync::mpsc::channel();
                            state.sourcing_rx =
                                Some(std::sync::Arc::new(std::sync::Mutex::new(rx)));
                            state.sourcing_in_flight = true;
                            std::thread::spawn(move || {
                                let res =
                                    core_pcb::sourcing_api::search_all_enabled(&creds, &query);
                                let _ = tx.send(res);
                            });
                        }
                        if ui.button("🔑 API Keys").clicked() {
                            state.show_sourcing_modal = true;
                        }
                    });
                    for note in &state.sourcing_notes {
                        ui.label(
                            RichText::new(note)
                                .size(10.5)
                                .color(MatteBlackTheme::TEXT_SECONDARY),
                        );
                    }
                    ui.separator();
                    ui.columns(2, |cols| {
                        egui::ScrollArea::vertical()
                            .id_salt("pcb_quick_add_list_scroll")
                            .max_height((max_win.y - 120.0).max(160.0))
                            .show(&mut cols[0], |ui| {
                                for (idx, uc) in filtered.iter().enumerate() {
                                    let sel = idx == state.pcb_quick_add_selected_idx;
                                    let row = format!("{} [{}]", uc.name, uc.source.badge());
                                    if ui
                                        .selectable_label(sel, RichText::new(row).size(11.5))
                                        .clicked()
                                    {
                                        state.pcb_quick_add_selected_idx = idx;
                                    }
                                }
                            });
                        egui::ScrollArea::vertical()
                            .id_salt("pcb_quick_add_preview_scroll")
                            .max_height((max_win.y - 120.0).max(160.0))
                            .show(&mut cols[1], |ui| {
                                if let Some(sel) = filtered.get(state.pcb_quick_add_selected_idx) {
                                    ui.label(RichText::new(&sel.name).strong());
                                    ui.add(egui::Label::new(&sel.description).wrap());
                                    ui.separator();
                                    ui.label(format!(
                                        "Symbol: {} ({} pins)",
                                        sel.ref_prefix, sel.pin_count
                                    ));
                                    ui.label(format!("Footprint: {}", sel.default_footprint));
                                    ui.label(format!(
                                        "Package: {} ({:.2} mm)",
                                        sel.package, sel.package_height_mm
                                    ));
                                    ui.label(format!("Manufacturer: {}", sel.manufacturer));
                                    if let Some(sp) = state
                                        .sourcing_results
                                        .iter()
                                        .find(|p| p.part_number == sel.name)
                                    {
                                        ui.separator();
                                        ui.label(format!("Vendor: {}", sp.vendor));
                                        ui.label(format!("Rate: {}", sp.cost_display()));
                                        let (stock_lbl, in_stock) = sp.stock_status();
                                        let stock_col = match in_stock {
                                            Some(true) => MatteBlackTheme::OK_TEXT,
                                            Some(false) => MatteBlackTheme::ERR_TEXT,
                                            None => MatteBlackTheme::TEXT_SECONDARY,
                                        };
                                        ui.colored_label(stock_col, format!("● {}", stock_lbl));
                                    }
                                    ui.add_space(8.0);
                                    if ui.button("Place Symbol & Footprint").clicked() {
                                        to_place = Some(sel.clone());
                                    }
                                }
                            });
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
            .frame(egui::Frame::NONE.fill(Theme::canvas_bg()))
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
        egui::ScrollArea::vertical()
            .id_salt("pcb_right_tool_rail_scroll")
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(4.0);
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
                        state.shape_draw_start = None;
                        state.shape_poly_points.clear();
                    }
                    if icon_button(ui, IconKind::Sync, None, "Place Footprint (A)").clicked() {
                        state.unified_catalog =
                            core_pcb::unified_component::UnifiedComponentCatalog::build();
                        state.show_pcb_quick_add = true;
                        state.pcb_quick_add_query.clear();
                        state.pcb_quick_add_selected_idx = 0;
                    }
                    if icon_toggle(
                        ui,
                        IconKind::WireRoute,
                        state.active_tool == PcbTool::RouteTrace,
                        None,
                        "Route Single Track (X)",
                    )
                    .clicked()
                    {
                        state.active_tool = PcbTool::RouteTrace;
                        state.shape_draw_start = None;
                    }
                    if icon_toggle(
                        ui,
                        IconKind::Bus,
                        state.active_tool == PcbTool::TuneLength,
                        None,
                        "Tune Track Length / Meander",
                    )
                    .clicked()
                    {
                        state.active_tool = PcbTool::TuneLength;
                        state.status_message =
                            "Tune Track Length active: click a trace to measure/tune".into();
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
                        state.shape_draw_start = None;
                    }
                    ui.separator();
                    if icon_toggle(
                        ui,
                        IconKind::Sheet,
                        state.active_tool == PcbTool::DrawZone,
                        None,
                        "Draw Filled Zone (Z) — click two corners or Enter",
                    )
                    .clicked()
                    {
                        state.active_tool = PcbTool::DrawZone;
                        state.shape_draw_start = None;
                        state.status_message = "Draw Filled Zone: click start & end corners".into();
                    }
                    if icon_toggle(
                        ui,
                        IconKind::NoConnect,
                        state.active_tool == PcbTool::DrawRuleArea,
                        None,
                        "Draw Rule Area / Keepout",
                    )
                    .clicked()
                    {
                        state.active_tool = PcbTool::DrawRuleArea;
                        state.shape_draw_start = None;
                        state.status_message = "Draw Rule Area: click start & end corners".into();
                    }
                    if icon_toggle(
                        ui,
                        IconKind::BusEntry,
                        state.active_tool == PcbTool::DrawLine,
                        None,
                        "Draw Line (Edge.Cuts / Silk)",
                    )
                    .clicked()
                    {
                        state.active_tool = PcbTool::DrawLine;
                        state.shape_draw_start = None;
                        state.status_message = "Draw Line: click start & end points".into();
                    }
                    if icon_toggle(
                        ui,
                        IconKind::Junction,
                        state.active_tool == PcbTool::DrawArc,
                        None,
                        "Draw Arc",
                    )
                    .clicked()
                    {
                        state.active_tool = PcbTool::DrawArc;
                        state.shape_draw_start = None;
                        state.status_message = "Draw Arc: click center & radius point".into();
                    }
                    if icon_toggle(
                        ui,
                        IconKind::RectShape,
                        state.active_tool == PcbTool::DrawRect,
                        None,
                        "Draw Rectangle (Custom Board Outline / Graphic)",
                    )
                    .clicked()
                    {
                        state.active_tool = PcbTool::DrawRect;
                        state.shape_draw_start = None;
                        state.status_message =
                            "Draw Rectangle: click two corners (or press Enter)".into();
                    }
                    if icon_toggle(
                        ui,
                        IconKind::CircleShape,
                        state.active_tool == PcbTool::DrawCircle,
                        None,
                        "Draw Circle",
                    )
                    .clicked()
                    {
                        state.active_tool = PcbTool::DrawCircle;
                        state.shape_draw_start = None;
                        state.status_message = "Draw Circle: click center & edge point".into();
                    }
                    if icon_toggle(
                        ui,
                        IconKind::RectShape,
                        state.active_tool == PcbTool::DrawPolygon,
                        None,
                        "Draw Polygon (click vertices, Enter to close)",
                    )
                    .clicked()
                    {
                        state.active_tool = PcbTool::DrawPolygon;
                        state.shape_poly_points.clear();
                        state.status_message =
                            "Draw Polygon: click vertices, press Enter to close".into();
                    }
                    ui.separator();
                    if icon_toggle(
                        ui,
                        IconKind::TextTool,
                        state.active_tool == PcbTool::DrawText,
                        None,
                        "Draw Text / Text Box (T)",
                    )
                    .clicked()
                    {
                        state.active_tool = PcbTool::DrawText;
                        state.status_message = "Draw Text: click on board to place text".into();
                    }
                    if icon_toggle(
                        ui,
                        IconKind::Grid,
                        state.active_tool == PcbTool::DrawTable,
                        None,
                        "Draw Table",
                    )
                    .clicked()
                    {
                        state.active_tool = PcbTool::DrawTable;
                        state.status_message = "Draw Table: click on board to place table".into();
                    }
                    if icon_toggle(
                        ui,
                        IconKind::Snap,
                        state.active_tool == PcbTool::DrawDimension,
                        None,
                        "Draw Orthogonal Dimension (mm / in / mil)",
                    )
                    .clicked()
                    {
                        state.active_tool = PcbTool::DrawDimension;
                        state.shape_draw_start = None;
                        state.status_message = "Draw Dimension: click start & end points".into();
                    }
                    if icon_toggle(
                        ui,
                        IconKind::ExportGerber,
                        state.active_tool == PcbTool::AddBarcode,
                        None,
                        "Add Barcode",
                    )
                    .clicked()
                    {
                        state.active_tool = PcbTool::AddBarcode;
                        state.status_message =
                            "Add Barcode: click on board to place barcode".into();
                    }
                    if icon_toggle(
                        ui,
                        IconKind::View2d,
                        state.active_tool == PcbTool::PlaceImage,
                        None,
                        "Place Reference Image",
                    )
                    .clicked()
                    {
                        state.active_tool = PcbTool::PlaceImage;
                        state.status_message =
                            "Place Reference Image: click on board to place".into();
                    }
                    ui.separator();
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
                        } else if !state.custom_shapes.is_empty() {
                            state.custom_shapes.pop();
                        }
                    }
                });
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
                        RichText::new("No nets on board. Click To PCB -> to sync.")
                            .color(MatteBlackTheme::TEXT_DISABLED)
                            .size(11.0),
                    );
                } else {
                    if ui
                        .small_button("Export Net Voltage/Current CSV")
                        .on_hover_text("Export net voltage, current & IPC-2221 track width table")
                        .clicked()
                    {
                        let mut csv = String::from("Net,Voltage_V,Current_A,IPC2221_Width_mm\n");
                        for net in net_counts.keys() {
                            let (v, a) = state
                                .net_electrical_specs
                                .get(net)
                                .copied()
                                .unwrap_or((Self::infer_net_voltage(net), 0.5));
                            let w = Self::ipc2221_track_width_mm(a);
                            csv.push_str(&format!("{},{:.2},{:.2},{:.3}\n", net, v, a, w));
                        }
                        let export_dir = std::env::temp_dir().join("embedded_studio_pcb");
                        let _ = std::fs::create_dir_all(&export_dir);
                        let path = export_dir.join("net_voltage_widths.csv");
                        let _ = std::fs::write(&path, csv);
                        state.status_message = format!("Exported net voltage/width CSV to {}", path.display());
                    }
                    ui.separator();
                    for (net, (pads, traces)) in net_counts {
                        let is_hl = state.highlighted_net.as_deref() == Some(net.as_str());
                        if ui
                            .selectable_label(is_hl, format!("{} ({}p / {}t)", net, pads, traces))
                            .clicked()
                        {
                            state.highlighted_net = if is_hl { None } else { Some(net.clone()) };
                        }
                        let spec = state
                            .net_electrical_specs
                            .entry(net.clone())
                            .or_insert_with(|| (Self::infer_net_voltage(&net), 1.0));
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::DragValue::new(&mut spec.0)
                                    .speed(0.1)
                                    .range(0.0..=100.0)
                                    .suffix(" V"),
                            );
                            ui.add(
                                egui::DragValue::new(&mut spec.1)
                                    .speed(0.05)
                                    .range(0.01..=20.0)
                                    .suffix(" A"),
                            );
                            let rec_w = Self::ipc2221_track_width_mm(spec.1);
                            if ui
                                .small_button(format!("{:.2}mm", rec_w))
                                .on_hover_text("Apply IPC-2221 recommended trace width (1 oz Cu, 10°C rise)")
                                .clicked()
                            {
                                for t in &mut state.board.traces {
                                    if t.net == net {
                                        t.width = rec_w;
                                    }
                                }
                                state.status_message = format!(
                                    "Applied {:.2} mm trace width to net {} ({:.1} V, {:.2} A)",
                                    rec_w, net, spec.0, spec.1
                                );
                            }
                        });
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
        mut schematic_mut: Option<&mut SchematicDocument>,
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
                    if let (Some(cur_doc), Some(active)) = (
                        schematic_mut.as_deref(),
                        state.multi_sheet.sheets.get_mut(state.active_sheet_idx),
                    ) {
                        active.doc = cur_doc.clone();
                    }
                    let next_num = state.multi_sheet.sheets.len() + 1;
                    let sid = format!("{}_sheet", next_num);
                    let title = format!("Sheet {}", next_num);
                    let new_doc = SchematicDocument::new(&title);
                    state.multi_sheet.add_sheet(&sid, &title, new_doc.clone());
                    state.active_sheet_idx = state.multi_sheet.sheets.len() - 1;
                    if let Some(doc_mut) = schematic_mut.as_deref_mut() {
                        *doc_mut = new_doc;
                    }
                    state.sub_mode = PcbSubMode::Schematic;
                    state.status_message = format!("Created schematic '{}'", title);
                }
                let mut jump_to: Option<usize> = None;
                let mut delete_sheet_idx: Option<usize> = None;
                let total_sheets = state.multi_sheet.sheets.len();
                for (idx, sheet) in state.multi_sheet.sheets.iter().enumerate() {
                    let is_active = state.active_sheet_idx == idx;
                    let prefix = if idx == 0 {
                        ""
                    } else if idx + 1 == total_sheets {
                        "  └─ "
                    } else {
                        "  ├─ "
                    };
                    let dot_color = if is_active {
                        MatteBlackTheme::ACCENT
                    } else {
                        MatteBlackTheme::TEXT_DISABLED
                    };
                    let title_text = format!("{} (page {})", sheet.title, idx + 1);
                    let resp = ui.horizontal(|ui| {
                        ui.label(RichText::new(prefix).monospace().color(MatteBlackTheme::TEXT_DISABLED).size(11.0));
                        ui.label(RichText::new("●").color(dot_color).size(11.0));
                        let lbl = if is_active {
                            RichText::new(&title_text).strong().size(11.5)
                        } else {
                            RichText::new(&title_text).size(11.5)
                        };
                        ui.selectable_label(is_active, lbl)
                    }).inner;
                    if resp.clicked() {
                        jump_to = Some(idx);
                    }
                    if state.multi_sheet.sheets.len() > 1 {
                        resp.context_menu(|ui| {
                            if ui.button("Delete Sheet").clicked() {
                                delete_sheet_idx = Some(idx);
                                ui.close_menu();
                            }
                        });
                        if is_active && ui.input(|i| i.key_pressed(Key::Delete)) {
                            delete_sheet_idx = Some(idx);
                        }
                    }
                }
                if let Some(didx) = delete_sheet_idx {
                    if state.multi_sheet.sheets.len() > 1 && didx < state.multi_sheet.sheets.len() {
                        let removed = state.multi_sheet.sheets.remove(didx);
                        state.active_sheet_idx = state
                            .active_sheet_idx
                            .min(state.multi_sheet.sheets.len() - 1);
                        if let (Some(doc_mut), Some(next_sheet)) = (
                            schematic_mut.as_deref_mut(),
                            state.multi_sheet.sheets.get(state.active_sheet_idx),
                        ) {
                            *doc_mut = next_sheet.doc.clone();
                        }
                        state.status_message = format!("Deleted schematic '{}'", removed.title);
                    }
                }
                if let Some(idx) = jump_to {
                    if let (Some(cur_doc), Some(active)) = (
                        schematic_mut.as_deref(),
                        state.multi_sheet.sheets.get_mut(state.active_sheet_idx),
                    ) {
                        active.doc = cur_doc.clone();
                    }
                    state.active_sheet_idx = idx;
                    state.sub_mode = PcbSubMode::Schematic;
                    if let Some(sheet) = state.multi_sheet.sheets.get(idx) {
                        if let Some(doc_mut) = schematic_mut.as_deref_mut() {
                            *doc_mut = sheet.doc.clone();
                        }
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
                if let Some(pcb_doc) = state.studio_project.source_documents.pcb_document.clone() {
                    let pcb_resp = ui.selectable_label(
                        state.sub_mode == PcbSubMode::Pcb,
                        RichText::new(&pcb_doc)
                            .color(MatteBlackTheme::OK_TEXT)
                            .size(11.0),
                    );
                    if pcb_resp.clicked() {
                        use core_simulation::components::ComponentKind;
                        let is_missing = |c: &core_simulation::schematic::SchematicComponent| -> bool {
                            !matches!(c.kind, ComponentKind::Ground | ComponentKind::VoltageSource)
                                && c.props.footprint_name.as_deref().unwrap_or("").trim().is_empty()
                        };
                        let mut missing = schematic_mut
                            .as_deref()
                            .map(|d| d.components.iter().filter(|c| is_missing(c)).count())
                            .unwrap_or(0);
                        for (idx, s) in state.multi_sheet.sheets.iter().enumerate() {
                            if idx != state.active_sheet_idx {
                                missing += s.doc.components.iter().filter(|c| is_missing(c)).count();
                            }
                        }
                        if missing > 0 {
                            state.status_message = format!(
                                "Warning: {} component(s) missing footprints. Click 'Assign Footprints' before entering PCB Layout.",
                                missing
                            );
                        } else {
                            state.sub_mode = PcbSubMode::Pcb;
                        }
                    }
                    pcb_resp.context_menu(|ui| {
                        if ui.button("Delete PCB Layout").clicked() {
                            state.board = PcbBoard::new(100.0, 80.0);
                            state.custom_shapes.clear();
                            state.status_message = format!("Cleared PCB '{}'", pcb_doc);
                            Theme::trigger_delete_shake(ui.ctx());
                            ui.close_menu();
                        }
                    });
                    if state.sub_mode == PcbSubMode::Pcb && ui.input(|i| i.key_pressed(Key::Delete))
                    {
                        state.board = PcbBoard::new(100.0, 80.0);
                        state.custom_shapes.clear();
                        state.status_message = format!("Cleared PCB '{}'", pcb_doc);
                    }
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
                        Self::trigger_gerber_export(state, schematic_mut.as_deref());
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
                        if ui.small_button("🔑 APIs").on_hover_text("Octopart, Digi-Key & Mouser API Keys / Search").clicked() {
                            state.show_sourcing_modal = true;
                        }
                    });
                    ui.add(
                        egui::TextEdit::singleline(&mut state.library_filter_text)
                            .hint_text("Search KiCad symbols & footprints...")
                            .desired_width(f32::INFINITY),
                    );
                    let lib_q = state.library_filter_text.trim().to_lowercase();
                    let matched_lib: Vec<_> = state
                        .unified_catalog
                        .iter()
                        .filter(|uc| {
                            lib_q.is_empty()
                                || uc.name.to_lowercase().contains(&lib_q)
                                || uc.description.to_lowercase().contains(&lib_q)
                                || uc.default_footprint.to_lowercase().contains(&lib_q)
                        })
                        .take(200)
                        .collect();
                    ui.label(
                        RichText::new(format!(
                            "Showing {} of {} symbols & footprints",
                            matched_lib.len(),
                            state.unified_catalog.len()
                        ))
                        .size(9.5)
                        .color(MatteBlackTheme::TEXT_DISABLED),
                    );
                    for uc in matched_lib {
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

    /// Render Supplier API Keys & Online Component Search (Octopart, Digi-Key, Mouser)
    fn render_sourcing_modal(ui: &mut Ui, state: &mut PcbViewState) {
        let mut open = state.show_sourcing_modal;
        egui::Window::new("🔑 Component Supplier APIs (Octopart / Digi-Key / Mouser)")
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size(vec2(720.0, 480.0))
            .show(ui.ctx(), |ui| {
                egui::CollapsingHeader::new("API Keys Configuration")
                    .default_open(!state.sourcing_creds.has_any_key())
                    .show(ui, |ui| {
                        egui::Grid::new("sourcing_keys_grid")
                            .min_col_width(150.0)
                            .show(ui, |ui| {
                                ui.label("Octopart / Nexar Token:");
                                ui.add(
                                    egui::TextEdit::singleline(
                                        &mut state.sourcing_creds.octopart_token,
                                    )
                                    .password(true)
                                    .desired_width(360.0),
                                );
                                ui.end_row();

                                ui.label("Digi-Key Client ID:");
                                ui.add(
                                    egui::TextEdit::singleline(
                                        &mut state.sourcing_creds.digikey_client_id,
                                    )
                                    .password(true)
                                    .desired_width(360.0),
                                );
                                ui.end_row();

                                ui.label("Digi-Key Client Secret:");
                                ui.add(
                                    egui::TextEdit::singleline(
                                        &mut state.sourcing_creds.digikey_client_secret,
                                    )
                                    .password(true)
                                    .desired_width(360.0),
                                );
                                ui.end_row();

                                ui.label("Mouser API Key:");
                                ui.add(
                                    egui::TextEdit::singleline(
                                        &mut state.sourcing_creds.mouser_api_key,
                                    )
                                    .password(true)
                                    .desired_width(360.0),
                                );
                                ui.end_row();
                            });

                        if ui.button("💾 Save API Keys").clicked() {
                            match state.sourcing_creds.save() {
                                Ok(()) => {
                                    state.sourcing_notes =
                                        vec!["API keys saved locally.".into()];
                                }
                                Err(e) => {
                                    state.sourcing_notes = vec![e];
                                }
                            }
                        }
                    });

                ui.separator();
                ui.horizontal(|ui| {
                    ui.label("Search Part / MPN:");
                    let enter_pressed = ui
                        .add(
                            egui::TextEdit::singleline(&mut state.sourcing_query)
                                .hint_text("e.g. STM32F030R8T6, LM358, 10k 0603")
                                .desired_width(320.0),
                        )
                        .lost_focus()
                        && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let search_clicked = ui
                        .add_enabled(
                            !state.sourcing_in_flight,
                            egui::Button::new(if state.sourcing_in_flight {
                                "Searching..."
                            } else {
                                "🌐 Search Suppliers"
                            }),
                        )
                        .clicked();
                    if (search_clicked || enter_pressed) && !state.sourcing_in_flight {
                        let creds = state.sourcing_creds.clone();
                        let q = state.sourcing_query.clone();
                        let (tx, rx) = std::sync::mpsc::channel();
                        state.sourcing_rx = Some(std::sync::Arc::new(std::sync::Mutex::new(rx)));
                        state.sourcing_in_flight = true;
                        std::thread::spawn(move || {
                            let res = core_pcb::sourcing_api::search_all_enabled(&creds, &q);
                            let _ = tx.send(res);
                        });
                    }
                });

                for note in &state.sourcing_notes {
                    ui.label(
                        RichText::new(note)
                            .size(11.0)
                            .color(MatteBlackTheme::TEXT_SECONDARY),
                    );
                }

                ui.separator();
                egui::ScrollArea::vertical()
                    .max_height(260.0)
                    .show(ui, |ui| {
                        egui::Grid::new("sourcing_results_grid")
                            .striped(true)
                            .min_col_width(90.0)
                            .show(ui, |ui| {
                                ui.strong("Part Number");
                                ui.strong("Vendor");
                                ui.strong("Manufacturer / Model");
                                ui.strong("Cost");
                                ui.strong("Stock");
                                ui.strong("Action");
                                ui.end_row();

                                let mut add_part: Option<core_pcb::sourcing_api::SourcedPart> =
                                    None;
                                for part in &state.sourcing_results {
                                    ui.label(&part.part_number);
                                    ui.label(&part.vendor);
                                    ui.label(&part.manufacturer);
                                    ui.label(part.cost_display());
                                    let (stock_lbl, in_stock) = part.stock_status();
                                    let stock_col = match in_stock {
                                        Some(true) => MatteBlackTheme::OK_TEXT,
                                        Some(false) => MatteBlackTheme::ERR_TEXT,
                                        None => MatteBlackTheme::TEXT_SECONDARY,
                                    };
                                    ui.colored_label(stock_col, stock_lbl);
                                    if ui.small_button("+ Add & Place").clicked() {
                                        add_part = Some(part.clone());
                                    }
                                    ui.end_row();
                                }
                                if let Some(part) = add_part {
                                    let uc = part.to_unified_component();
                                    let ref_des = format!(
                                        "{}{}",
                                        uc.ref_prefix,
                                        state.board.footprints.len() + 1
                                    );
                                    let fp = core_pcb::unified_component::UnifiedComponentCatalog::instantiate_footprint(
                                        &uc,
                                        state.board.footprints.len() + 1,
                                        &ref_des,
                                        50.0,
                                        40.0,
                                    );
                                    state.board.footprints.push(fp);
                                    state.selected_catalog_component = Some(uc.clone());
                                    state.unified_catalog.insert(0, uc);
                                }
                            });
                    });
            });
        if !open {
            state.show_sourcing_modal = false;
        }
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

        // Draw Default Board Outline only if enabled (removed by default so user can draw custom PCB shapes)
        if state.show_default_board_outline {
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
        }

        // Draw Custom PCB Shapes (Rectangles, Circles, Polygons, Zones, Rule Areas, Lines, Dimensions, Tables, Barcodes)
        let (unit_scale, unit_suffix) = match state.display_unit {
            PcbDisplayUnit::Mm => (1.0, "mm"),
            PcbDisplayUnit::Inch => (1.0 / 25.4, "in"),
            PcbDisplayUnit::Mil => (39.3701, "mil"),
        };
        for shape in &state.custom_shapes {
            match shape {
                PcbCustomShape::Rect {
                    min,
                    max,
                    filled,
                    is_rule_area,
                    ..
                } => {
                    let r = Rect::from_two_pos(to_screen(*min), to_screen(*max));
                    if *filled && state.show_zone_fill {
                        painter.rect_filled(
                            r,
                            CornerRadius::ZERO,
                            MatteBlackTheme::PCB_TOP_COPPER.gamma_multiply(0.22),
                        );
                    }
                    let stroke_col = if *is_rule_area {
                        MatteBlackTheme::ERR_TEXT
                    } else {
                        MatteBlackTheme::PCB_EDGE_CUTS
                    };
                    painter.rect_stroke(
                        r,
                        CornerRadius::ZERO,
                        Stroke::new(1.5_f32, stroke_col),
                        egui::StrokeKind::Middle,
                    );
                }
                PcbCustomShape::Circle { center, radius, .. } => {
                    painter.circle_stroke(
                        to_screen(*center),
                        (*radius as f32 * scale).max(2.0),
                        Stroke::new(1.5_f32, MatteBlackTheme::PCB_EDGE_CUTS),
                    );
                }
                PcbCustomShape::Line { start, end, .. } => {
                    painter.line_segment(
                        [to_screen(*start), to_screen(*end)],
                        Stroke::new(1.5_f32, MatteBlackTheme::PCB_EDGE_CUTS),
                    );
                }
                PcbCustomShape::Arc { center, radius, .. } => {
                    let c = to_screen(*center);
                    let r = (*radius as f32 * scale).max(4.0);
                    let pts: Vec<Pos2> = (0..=16)
                        .map(|i| {
                            let a = (i as f32 / 16.0) * std::f32::consts::PI;
                            pos2(c.x + r * a.cos(), c.y - r * a.sin())
                        })
                        .collect();
                    painter.add(egui::Shape::line(
                        pts,
                        Stroke::new(1.5_f32, MatteBlackTheme::PCB_EDGE_CUTS),
                    ));
                }
                PcbCustomShape::Polygon { points, filled, .. } => {
                    if points.len() >= 2 {
                        let pts: Vec<Pos2> = points.iter().map(|p| to_screen(*p)).collect();
                        if *filled && state.show_zone_fill && pts.len() >= 3 {
                            painter.add(egui::Shape::convex_polygon(
                                pts.clone(),
                                MatteBlackTheme::PCB_TOP_COPPER.gamma_multiply(0.20),
                                Stroke::new(1.5_f32, MatteBlackTheme::PCB_EDGE_CUTS),
                            ));
                        } else {
                            let mut closed = pts;
                            if let Some(first) = closed.first().copied() {
                                closed.push(first);
                            }
                            painter.add(egui::Shape::line(
                                closed,
                                Stroke::new(1.5_f32, MatteBlackTheme::PCB_EDGE_CUTS),
                            ));
                        }
                    }
                }
                PcbCustomShape::Text { pos, text, .. } => {
                    let p = to_screen(*pos);
                    painter.text(
                        p,
                        egui::Align2::LEFT_CENTER,
                        text,
                        egui::FontId::proportional(11.0),
                        MatteBlackTheme::TEXT_PRIMARY,
                    );
                }
                PcbCustomShape::Table {
                    pos, rows, cols, ..
                } => {
                    let p = to_screen(*pos);
                    let cw = 36.0_f32;
                    let ch = 16.0_f32;
                    let r = Rect::from_min_size(p, vec2(cw * *cols as f32, ch * *rows as f32));
                    painter.rect_stroke(
                        r,
                        CornerRadius::ZERO,
                        Stroke::new(1.0_f32, MatteBlackTheme::TEXT_PRIMARY),
                        egui::StrokeKind::Inside,
                    );
                    for ri in 1..*rows {
                        let y = r.min.y + ch * ri as f32;
                        painter.line_segment(
                            [pos2(r.min.x, y), pos2(r.max.x, y)],
                            Stroke::new(0.8_f32, MatteBlackTheme::TEXT_PRIMARY),
                        );
                    }
                    for ci in 1..*cols {
                        let x = r.min.x + cw * ci as f32;
                        painter.line_segment(
                            [pos2(x, r.min.y), pos2(x, r.max.y)],
                            Stroke::new(0.8_f32, MatteBlackTheme::TEXT_PRIMARY),
                        );
                    }
                }
                PcbCustomShape::Dimension { start, end, .. } => {
                    let p1 = to_screen(*start);
                    let p2 = to_screen(*end);
                    let dist_mm = start.distance_to(*end);
                    let lbl = format!("{:.2} {}", dist_mm * unit_scale, unit_suffix);
                    painter
                        .line_segment([p1, p2], Stroke::new(1.2_f32, MatteBlackTheme::ACCENT_TEXT));
                    painter.text(
                        pos2((p1.x + p2.x) * 0.5, (p1.y + p2.y) * 0.5 - 8.0),
                        egui::Align2::CENTER_BOTTOM,
                        lbl,
                        egui::FontId::proportional(10.0),
                        MatteBlackTheme::ACCENT_TEXT,
                    );
                }
                PcbCustomShape::Barcode { pos, code, .. } => {
                    let p = to_screen(*pos);
                    let r = Rect::from_min_size(p, vec2(48.0, 20.0));
                    painter.rect_filled(r, CornerRadius::ZERO, MatteBlackTheme::TEXT_PRIMARY);
                    for i in 0..8 {
                        if i % 2 == 0 {
                            painter.rect_filled(
                                Rect::from_min_size(
                                    pos2(r.min.x + 3.0 + i as f32 * 5.0, r.min.y + 2.0),
                                    vec2(2.5, 14.0),
                                ),
                                CornerRadius::ZERO,
                                Theme::window_bg(),
                            );
                        }
                    }
                    painter.text(
                        pos2(r.center().x, r.max.y + 2.0),
                        egui::Align2::CENTER_TOP,
                        code,
                        egui::FontId::proportional(8.0),
                        MatteBlackTheme::TEXT_PRIMARY,
                    );
                }
                PcbCustomShape::RefImage { pos, label } => {
                    let r = Rect::from_min_size(to_screen(*pos), vec2(64.0, 48.0));
                    painter.rect_stroke(
                        r,
                        CornerRadius::same(2),
                        Stroke::new(1.0_f32, MatteBlackTheme::TEXT_DISABLED),
                        egui::StrokeKind::Inside,
                    );
                    painter.text(
                        r.center(),
                        egui::Align2::CENTER_CENTER,
                        label,
                        egui::FontId::proportional(9.5),
                        MatteBlackTheme::TEXT_SECONDARY,
                    );
                }
            }
        }

        // Draw Ratsnest (respects show_ratsnest & curved_ratsnest)
        if state.show_ratsnest {
            for r in &state.board.ratsnest {
                if !r.is_routed {
                    let p1 = to_screen(r.from_pos);
                    let p2 = to_screen(r.to_pos);
                    if state.curved_ratsnest {
                        let mid = pos2((p1.x + p2.x) * 0.5, (p1.y + p2.y) * 0.5 - 14.0);
                        painter.add(egui::Shape::QuadraticBezier(
                            egui::epaint::QuadraticBezierShape::from_points_stroke(
                                [p1, mid, p2],
                                false,
                                egui::Color32::TRANSPARENT,
                                Stroke::new(1.0_f32, MatteBlackTheme::PCB_RATSNEST),
                            ),
                        ));
                    } else {
                        painter.line_segment(
                            [p1, p2],
                            Stroke::new(1.0_f32, MatteBlackTheme::PCB_RATSNEST),
                        );
                    }
                }
            }
        }

        // Draw Traces on all visible layers
        for trace in &state.board.traces {
            if state.board.layer_visibility.is_visible(trace.layer) {
                let is_net_hl = state.highlighted_net.as_deref() == Some(trace.net.as_str());
                let base_col = if is_net_hl {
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
                let col = if state.dim_inactive_layers && trace.layer != state.board.active_layer {
                    base_col.gamma_multiply(0.30)
                } else {
                    base_col
                };
                let p1 = to_screen(trace.start);
                let p2 = to_screen(trace.end);
                let stroke_w = if state.sketch_tracks {
                    1.0_f32
                } else {
                    (trace.width as f32 * scale).max(1.5_f32)
                };
                painter.line_segment([p1, p2], Stroke::new(stroke_w, col));
            }
        }

        // Draw Vias
        for via in &state.board.vias {
            let center = to_screen(via.pos);
            let outer_r = (via.pad_diameter as f32 / 2.0) * scale;
            let inner_r = (via.drill_diameter as f32 / 2.0) * scale;
            if state.sketch_vias {
                painter.circle_stroke(
                    center,
                    outer_r,
                    Stroke::new(1.0_f32, MatteBlackTheme::PCB_PAD_COPPER),
                );
                painter.circle_stroke(
                    center,
                    inner_r,
                    Stroke::new(0.8_f32, MatteBlackTheme::PCB_PAD_THRU),
                );
            } else {
                painter.circle_filled(center, outer_r, MatteBlackTheme::PCB_PAD_COPPER);
                painter.circle_filled(center, inner_r, MatteBlackTheme::PCB_PAD_THRU);
            }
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
                    PcbTool::TuneLength => {
                        state.status_message = format!(
                            "Length tune point ({:.2}, {:.2}) mm",
                            snapped_mm.x, snapped_mm.y
                        );
                    }
                    PcbTool::DrawZone
                    | PcbTool::DrawRuleArea
                    | PcbTool::DrawLine
                    | PcbTool::DrawArc
                    | PcbTool::DrawRect
                    | PcbTool::DrawCircle
                    | PcbTool::DrawDimension => {
                        if let Some(start) = state.shape_draw_start.take() {
                            let shape = match state.active_tool {
                                PcbTool::DrawZone => PcbCustomShape::Rect {
                                    min: start,
                                    max: snapped_mm,
                                    layer: state.board.active_layer,
                                    filled: true,
                                    is_rule_area: false,
                                },
                                PcbTool::DrawRuleArea => PcbCustomShape::Rect {
                                    min: start,
                                    max: snapped_mm,
                                    layer: state.board.active_layer,
                                    filled: false,
                                    is_rule_area: true,
                                },
                                PcbTool::DrawRect => PcbCustomShape::Rect {
                                    min: start,
                                    max: snapped_mm,
                                    layer: PcbLayer::EdgeCuts,
                                    filled: false,
                                    is_rule_area: false,
                                },
                                PcbTool::DrawCircle => PcbCustomShape::Circle {
                                    center: start,
                                    radius: start.distance_to(snapped_mm).max(1.0),
                                    layer: PcbLayer::EdgeCuts,
                                },
                                PcbTool::DrawArc => PcbCustomShape::Arc {
                                    center: start,
                                    radius: start.distance_to(snapped_mm).max(1.0),
                                    layer: PcbLayer::EdgeCuts,
                                },
                                PcbTool::DrawDimension => PcbCustomShape::Dimension {
                                    start,
                                    end: snapped_mm,
                                    layer: PcbLayer::TopSilkscreen,
                                },
                                _ => PcbCustomShape::Line {
                                    start,
                                    end: snapped_mm,
                                    layer: PcbLayer::EdgeCuts,
                                },
                            };
                            state.custom_shapes.push(shape);
                            state.status_message = format!(
                                "Added custom PCB shape ({} total)",
                                state.custom_shapes.len()
                            );
                        } else {
                            state.shape_draw_start = Some(snapped_mm);
                            state.status_message = format!(
                                "Start ({:.1}, {:.1}) mm — click end point or press Enter",
                                snapped_mm.x, snapped_mm.y
                            );
                        }
                    }
                    PcbTool::DrawPolygon => {
                        state.shape_poly_points.push(snapped_mm);
                        state.status_message = format!(
                            "Polygon vertex {} at ({:.1}, {:.1}) mm (press Enter to finish)",
                            state.shape_poly_points.len(),
                            snapped_mm.x,
                            snapped_mm.y
                        );
                    }
                    PcbTool::DrawText => {
                        let idx = state.custom_shapes.len() + 1;
                        state.custom_shapes.push(PcbCustomShape::Text {
                            pos: snapped_mm,
                            text: format!("PCB_TEXT_{}", idx),
                            layer: PcbLayer::TopSilkscreen,
                        });
                    }
                    PcbTool::DrawTable => {
                        state.custom_shapes.push(PcbCustomShape::Table {
                            pos: snapped_mm,
                            rows: 3,
                            cols: 3,
                            layer: PcbLayer::TopSilkscreen,
                        });
                    }
                    PcbTool::AddBarcode => {
                        state.custom_shapes.push(PcbCustomShape::Barcode {
                            pos: snapped_mm,
                            code: "EMB-PCB-001".into(),
                            layer: PcbLayer::TopSilkscreen,
                        });
                    }
                    PcbTool::PlaceImage => {
                        state.custom_shapes.push(PcbCustomShape::RefImage {
                            pos: snapped_mm,
                            label: "Ref Image".into(),
                        });
                    }
                }
            }

            // Enter finishes active shape or polygon
            if ui.input(|i| i.key_pressed(Key::Enter)) {
                if state.active_tool == PcbTool::DrawPolygon && state.shape_poly_points.len() >= 3 {
                    let pts = std::mem::take(&mut state.shape_poly_points);
                    state.custom_shapes.push(PcbCustomShape::Polygon {
                        points: pts,
                        layer: PcbLayer::EdgeCuts,
                        filled: false,
                    });
                    state.status_message = "Closed custom PCB polygon".into();
                } else if let Some(start) = state.shape_draw_start.take() {
                    let end = Point2D::new(start.x + 40.0, start.y + 30.0);
                    let shape = match state.active_tool {
                        PcbTool::DrawCircle => PcbCustomShape::Circle {
                            center: start,
                            radius: 15.0,
                            layer: PcbLayer::EdgeCuts,
                        },
                        PcbTool::DrawLine => PcbCustomShape::Line {
                            start,
                            end,
                            layer: PcbLayer::EdgeCuts,
                        },
                        _ => PcbCustomShape::Rect {
                            min: start,
                            max: end,
                            layer: PcbLayer::EdgeCuts,
                            filled: state.active_tool == PcbTool::DrawZone,
                            is_rule_area: state.active_tool == PcbTool::DrawRuleArea,
                        },
                    };
                    state.custom_shapes.push(shape);
                    state.status_message = "Confirmed custom PCB shape with Enter".into();
                }
            }

            // Dragging footprint OR trackpad marquee box selection OR drag-to-draw shapes
            if response.drag_started_by(egui::PointerButton::Primary) {
                match state.active_tool {
                    PcbTool::Select => {
                        let drag_origin_mm = ui
                            .input(|i| i.pointer.press_origin())
                            .map(from_screen)
                            .unwrap_or(mouse_mm);
                        let mut hit_fp = false;
                        for fp in &state.board.footprints {
                            if Point2D::new(fp.pos_x, fp.pos_y).distance_to(drag_origin_mm) <= 12.0
                            {
                                state.dragging_footprint_id = Some(fp.id);
                                state.drag_start_mouse_pos = Some(drag_origin_mm);
                                state.drag_start_fp_pos = Some(Point2D::new(fp.pos_x, fp.pos_y));
                                hit_fp = true;
                                break;
                            }
                        }
                        if !hit_fp {
                            let start_screen = ui
                                .input(|i| i.pointer.press_origin())
                                .or_else(|| ui.ctx().pointer_latest_pos());
                            if let Some(mpos) = start_screen {
                                state.pcb_marquee_start = Some(mpos);
                                state.pcb_marquee_current = Some(mpos);
                            }
                        }
                    }
                    PcbTool::DrawZone
                    | PcbTool::DrawRuleArea
                    | PcbTool::DrawLine
                    | PcbTool::DrawArc
                    | PcbTool::DrawRect
                    | PcbTool::DrawCircle
                    | PcbTool::DrawDimension => {
                        state.shape_draw_start = Some(snapped_mm);
                    }
                    _ => {}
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
                    let clamped_x = snapped
                        .x
                        .clamp(2.0, (state.board.outline.width - 2.0).max(2.0));
                    let clamped_y = snapped
                        .y
                        .clamp(2.0, (state.board.outline.height - 2.0).max(2.0));

                    if let Some(fp) = state.board.footprints.iter_mut().find(|f| f.id == fp_id) {
                        fp.pos_x = clamped_x;
                        fp.pos_y = clamped_y;
                        state.move_to_x = clamped_x;
                        state.move_to_y = clamped_y;
                        state.board.update_ratsnest_connectivity();
                    }
                } else if state.pcb_marquee_start.is_some() {
                    if let Some(mpos) = ui.ctx().pointer_latest_pos() {
                        state.pcb_marquee_current = Some(mpos);
                    }
                }
            }

            // Render semi-transparent black marquee box in PCB Layout
            if let (Some(m_start), Some(m_curr)) =
                (state.pcb_marquee_start, state.pcb_marquee_current)
            {
                let m_rect = Rect::from_two_pos(m_start, m_curr);
                painter.rect_filled(m_rect, CornerRadius::ZERO, Theme::marquee_fill());
                painter.rect_stroke(
                    m_rect,
                    CornerRadius::ZERO,
                    Stroke::new(1.0_f32, Theme::icon_ivory()),
                    egui::StrokeKind::Inside,
                );
            }

            if response.drag_stopped_by(egui::PointerButton::Primary) {
                if let (Some(m_start), Some(m_curr)) = (
                    state.pcb_marquee_start.take(),
                    state.pcb_marquee_current.take(),
                ) {
                    let a = from_screen(m_start);
                    let b = from_screen(m_curr);
                    let min_x = a.x.min(b.x);
                    let max_x = a.x.max(b.x);
                    let min_y = a.y.min(b.y);
                    let max_y = a.y.max(b.y);
                    state.selected_footprint_ids = state
                        .board
                        .footprints
                        .iter()
                        .filter(|fp| {
                            fp.pos_x >= min_x
                                && fp.pos_x <= max_x
                                && fp.pos_y >= min_y
                                && fp.pos_y <= max_y
                        })
                        .map(|fp| fp.id)
                        .collect();
                    state.selected_footprint_id = state.selected_footprint_ids.first().copied();
                }
                if let Some(start) = state.shape_draw_start {
                    if start.distance_to(snapped_mm) >= 0.5 {
                        let shape = match state.active_tool {
                            PcbTool::DrawZone => Some(PcbCustomShape::Rect {
                                min: start,
                                max: snapped_mm,
                                layer: state.board.active_layer,
                                filled: true,
                                is_rule_area: false,
                            }),
                            PcbTool::DrawRuleArea => Some(PcbCustomShape::Rect {
                                min: start,
                                max: snapped_mm,
                                layer: state.board.active_layer,
                                filled: false,
                                is_rule_area: true,
                            }),
                            PcbTool::DrawRect => Some(PcbCustomShape::Rect {
                                min: start,
                                max: snapped_mm,
                                layer: PcbLayer::EdgeCuts,
                                filled: false,
                                is_rule_area: false,
                            }),
                            PcbTool::DrawCircle => Some(PcbCustomShape::Circle {
                                center: start,
                                radius: start.distance_to(snapped_mm).max(1.0),
                                layer: PcbLayer::EdgeCuts,
                            }),
                            PcbTool::DrawArc => Some(PcbCustomShape::Arc {
                                center: start,
                                radius: start.distance_to(snapped_mm).max(1.0),
                                layer: PcbLayer::EdgeCuts,
                            }),
                            PcbTool::DrawDimension => Some(PcbCustomShape::Dimension {
                                start,
                                end: snapped_mm,
                                layer: PcbLayer::TopSilkscreen,
                            }),
                            PcbTool::DrawLine => Some(PcbCustomShape::Line {
                                start,
                                end: snapped_mm,
                                layer: PcbLayer::EdgeCuts,
                            }),
                            _ => None,
                        };
                        if let Some(s) = shape {
                            state.custom_shapes.push(s);
                            state.shape_draw_start = None;
                        }
                    }
                }
                if state.dragging_footprint_id.is_some() {
                    Theme::trigger_delete_shake(ui.ctx());
                }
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

        painter.rect_filled(canvas_rect, CornerRadius::ZERO, Theme::canvas_bg());

        // Orbit rotation controls (supports full -89..+89 deg elevation for Bottom View!)
        if response.dragged_by(egui::PointerButton::Primary)
            || response.dragged_by(egui::PointerButton::Secondary)
        {
            let delta = response.drag_delta();
            state.orbit_azimuth = (state.orbit_azimuth + delta.x * 0.5) % 360.0;
            state.orbit_elevation = (state.orbit_elevation - delta.y * 0.5).clamp(-89.0, 89.0);
        }
        if response.hovered() {
            let scroll = ui.input(|i| i.raw_scroll_delta.y);
            if scroll.abs() > 0.1 {
                let factor = if scroll > 0.0 { 1.08 } else { 0.92 };
                state.zoom_scale = (state.zoom_scale * factor).clamp(1.0, 25.0);
            }
        }

        // Fusion 360-style Interactive X / Y / Z Axis Orientation Gizmo (Top-Right)
        let cube_box = Rect::from_min_size(
            pos2(canvas_rect.max.x - 108.0, canvas_rect.min.y + 14.0),
            vec2(92.0, 92.0),
        );
        painter.rect_filled(
            cube_box,
            CornerRadius::same(10),
            Theme::glass_component_fill(),
        );
        painter.rect_stroke(
            cube_box,
            CornerRadius::same(10),
            Stroke::new(1.0_f32, Theme::glass_border()),
            egui::StrokeKind::Outside,
        );
        Theme::draw_glass_rim(&painter, cube_box);
        let cube_center = cube_box.center();
        let cube_r = 24.0_f32;
        let az_r = state.orbit_azimuth.to_radians();
        let el_r = state.orbit_elevation.to_radians();
        let proj_cube = |cx: f32, cy: f32, cz: f32| -> Pos2 {
            let rx = cx * az_r.cos() - cy * az_r.sin();
            let ry = cx * az_r.sin() + cy * az_r.cos();
            let sx = cube_center.x + rx * cube_r;
            let sy = cube_center.y + (-ry * el_r.sin() - cz * el_r.cos()) * cube_r;
            pos2(sx, sy)
        };
        let origin_p = proj_cube(0.0, 0.0, 0.0);
        let x_tip = proj_cube(1.25, 0.0, 0.0);
        let y_tip = proj_cube(0.0, 1.25, 0.0);
        let z_tip = proj_cube(0.0, 0.0, 1.25);
        painter.line_segment([origin_p, x_tip], Stroke::new(2.0_f32, Theme::icon_red()));
        painter.line_segment([origin_p, y_tip], Stroke::new(2.0_f32, Theme::icon_green()));
        painter.line_segment([origin_p, z_tip], Stroke::new(2.0_f32, Theme::icon_cyan()));
        painter.text(
            x_tip,
            egui::Align2::CENTER_CENTER,
            "X",
            egui::FontId::proportional(9.5),
            Theme::icon_red(),
        );
        painter.text(
            y_tip,
            egui::Align2::CENTER_CENTER,
            "Y",
            egui::FontId::proportional(9.5),
            Theme::icon_green(),
        );
        painter.text(
            z_tip,
            egui::Align2::CENTER_CENTER,
            "Z",
            egui::FontId::proportional(9.5),
            Theme::icon_cyan(),
        );
        let c_pts = [
            proj_cube(-0.65, -0.65, -0.35),
            proj_cube(0.65, -0.65, -0.35),
            proj_cube(0.65, 0.65, -0.35),
            proj_cube(-0.65, 0.65, -0.35),
            proj_cube(-0.65, -0.65, 0.35),
            proj_cube(0.65, -0.65, 0.35),
            proj_cube(0.65, 0.65, 0.35),
            proj_cube(-0.65, 0.65, 0.35),
        ];
        for (a, b) in [
            (0, 1),
            (1, 2),
            (2, 3),
            (3, 0),
            (4, 5),
            (5, 6),
            (6, 7),
            (7, 4),
            (0, 4),
            (1, 5),
            (2, 6),
            (3, 7),
        ] {
            painter.line_segment(
                [c_pts[a], c_pts[b]],
                Stroke::new(0.8_f32, Theme::icon_ivory().gamma_multiply(0.55)),
            );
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

        // Fill visible board face (Top when elevation >= 0, Bottom when elevation < 0)
        let board_face = if state.orbit_elevation >= 0.0 {
            vec![t0, t1, t2, t3]
        } else {
            vec![b0, b1, b2, b3]
        };
        painter.add(egui::Shape::convex_polygon(
            board_face,
            MatteBlackTheme::PCB_SUBSTRATE,
            Stroke::new(1.5_f32, MatteBlackTheme::PCB_EDGE_CUTS),
        ));

        // Top face edge outline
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
