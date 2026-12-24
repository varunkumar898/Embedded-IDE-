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
use core_pcb::board::{RouteAngle, RouteOptions, RoutePlan};
use core_pcb::{
    export_kicad_pcb, export_kicad_sch, sync_schematic_to_board_checked, AlignMode, BomDocument,
    CuratedLibrary, DistributeMode, DrcViolation, GerberParser, KiCadCli, KiCadStatus, PadShape,
    PadType, PcbAlignmentEngine, PcbBoard, PcbFootprint, PcbLayer, Point2D, StackupDefinition,
    SyncVerificationReport,
};

use core_project::StudioProject;
use core_simulation::components::McuConfig;
use core_simulation::schematic::{MultiSheetSchematic, SchematicDocument, DEFAULT_SHEET_ID};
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

impl RouteAngleMode {
    /// Map the UI angle constraint to the core router's angle mode.
    pub fn to_route_angle(self) -> RouteAngle {
        match self {
            Self::Octilinear45 => RouteAngle::Octilinear45,
            Self::Orthogonal90 => RouteAngle::Orthogonal90,
            Self::Free => RouteAngle::Free,
        }
    }
}

/// Resolve the physical target of a route interaction.
///
/// A click/hover within 2 mm of a pad targets that pad's exact center and net;
/// otherwise it targets the grid-snapped cursor. Both the live preview and the
/// commit click use this, so they cannot disagree about the endpoint.
pub fn resolve_route_end(
    board: &PcbBoard,
    mouse_mm: Point2D,
    snapped_mm: Point2D,
) -> (Point2D, Option<Point2D>, Option<String>) {
    for fp in &board.footprints {
        for pad in &fp.pads {
            let p_pos = fp.pad_absolute_position(pad);
            if p_pos.distance_to(mouse_mm) <= 2.0 {
                return (p_pos, Some(p_pos), pad.net.clone());
            }
        }
    }
    (snapped_mm, None, None)
}

/// Single route-planning entry point shared by the live preview and the commit
/// click, so the previewed geometry is exactly the geometry that gets committed.
pub fn plan_route(
    board: &PcbBoard,
    net: &str,
    layer: PcbLayer,
    start: Point2D,
    end: Point2D,
    angle_mode: RouteAngleMode,
    flip_posture: bool,
    walkaround: bool,
) -> RoutePlan {
    board.plan_kicad_route(
        net,
        layer,
        start,
        end,
        RouteOptions {
            angle: angle_mode.to_route_angle(),
            flip_posture,
            walkaround,
        },
    )
}

