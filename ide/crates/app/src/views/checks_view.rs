//! Checks & Traceability UI: electrical-rules results, clickable navigation to
//! schematic/PCB targets, revision-bound check-run status, and the small
//! per-frame integration hook used by the app shell.

use crate::app::EmbeddedIdeApp;
use crate::theme::MatteBlackTheme;
use crate::views::requirements_view::RequirementsUiState;
use crate::views::simulation_view::SimulationViewState;
use core_project::{
    build_report, design_revision_fingerprint, CheckCatalog, CheckKind, CheckRef, CheckRunStatus,
    DanglingKind, DesignComponent, TraceabilityReport, TraceabilityState,
};
use core_simulation::{
    rule_title, run_electrical_rules_default, ElectricalRulesReport, FindingTarget,
};
use egui::{Color32, RichText};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChecksTab {
    Erc,
    Traceability,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SelectionRequest {
    Component {
        component_id: usize,
    },
    Net {
        net_name: String,
        component_id: Option<usize>,
    },
}

#[derive(Debug, Clone, Default)]
pub struct ChecksWindowResponse {
    pub run_erc: bool,
    pub selection: Option<SelectionRequest>,
}

pub struct ChecksViewState {
    pub show_checks_window: bool,
    pub show_requirements_window: bool,
    pub active_tab: ChecksTab,
    pub catalog: CheckCatalog,
    pub traceability: TraceabilityState,
    pub erc_report: Option<ElectricalRulesReport>,
    pub erc_report_revision: Option<String>,
    pub last_design_revision: Option<String>,
    pub erc_message: Option<String>,
    pub requirements_ui: RequirementsUiState,
}

impl Default for ChecksViewState {
    fn default() -> Self {
        Self {
            show_checks_window: false,
            show_requirements_window: false,
            active_tab: ChecksTab::Erc,
            catalog: CheckCatalog::builtin(),
            traceability: TraceabilityState::new(),
            erc_report: None,
            erc_report_revision: None,
            last_design_revision: None,
            erc_message: None,
            requirements_ui: RequirementsUiState::default(),
        }
    }
}

/// Build the design component snapshot used to resolve stable-ID links.
pub fn design_components(sim_state: &SimulationViewState) -> Vec<DesignComponent> {
    sim_state
        .schematic
        .components
        .iter()
        .map(|comp| DesignComponent {
            id: comp.id,
            ref_des: comp.ref_des.clone(),
            kind_name: comp.kind.display_name().to_string(),
        })
        .collect()
}

pub fn check_status_color(status: CheckRunStatus) -> Color32 {
    match status {
        CheckRunStatus::NotRun => MatteBlackTheme::TEXT_2,
        CheckRunStatus::Passed => MatteBlackTheme::OK_TEXT,
        CheckRunStatus::Failed => MatteBlackTheme::ERR_TEXT,
    }
}

fn short_revision(revision: Option<&str>) -> String {
    match revision {
        Some(rev) if rev.len() > 12 => format!("{}...", &rev[..12]),
        Some(rev) => rev.to_string(),
        None => "unknown".into(),
    }
}

fn target_selection(target: &FindingTarget) -> Option<SelectionRequest> {
    match target {
        FindingTarget::Component { component_id, .. } => Some(SelectionRequest::Component {
            component_id: *component_id,
        }),
        FindingTarget::Net {
            net_name,
            component_id,
        } => Some(SelectionRequest::Net {
            net_name: net_name.clone(),
            component_id: *component_id,
        }),
        FindingTarget::None => None,
    }
}

fn target_button_label(target: &FindingTarget, design: &[DesignComponent]) -> String {
    match target {
        FindingTarget::Component { ref_des, .. } => format!("Go to {ref_des}"),
        FindingTarget::Net {
            net_name,
            component_id,
        } => match component_id.and_then(|id| design.iter().find(|c| c.id == id)) {
            Some(comp) => format!("Go to net '{net_name}' on {}", comp.label()),
            None => format!("Go to net '{net_name}'"),
        },
        FindingTarget::None => String::new(),
    }
}

pub struct ChecksView;

impl ChecksView {
    /// Render the floating Checks & Traceability window. Returns user actions
    /// for the integration hook to execute after rendering.
    pub fn render_window(
        ctx: &egui::Context,
        workspace: &mut ChecksViewState,
        design: &[DesignComponent],
        report: &TraceabilityReport,
    ) -> ChecksWindowResponse {
        let mut response = ChecksWindowResponse::default();
        if !workspace.show_checks_window {
            return response;
        }
        let mut open = workspace.show_checks_window;
        egui::Window::new("Checks & Traceability")
            .open(&mut open)
            .collapsible(true)
            .resizable(true)
            .default_size(egui::vec2(760.0, 560.0))
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.selectable_value(&mut workspace.active_tab, ChecksTab::Erc, "ERC Results");
                    ui.selectable_value(
                        &mut workspace.active_tab,
                        ChecksTab::Traceability,
                        "Traceability",
                    );
                    ui.separator();
                    if ui
                        .button("Run ERC")
                        .on_hover_text(
                            "Evaluate all electrical rules on the active schematic sheet",
                        )
                        .clicked()
                    {
                        response.run_erc = true;
                    }
                    if ui.button("Requirements...").clicked() {
                        workspace.show_requirements_window = true;
                    }
                    ui.separator();
                    ui.small(format!(
                        "Design revision: {}",
                        short_revision(workspace.last_design_revision.as_deref())
                    ));
                });
                if let Some(message) = &workspace.erc_message {
                    ui.small(message);
                }
                ui.separator();
                match workspace.active_tab {
                    ChecksTab::Erc => {
                        Self::render_erc_tab(ui, workspace, design, report, &mut response);
                    }
                    ChecksTab::Traceability => {
                        Self::render_traceability_tab(ui, workspace, report, &mut response);
                    }
                }
            });
        workspace.show_checks_window = open;
        response
    }

    fn render_erc_tab(
        ui: &mut egui::Ui,
        workspace: &ChecksViewState,
        design: &[DesignComponent],
        _report: &TraceabilityReport,
        response: &mut ChecksWindowResponse,
    ) {
        let Some(erc) = workspace.erc_report.as_ref() else {
            ui.add_space(8.0);
            ui.label("No electrical-rules report has been run for this design yet.");
            ui.small(
                "Click Run ERC (or the ERC toolbar button) to evaluate the active schematic sheet.",
            );
            return;
        };
        let stale =
            workspace.erc_report_revision.as_deref() != workspace.last_design_revision.as_deref();
        if stale {
            ui.colored_label(
                MatteBlackTheme::WARN_TEXT,
                "Stale report: the design changed since this ERC run. Run ERC again to refresh.",
            );
        }
        ui.horizontal_wrapped(|ui| {
            let error_color = if erc.error_count() > 0 {
                MatteBlackTheme::ERR_TEXT
            } else {
                MatteBlackTheme::OK_TEXT
            };
            ui.colored_label(error_color, format!("{} error(s)", erc.error_count()));
            ui.colored_label(
                MatteBlackTheme::WARN_TEXT,
                format!("{} warning(s)", erc.warning_count()),
            );
            ui.separator();
            ui.small(format!("{} rule(s) evaluated", erc.rules_evaluated.len()));
        });
        ui.add_space(4.0);

        // Compact rule status board.
        egui::CollapsingHeader::new("Rule status")
            .default_open(true)
            .show(ui, |ui| {
                for (rule_id, passed) in erc.rule_outcomes() {
                    let count = erc.findings_for_rule(&rule_id).len();
                    ui.horizontal(|ui| {
                        ui.monospace(&rule_id);
                        ui.label(rule_title(&rule_id));
                        if passed {
                            ui.colored_label(MatteBlackTheme::OK_TEXT, "passed");
                        } else {
                            ui.colored_label(
                                MatteBlackTheme::ERR_TEXT,
                                format!("failed ({count} finding(s))"),
                            );
                        }
                    });
                }
            });
        ui.add_space(4.0);

        if erc.findings.is_empty() {
            ui.colored_label(
                MatteBlackTheme::OK_TEXT,
                "No electrical rule findings. All rules passed.",
            );
            return;
        }

        ui.strong(format!("Findings ({})", erc.findings.len()));
        egui::ScrollArea::vertical()
            .max_height(340.0)
            .show(ui, |ui| {
                for (idx, finding) in erc.findings.iter().enumerate() {
                    let severity_color = match finding.severity {
                        core_simulation::erc::ErcSeverity::Error => MatteBlackTheme::ERR_TEXT,
                        core_simulation::erc::ErcSeverity::Warning => MatteBlackTheme::WARN_TEXT,
                    };
                    let severity_text = match finding.severity {
                        core_simulation::erc::ErcSeverity::Error => "ERROR",
                        core_simulation::erc::ErcSeverity::Warning => "WARNING",
                    };
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.colored_label(
                                severity_color,
                                RichText::new(severity_text).strong().monospace(),
                            );
                            ui.strong(format!(
                                "{} {}",
                                finding.rule_id,
                                rule_title(&finding.rule_id)
                            ));
                        });
                        ui.label(&finding.message);
                        ui.horizontal_wrapped(|ui| {
                            ui.small(format!("Fix: {}", finding.fix_hint));
                            if let Some(selection) = target_selection(&finding.target) {
                                let label = target_button_label(&finding.target, design);
                                if ui
                                    .button(label)
                                    .on_hover_text(
                                        "Select this target in the schematic / PCB views",
                                    )
                                    .clicked()
                                {
                                    response.selection = Some(selection);
                                }
                            }
                        });
                    });
                    if idx + 1 < erc.findings.len() {
                        ui.add_space(4.0);
                    }
                }
            });
    }

    fn render_traceability_tab(
        ui: &mut egui::Ui,
        workspace: &mut ChecksViewState,
        report: &TraceabilityReport,
        response: &mut ChecksWindowResponse,
    ) {
        let unlinked = report.unlinked_requirements.len();
        let dangling = report.dangling_links.len();
        let incomplete = report.incomplete_requirements.len();
        ui.horizontal_wrapped(|ui| {
            ui.label(format!("{} requirement(s)", report.traces.len()));
            ui.separator();
            if unlinked > 0 {
                ui.colored_label(MatteBlackTheme::WARN_TEXT, format!("{unlinked} unlinked"));
            } else {
                ui.colored_label(MatteBlackTheme::OK_TEXT, "no unlinked requirements");
            }
            ui.separator();
            if dangling > 0 || incomplete > 0 {
                ui.colored_label(
                    MatteBlackTheme::ERR_TEXT,
                    format!("{dangling} dangling link(s), {incomplete} incomplete requirement(s)"),
                );
            } else {
                ui.colored_label(MatteBlackTheme::OK_TEXT, "all links resolved");
            }
        });
        ui.separator();
        if report.traces.is_empty() {
            ui.label("No requirements defined yet.");
            if ui.button("Open Requirements Editor").clicked() {
                workspace.show_requirements_window = true;
            }
            return;
        }
        egui::ScrollArea::vertical()
            .max_height(430.0)
            .show(ui, |ui| {
                for trace in &report.traces {
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.strong(&trace.requirement.id);
                            ui.colored_label(
                                MatteBlackTheme::TEXT_2,
                                format!("[{}]", trace.requirement.status.label()),
                            );
                            if trace.unlinked {
                                ui.colored_label(MatteBlackTheme::WARN_TEXT, "UNLINKED");
                            }
                            ui.label(&trace.requirement.description);
                        });
                        if !trace.requirement.limit.trim().is_empty() {
                            ui.small(format!("Limit: {}", trace.requirement.limit));
                        }
                        ui.horizontal_wrapped(|ui| {
                            ui.small("Components:");
                            if trace.components.is_empty() {
                                ui.small("none");
                            }
                            for comp in &trace.components {
                                if ui
                                    .link(&comp.label)
                                    .on_hover_text("Select this component in the schematic view")
                                    .clicked()
                                {
                                    response.selection = Some(SelectionRequest::Component {
                                        component_id: comp.component_id,
                                    });
                                }
                            }
                        });
                        ui.horizontal_wrapped(|ui| {
                            ui.small("Checks:");
                            if trace.checks.is_empty() {
                                ui.small("none");
                            }
                            for check in &trace.checks {
                                let text = format!("{} [{}]", check.title, check.status.label());
                                let hover = format!(
                                    "{} status: {} (requirement status is tracked separately)",
                                    check.reference.key(),
                                    check.status.label()
                                );
                                let label =
                                    RichText::new(text).color(check_status_color(check.status));
                                if ui
                                    .add(egui::Label::new(label).sense(egui::Sense::click()))
                                    .on_hover_text(hover)
                                    .clicked()
                                {
                                    let tab = match check.reference.kind {
                                        CheckKind::ErcRule => ChecksTab::Erc,
                                        _ => ChecksTab::Traceability,
                                    };
                                    workspace.active_tab = tab;
                                }
                            }
                        });
                    });
                }
            });
        if !report.dangling_links.is_empty() {
            ui.separator();
            ui.strong("Dangling links");
            for dangling in &report.dangling_links {
                ui.colored_label(
                    MatteBlackTheme::ERR_TEXT,
                    dangling_link_label(&dangling.requirement_id, &dangling.kind),
                );
            }
        }
    }
}