impl PcbViewState {
    /// Place a via while a route is active, using the same position rule as the
    /// mouse `PlaceVia` tool: the grid-snapped cursor (`via_pos`), never the last
    /// route point.
    ///
    /// The pending previewed segment is committed first through `plan_route`, so
    /// the via always lands on the copper that leads to it instead of floating
    /// away from the end of the last committed segment. A clearance collision
    /// refuses the whole operation and leaves the board untouched, exactly like a
    /// blocked commit click.
    pub fn place_route_via(
        &mut self,
        route_end: Point2D,
        via_pos: Point2D,
    ) -> Result<String, String> {
        let start = self
            .route_start_point
            .ok_or_else(|| "No active route to place a via on".to_string())?;
        let net = self
            .route_current_net
            .clone()
            .unwrap_or_else(|| "Net_Signal".into());
        let walkaround = self.router_mode == core_pcb::board::RouterMode::Walkaround;
        let plan = plan_route(
            &self.board,
            &net,
            self.board.active_layer,
            start,
            route_end,
            self.route_angle_mode,
            self.route_flip_posture,
            walkaround,
        );
        if let Some((other_net, _)) = &plan.collision {
            return Err(format!(
                "Clearance collision with '{}' — via not placed",
                other_net
            ));
        }

        let trace_width = self.board.get_net_class_for_net(&net).trace_width;
        for (seg_a, seg_b) in &plan.segments {
            self.board
                .add_trace(&net, self.board.active_layer, *seg_a, *seg_b, trace_width);
        }

        let class = self.board.get_net_class_for_net(&net);
        let (via_drill, via_diameter) = (class.via_drill, class.via_diameter);
        let start_layer = self.board.active_layer;
        let end_layer = if self.via_target_layer != start_layer {
            self.via_target_layer
        } else if start_layer == PcbLayer::TopCopper {
            PcbLayer::BottomCopper
        } else {
            PcbLayer::TopCopper
        };
        self.board.add_multilayer_via(
            &net,
            via_pos,
            via_drill,
            via_diameter,
            start_layer,
            end_layer,
        );
        self.board.active_layer = end_layer;
        self.route_start_point = Some(via_pos);
        self.board.update_ratsnest_connectivity();

        Ok(format!(
            "Via on '{}' at ({:.1}, {:.1}) ({} -> {})",
            net,
            via_pos.x,
            via_pos.y,
            start_layer.short_name(),
            end_layer.short_name()
        ))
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
    pub route_flip_posture: bool,
    pub router_mode: core_pcb::board::RouterMode,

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
    /// Last folder written by the additive KiCad Inspector project-bundle export.
    pub kicad_bundle_dir: Option<std::path::PathBuf>,
    /// True once the KiCad Inspector has run a live `kicad-cli` probe.
    pub kicad_detected: bool,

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
            route_flip_posture: false,
            router_mode: core_pcb::board::RouterMode::Walkaround,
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
            kicad_bundle_dir: None,
            kicad_detected: false,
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
    /// Ensure at least one schematic sheet exists, using the live editor
    /// document as the default `sheet_1` page.
    pub fn ensure_default_sheet(&mut self, active_doc: &SchematicDocument) {
        if self.multi_sheet.sheets.is_empty() {
            let title = if active_doc.title.trim().is_empty() {
                "Sheet 1".to_string()
            } else {
                active_doc.title.clone()
            };
            self.multi_sheet
                .add_sheet(DEFAULT_SHEET_ID, &title, active_doc.clone());
            self.active_sheet_idx = 0;
        } else if self.active_sheet_idx >= self.multi_sheet.sheets.len() {
            self.active_sheet_idx = self.multi_sheet.sheets.len() - 1;
        }
    }

    /// Persist the live active schematic editor document into its sheet.
    pub fn sync_active_sheet(&mut self, active_doc: &SchematicDocument) {
        self.ensure_default_sheet(active_doc);
        if let Some(active) = self.multi_sheet.sheets.get_mut(self.active_sheet_idx) {
            active.doc = active_doc.clone();
        }
    }

    /// The stable ID of the active schematic sheet.
    pub fn active_sheet_id(&self, _active_doc: &SchematicDocument) -> String {
        if self.multi_sheet.sheets.is_empty() {
            return DEFAULT_SHEET_ID.to_string();
        }
        self.multi_sheet
            .sheets
            .get(self.active_sheet_idx)
            .or_else(|| self.multi_sheet.sheets.first())
            .map(|sheet| sheet.sheet_id.clone())
            .unwrap_or_else(|| DEFAULT_SHEET_ID.to_string())
    }

    /// Canonical all-sheet view used by ERC, traceability, and revision
    /// tracking: every stored sheet plus unsaved live edits on the active one.
    /// An empty sheet list is treated as the single default `sheet_1` page.
    pub fn canonical_multi_sheet(&self, active_doc: &SchematicDocument) -> MultiSheetSchematic {
        if self.multi_sheet.sheets.is_empty() {
            let mut multi = MultiSheetSchematic::new();
            let title = if active_doc.title.trim().is_empty() {
                "Sheet 1".to_string()
            } else {
                active_doc.title.clone()
            };
            multi.add_sheet(DEFAULT_SHEET_ID, &title, active_doc.clone());
            return multi;
        }
        let mut sheets = self.multi_sheet.sheets.clone();
        let active_idx = self.active_sheet_idx.min(sheets.len() - 1);
        if let Some(active) = sheets.get_mut(active_idx) {
            active.doc = active_doc.clone();
        }
        MultiSheetSchematic { sheets }
    }

    /// Save the live active document, create a new sheet with a collision-free
    /// ID, switch to it, and return `(sheet_id, title)`.
    pub fn create_sheet(
        &mut self,
        active_doc: &mut SchematicDocument,
        title: &str,
    ) -> (String, String) {
        self.ensure_default_sheet(active_doc);
        let sheet_id = self.multi_sheet.next_sheet_id();
        let title = if title.trim().is_empty() {
            format!("Sheet {}", self.multi_sheet.sheets.len() + 1)
        } else {
            title.trim().to_string()
        };
        let new_doc = SchematicDocument::new(&title);
        self.sync_active_sheet(active_doc);
        self.multi_sheet
            .add_sheet(&sheet_id, &title, new_doc.clone());
        self.active_sheet_idx = self.multi_sheet.sheets.len() - 1;
        *active_doc = new_doc;
        (sheet_id, title)
    }

    /// Switch to a sheet by index, saving live edits on the current sheet.
    pub fn switch_to_sheet(&mut self, active_doc: &mut SchematicDocument, idx: usize) -> bool {
        self.ensure_default_sheet(active_doc);
        if idx >= self.multi_sheet.sheets.len() {
            return false;
        }
        self.sync_active_sheet(active_doc);
        self.active_sheet_idx = idx;
        if let Some(sheet) = self.multi_sheet.sheets.get(idx) {
            *active_doc = sheet.doc.clone();
            true
        } else {
            false
        }
    }

    /// Switch to a sheet by stable sheet ID.
    pub fn switch_to_sheet_by_id(
        &mut self,
        active_doc: &mut SchematicDocument,
        sheet_id: &str,
    ) -> bool {
        self.ensure_default_sheet(active_doc);
        let Some(idx) = self
            .multi_sheet
            .sheets
            .iter()
            .position(|s| s.sheet_id == sheet_id)
        else {
            return false;
        };
        self.switch_to_sheet(active_doc, idx)
    }

    /// Switch to a sheet by title (case-insensitive, matching hierarchy navigation).
    pub fn switch_to_sheet_by_title(
        &mut self,
        active_doc: &mut SchematicDocument,
        title: &str,
    ) -> bool {
        self.ensure_default_sheet(active_doc);
        let Some(idx) = self
            .multi_sheet
            .sheets
            .iter()
            .position(|s| s.title.eq_ignore_ascii_case(title))
        else {
            return false;
        };
        self.switch_to_sheet(active_doc, idx)
    }

    /// Delete a sheet (never the last one), save live edits, and load the new active sheet.
    pub fn delete_sheet(
        &mut self,
        active_doc: &mut SchematicDocument,
        idx: usize,
    ) -> Option<String> {
        self.ensure_default_sheet(active_doc);
        if self.multi_sheet.sheets.len() <= 1 || idx >= self.multi_sheet.sheets.len() {
            return None;
        }
        self.sync_active_sheet(active_doc);
        let removed = self.multi_sheet.sheets.remove(idx);
        let next_idx = self.active_sheet_idx.min(self.multi_sheet.sheets.len() - 1);
        self.active_sheet_idx = next_idx;
        if let Some(sheet) = self.multi_sheet.sheets.get(next_idx) {
            *active_doc = sheet.doc.clone();
        }
        Some(removed.title)
    }

    /// Count non-power/ground components missing footprints across all sheets.
    pub fn missing_footprint_count(&self, active_doc: &SchematicDocument) -> usize {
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
        self.canonical_multi_sheet(active_doc)
            .sheets
            .iter()
            .map(|sheet| {
                sheet
                    .doc
                    .components
                    .iter()
                    .filter(|c| is_missing(c))
                    .count()
            })
            .sum()
    }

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
        state.missing_footprint_count(&sim_state.schematic)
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
                state.create_sheet(&mut sim_state.schematic, &new_title);
                state.status_message = format!("Created hierarchical sub-sheet '{}'", new_title);
            }
            if let Some(target_title) = sim_state.open_hier_sheet_requested.take() {
                if state.switch_to_sheet_by_title(&mut sim_state.schematic, &target_title) {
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
                    sim_state.request_erc_run = true;
                }
                if ui
                    .button("Requirements")
                    .on_hover_text("Open Requirements & Traceability")
                    .clicked()
                {
                    sim_state.request_open_requirements = true;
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
                        state.sync_active_sheet(&sim_state.schematic);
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
            state.create_sheet(&mut sim_state.schematic, &new_title);
            state.status_message = format!("Created hierarchical sub-sheet '{}'", new_title);
        }
        if let Some(target_title) = sim_state.open_hier_sheet_requested.take() {
            if state.switch_to_sheet_by_title(&mut sim_state.schematic, &target_title) {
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
        if ui.input(|i| i.key_pressed(Key::Slash)) && state.active_tool == PcbTool::RouteTrace {
            state.route_flip_posture = !state.route_flip_posture;
            state.status_message = if state.route_flip_posture {
                "Route posture: Straight-first (KiCad /)".into()
            } else {
                "Route posture: Miter-first 45° (KiCad /)".into()
            };
        }
        if ui.input(|i| i.key_pressed(Key::Backspace)) && state.routing_active {
            if let Some(last) = state.board.traces.pop() {
                state.route_start_point = Some(last.start);
                state.board.update_ratsnest_connectivity();
                state.status_message = "Undid last routed segment".into();
            }
        }
        if ui.input(|i| i.key_pressed(Key::X)) {
            state.active_tool = PcbTool::RouteTrace;
            state.status_message = "Route Trace tool selected".into();
        }
        if ui.input(|i| i.key_pressed(Key::F))
            && !state.routing_active
            && state.active_tool == PcbTool::Select
        {
            if let Some(fp_id) = state.selected_footprint_id {
                if let Some(fp) = state.board.footprints.iter_mut().find(|f| f.id == fp_id) {
                    fp.flip_board_side();
                    let side = if fp.is_bottom { "B.Cu" } else { "F.Cu" };
                    state.status_message = format!("Flipped {} to {}", fp.ref_des, side);
                }
                state.board.update_ratsnest_connectivity();
            }
        }
        if !ui.ctx().wants_keyboard_input() && ui.input(|i| i.key_pressed(Key::H)) {
            state.dim_inactive_layers = !state.dim_inactive_layers;
            state.status_message = if state.dim_inactive_layers {
                "High Contrast mode ON (KiCad H)".into()
            } else {
                "High Contrast mode OFF".into()
            };
        }
        if ui.input(|i| i.key_pressed(Key::V)) && !state.routing_active {
            // During an active route the canvas owns `V` so the via can use the
            // cursor position; this branch only cycles layers when idle.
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
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new("Presets:")
                            .size(10.0)
                            .color(MatteBlackTheme::TEXT_DISABLED),
                    );
                    if ui.small_button("All").clicked() {
                        for layer in PcbLayer::ALL {
                            state.board.layer_visibility.set_visible(layer, true);
                        }
                    }
                    if ui.small_button("Front").clicked() {
                        for layer in PcbLayer::ALL {
                            let show = matches!(
                                layer,
                                PcbLayer::TopCopper
                                    | PcbLayer::TopSilkscreen
                                    | PcbLayer::TopSoldermask
                                    | PcbLayer::TopCourtyard
                                    | PcbLayer::EdgeCuts
                            );
                            state.board.layer_visibility.set_visible(layer, show);
                        }
                        state.board.active_layer = PcbLayer::TopCopper;
                    }
                    if ui.small_button("Back").clicked() {
                        for layer in PcbLayer::ALL {
                            let show = matches!(
                                layer,
                                PcbLayer::BottomCopper
                                    | PcbLayer::BottomSilkscreen
                                    | PcbLayer::BottomSoldermask
                                    | PcbLayer::BottomCourtyard
                                    | PcbLayer::EdgeCuts
                            );
                            state.board.layer_visibility.set_visible(layer, show);
                        }
                        state.board.active_layer = PcbLayer::BottomCopper;
                    }
                    if ui.small_button("Fab").clicked() {
                        for layer in PcbLayer::ALL {
                            let show = matches!(
                                layer,
                                PcbLayer::TopFab | PcbLayer::BottomFab | PcbLayer::EdgeCuts
                            );
                            state.board.layer_visibility.set_visible(layer, show);
                        }
                    }
                });

                ui.horizontal_wrapped(|ui| {
                    ui.checkbox(&mut state.dim_inactive_layers, "High Contrast (H)");
                    ui.checkbox(&mut state.show_zone_fill, "Zones");
                    ui.checkbox(&mut state.show_ratsnest, "Ratsnest");
                });
                ui.separator();

                ui.label(
                    RichText::new("Copper Layers")
                        .strong()
                        .size(10.5)
                        .color(MatteBlackTheme::TEXT_PRIMARY),
                );
                let copper_rows: [(PcbLayer, &str, egui::Color32); 6] = [
                    (PcbLayer::TopCopper, "F.Cu (Top)", MatteBlackTheme::PCB_TOP_COPPER),
                    (
                        PcbLayer::InnerCopper1,
                        "In1.Cu (GND)",
                        MatteBlackTheme::PCB_INNER_COPPER_1,
                    ),
                    (
                        PcbLayer::InnerCopper2,
                        "In2.Cu (PWR)",
                        MatteBlackTheme::PCB_INNER_COPPER_2,
                    ),
                    (
                        PcbLayer::InnerCopper3,
                        "In3.Cu (Sig)",
                        MatteBlackTheme::PCB_INNER_COPPER_1,
                    ),
                    (
                        PcbLayer::InnerCopper4,
                        "In4.Cu (Sig)",
                        MatteBlackTheme::PCB_INNER_COPPER_2,
                    ),
                    (
                        PcbLayer::BottomCopper,
                        "B.Cu (Bottom)",
                        MatteBlackTheme::PCB_BOTTOM_COPPER,
                    ),
                ];

                for (layer, label, color) in copper_rows {
                    let is_active = state.board.active_layer == layer;
                    let mut visible = state.board.layer_visibility.is_visible(layer);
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
                            state.board.layer_visibility.set_visible(layer, visible);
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
                            state.board.layer_visibility.set_visible(layer, true);
                        }
                    });
                }

                ui.separator();
                ui.label(
                    RichText::new("Technical Layers")
                        .strong()
                        .size(10.5)
                        .color(MatteBlackTheme::TEXT_PRIMARY),
                );
                let tech_rows: [(PcbLayer, &str, egui::Color32); 11] = [
                    (
                        PcbLayer::TopSilkscreen,
                        "F.SilkS (Top Silk)",
                        MatteBlackTheme::PCB_SILKSCREEN,
                    ),
                    (
                        PcbLayer::BottomSilkscreen,
                        "B.SilkS (Bot Silk)",
                        MatteBlackTheme::PCB_SILKSCREEN,
                    ),
                    (
                        PcbLayer::TopSoldermask,
                        "F.Mask (Top Mask)",
                        MatteBlackTheme::WARN_TEXT,
                    ),
                    (
                        PcbLayer::BottomSoldermask,
                        "B.Mask (Bot Mask)",
                        MatteBlackTheme::WARN_TEXT,
                    ),
                    (
                        PcbLayer::TopPaste,
                        "F.Paste (Top Paste)",
                        MatteBlackTheme::TEXT_SECONDARY,
                    ),
                    (
                        PcbLayer::BottomPaste,
                        "B.Paste (Bot Paste)",
                        MatteBlackTheme::TEXT_SECONDARY,
                    ),
                    (
                        PcbLayer::TopCourtyard,
                        "F.CrtYd (Top Courtyard)",
                        MatteBlackTheme::ACCENT_TEXT,
                    ),
                    (
                        PcbLayer::BottomCourtyard,
                        "B.CrtYd (Bot Courtyard)",
                        MatteBlackTheme::ACCENT_TEXT,
                    ),
                    (
                        PcbLayer::TopFab,
                        "F.Fab (Top Fab)",
                        MatteBlackTheme::TEXT_DISABLED,
                    ),
                    (
                        PcbLayer::BottomFab,
                        "B.Fab (Bot Fab)",
                        MatteBlackTheme::TEXT_DISABLED,
                    ),
                    (
                        PcbLayer::EdgeCuts,
                        "Edge.Cuts (Outline)",
                        MatteBlackTheme::PCB_EDGE_CUTS,
                    ),
                ];
                for (layer, label, color) in tech_rows {
                    let mut visible = state.board.layer_visibility.is_visible(layer);
                    ui.horizontal(|ui| {
                        ui.add_space(6.0);
                        if ui.checkbox(&mut visible, "").changed() {
                            state.board.layer_visibility.set_visible(layer, visible);
                        }
                        let (r, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                        ui.painter().rect_filled(r, CornerRadius::same(2), color);
                        ui.label(
                            RichText::new(label)
                                .color(MatteBlackTheme::TEXT_SECONDARY)
                                .size(11.0),
                        );
                    });
                }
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
                        // Also emit Pick-and-Place CPL CSV for SMT assembly
                        let cpl_csv = state.board.export_pick_and_place_csv();
                        let cpl_path = temp_dir.join("board_cpl.csv");
                        if std::fs::write(&cpl_path, &cpl_csv).is_ok() {
                            state
                                .exported_gerber_files
                                .insert("board_cpl.csv".into(), cpl_csv);
                            state.exported_file_paths.push(cpl_path);
                        }
                        state.status_message = format!(
                            "KiCad {} plotted {} Gerber, drill & CPL files",
                            version,
                            state.exported_gerber_files.len()
                        );
                    }
                }
                Err(e) => {
                    state.status_message = format!("Failed to initialize KiCad CLI: {}", e);
                }
            },
            KiCadStatus::NotInstalled { .. } => {
                // Built-in RS-274X Gerber, Excellon drill & Pick-and-Place CPL fallback
                let temp_dir = std::env::temp_dir().join("embedded_studio_pcb_export");
                let _ = std::fs::create_dir_all(&temp_dir);
                state.exported_gerber_files.clear();
                state.exported_file_paths.clear();
                state.export_output_dir = Some(temp_dir.clone());

                for &layer in &[
                    PcbLayer::TopCopper,
                    PcbLayer::BottomCopper,
                    PcbLayer::TopSilkscreen,
                    PcbLayer::BottomSilkscreen,
                    PcbLayer::TopSoldermask,
                    PcbLayer::BottomSoldermask,
                    PcbLayer::TopPaste,
                    PcbLayer::BottomPaste,
                    PcbLayer::EdgeCuts,
                ] {
                    let content =
                        core_pcb::gerber::GerberExporter::export_layer(&state.board, layer);
                    let fname = format!("board.{}", layer.gerber_extension());
                    let fpath = temp_dir.join(&fname);
                    let _ = std::fs::write(&fpath, &content);
                    state.exported_gerber_files.insert(fname, content);
                    state.exported_file_paths.push(fpath);
                }
                let drill_content =
                    core_pcb::excellon::ExcellonExporter::export_drill(&state.board);
                let drill_path = temp_dir.join("board.drl");
                let _ = std::fs::write(&drill_path, &drill_content);
                state
                    .exported_gerber_files
                    .insert("board.drl".into(), drill_content);
                state.exported_file_paths.push(drill_path);

                let cpl_csv = state.board.export_pick_and_place_csv();
                let cpl_path = temp_dir.join("board_cpl.csv");
                let _ = std::fs::write(&cpl_path, &cpl_csv);
                state
                    .exported_gerber_files
                    .insert("board_cpl.csv".into(), cpl_csv);
                state.exported_file_paths.push(cpl_path);

                state.show_gerber_dialog = true;
                state.gerber_verify_message = None;
                state.status_message = format!(
                    "Built-in exporter generated {} Gerber, Excellon & CPL files",
                    state.exported_gerber_files.len()
                );
            }
        }
    }
}

mod bottom_panel;
mod canvas;
mod kicad_inspector;
mod panels;

#[cfg(test)]
mod kicad_inspector_tests;
#[cfg(test)]
mod route_plan_tests;