impl ChecksView {
    /// Per-frame hook invoked after the central workspace has been rendered.
    /// It keeps traceability results bound to the current design revision,
    /// records validation/ERC runs, renders the floating windows, and applies
    /// click-to-select navigation.
    pub fn integrate(app: &mut EmbeddedIdeApp, ctx: &egui::Context) {
        let parts = [
            serde_json::to_string(&app.simulation_view_state.schematic).unwrap_or_default(),
            serde_json::to_string(&app.pcb_view_state.multi_sheet).unwrap_or_default(),
            serde_json::to_string(&app.pcb_view_state.board).unwrap_or_default(),
        ];
        let fingerprint = design_revision_fingerprint(&parts);
        let changed = app
            .checks_view_state
            .traceability
            .sync_design_revision(&fingerprint);
        if changed {
            app.checks_view_state.erc_report_revision = None;
            app.checks_view_state.erc_message =
                Some("Design changed: recorded check results reset to 'not run'.".into());
        }
        app.checks_view_state.last_design_revision = Some(fingerprint);

        let mut repaint = changed;
        if app.simulation_view_state.request_open_requirements {
            app.simulation_view_state.request_open_requirements = false;
            app.checks_view_state.show_requirements_window = true;
            repaint = true;
        }
        if app.simulation_view_state.request_record_validation_results {
            app.simulation_view_state.request_record_validation_results = false;
            let results = app.simulation_view_state.validation_results.clone();
            let trace = &mut app.checks_view_state.traceability;
            for result in &results {
                trace.record_validation_result(&result.name, result.passed);
            }
            repaint = true;
        }
        if app.simulation_view_state.request_erc_run {
            app.simulation_view_state.request_erc_run = false;
            Self::run_erc(app);
            repaint = true;
        }

        let design = design_components(&app.simulation_view_state);
        let report = {
            let checks = &app.checks_view_state;
            build_report(
                &app.requirements_plan,
                &design,
                &checks.catalog,
                &checks.traceability,
            )
        };

        let response = Self::render_window(ctx, &mut app.checks_view_state, &design, &report);
        let mut selection = response.selection;
        if response.run_erc {
            Self::run_erc(app);
            repaint = true;
        }
        let checks_open_before = app.checks_view_state.show_checks_window;
        if app.checks_view_state.show_requirements_window {
            if let Some(req_selection) =
                crate::views::requirements_view::RequirementsView::render_window(
                    ctx,
                    &mut app.checks_view_state,
                    &mut app.requirements_plan,
                    &report,
                    &design,
                )
            {
                selection = Some(req_selection);
            }
        }
        if app.checks_view_state.show_checks_window != checks_open_before {
            repaint = true;
        }
        if let Some(request) = selection {
            Self::apply_selection(app, &request);
            repaint = true;
        }
        if repaint {
            ctx.request_repaint();
        }
    }

    fn run_erc(app: &mut EmbeddedIdeApp) {
        let mcu_cfg = app.simulation_view_state.find_mcu_config();
        let report =
            run_electrical_rules_default(&app.simulation_view_state.schematic, mcu_cfg.as_ref());
        let failed: Vec<String> = report
            .failed_rule_ids()
            .into_iter()
            .map(str::to_string)
            .collect();
        {
            let catalog = &app.checks_view_state.catalog;
            let trace = &mut app.checks_view_state.traceability;
            trace.record_erc_run(catalog, failed.iter().map(String::as_str));
        }
        let summary = format!(
            "ERC complete: {} error(s), {} warning(s)",
            report.error_count(),
            report.warning_count()
        );
        app.checks_view_state.erc_report = Some(report);
        app.checks_view_state.erc_report_revision =
            app.checks_view_state.last_design_revision.clone();
        app.checks_view_state.erc_message = Some(summary.clone());
        app.checks_view_state.show_checks_window = true;
        app.checks_view_state.active_tab = ChecksTab::Erc;
        if app.active_workspace_mode == core_project::WorkspaceMode::PcbDesign {
            app.pcb_view_state.status_message = summary;
        } else {
            app.simulation_view_state.status_message = Some(summary);
        }
    }

    fn apply_selection(app: &mut EmbeddedIdeApp, request: &SelectionRequest) {
        match request {
            SelectionRequest::Component { component_id } => {
                Self::select_component(app, *component_id);
            }
            SelectionRequest::Net {
                net_name,
                component_id,
            } => {
                app.simulation_view_state.highlighted_net = Some(net_name.clone());
                app.pcb_view_state.highlighted_net = Some(net_name.clone());
                if let Some(id) = component_id {
                    Self::select_component(app, *id);
                }
                let message = format!("Highlighted net '{net_name}'");
                if app.active_workspace_mode == core_project::WorkspaceMode::PcbDesign {
                    app.pcb_view_state.status_message = message;
                } else {
                    app.simulation_view_state.status_message = Some(message);
                }
            }
        }
    }

    fn select_component(app: &mut EmbeddedIdeApp, component_id: usize) {
        let in_active = app
            .simulation_view_state
            .schematic
            .components
            .iter()
            .any(|c| c.id == component_id);
        if !in_active {
            let found_sheet = app
                .pcb_view_state
                .multi_sheet
                .sheets
                .iter()
                .position(|sheet| sheet.doc.components.iter().any(|c| c.id == component_id));
            if let Some(idx) = found_sheet {
                let active_idx = app.pcb_view_state.active_sheet_idx;
                if let Some(active) = app.pcb_view_state.multi_sheet.sheets.get_mut(active_idx) {
                    active.doc = app.simulation_view_state.schematic.clone();
                }
                app.pcb_view_state.active_sheet_idx = idx;
                app.simulation_view_state.schematic =
                    app.pcb_view_state.multi_sheet.sheets[idx].doc.clone();
            }
        }
        let selected = app
            .simulation_view_state
            .schematic
            .components
            .iter()
            .find(|c| c.id == component_id)
            .map(|c| (c.ref_des.clone(), c.kind.display_name().to_string()));
        let Some((ref_des, kind_name)) = selected else {
            let message =
                format!("Component id {component_id} is not present in the active schematic");
            if app.active_workspace_mode == core_project::WorkspaceMode::PcbDesign {
                app.pcb_view_state.status_message = message;
            } else {
                app.simulation_view_state.status_message = Some(message);
            }
            return;
        };
        app.simulation_view_state.selected_component_id = Some(component_id);
        app.simulation_view_state.selected_component_ids.clear();
        app.simulation_view_state
            .selected_component_ids
            .insert(component_id);
        app.simulation_view_state.selected_wire_id = None;
        app.simulation_view_state.selected_wire_ids.clear();
        app.simulation_view_state.status_message = Some(format!(
            "Selected {ref_des} ({kind_name}, id {component_id}) from check target"
        ));
        let fp_id = app
            .pcb_view_state
            .board
            .footprints
            .iter()
            .find(|f| f.ref_des.eq_ignore_ascii_case(&ref_des))
            .map(|f| f.id);
        if let Some(fp_id) = fp_id {
            app.pcb_view_state.selected_footprint_id = Some(fp_id);
            app.pcb_view_state.selected_footprint_ids = vec![fp_id];
            app.pcb_view_state.status_message =
                format!("Selected footprint {ref_des} from check target");
        }
    }
}

/// Helper used by tests and UI to describe a dangling link for display.
pub fn dangling_link_label(requirement_id: &str, kind: &core_project::DanglingKind) -> String {
    match kind {
        DanglingKind::Component(id) => {
            format!("{requirement_id}: linked component id {id} no longer exists")
        }
        DanglingKind::Check(check) => {
            format!(
                "{requirement_id}: linked check '{}' is not in the check catalog",
                check.key()
            )
        }
    }
}

/// Exposed for UI tooltips: whether a check can be recorded by this build.
pub fn is_known_check(workspace: &ChecksViewState, check: &CheckRef) -> bool {
    workspace.catalog.contains(check)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finding_targets_map_to_clickable_component_and_net_selections() {
        let component = FindingTarget::Component {
            component_id: 4,
            ref_des: "U1".into(),
        };
        assert_eq!(
            target_selection(&component),
            Some(SelectionRequest::Component { component_id: 4 })
        );
        let design = vec![DesignComponent {
            id: 4,
            ref_des: "U1".into(),
            kind_name: "Microcontroller".into(),
        }];
        assert_eq!(target_button_label(&component, &design), "Go to U1");

        let net = FindingTarget::Net {
            net_name: "3V3".into(),
            component_id: Some(4),
        };
        assert_eq!(
            target_selection(&net),
            Some(SelectionRequest::Net {
                net_name: "3V3".into(),
                component_id: Some(4),
            })
        );
        assert_eq!(
            target_button_label(&net, &design),
            "Go to net '3V3' on U1 (Microcontroller)"
        );
        assert_eq!(target_selection(&FindingTarget::None), None);
        assert_eq!(target_button_label(&FindingTarget::None, &design), "");
    }

    #[test]
    fn design_components_use_stable_ids_and_live_refdes() {
        let mut sim = SimulationViewState::default();
        let r1 = sim.schematic.add_component(
            core_simulation::components::ComponentKind::Resistor,
            0.0,
            0.0,
        );
        sim.schematic.components[0].ref_des = "R5".into();
        let design = design_components(&sim);
        assert_eq!(design.len(), 1);
        assert_eq!(design[0].id, r1);
        assert_eq!(design[0].ref_des, "R5");
        assert_eq!(design[0].kind_name, "Resistor");
    }

    #[test]
    fn dangling_link_labels_explain_component_and_unknown_check() {
        assert_eq!(
            dangling_link_label("REQ-001", &DanglingKind::Component(9)),
            "REQ-001: linked component id 9 no longer exists"
        );
        let check = CheckRef::erc("ERC-999");
        assert_eq!(
            dangling_link_label("REQ-002", &DanglingKind::Check(check.clone())),
            "REQ-002: linked check 'ERC:ERC-999' is not in the check catalog"
        );
        let workspace = ChecksViewState::default();
        assert!(is_known_check(&workspace, &CheckRef::erc("ERC-001")));
        assert!(!is_known_check(&workspace, &check));
    }

    #[test]
    fn status_colors_distinguish_check_outcomes() {
        assert_ne!(
            check_status_color(CheckRunStatus::Passed),
            check_status_color(CheckRunStatus::Failed)
        );
        assert_ne!(
            check_status_color(CheckRunStatus::NotRun),
            check_status_color(CheckRunStatus::Failed)
        );
        assert_ne!(
            check_status_color(CheckRunStatus::NotRun),
            check_status_color(CheckRunStatus::Passed)
        );
        assert_eq!(
            check_status_color(CheckRunStatus::NotRun),
            MatteBlackTheme::TEXT_2
        );
    }
}

// __APPEND__
