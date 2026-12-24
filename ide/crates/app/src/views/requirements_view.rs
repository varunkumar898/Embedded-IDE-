//! Requirements editor with acceptance limits, block diagram, traceability
//! links (sheet-scoped component keys and catalogued checks), and unlinked
//! reports. Changes are auto-saved by the app shell to the active project.

use crate::theme::MatteBlackTheme;
use crate::views::checks_view::{
    check_status_color, dangling_link_label, ChecksTab, ChecksViewState, SelectionRequest,
};
use core_project::{
    CheckKind, CheckRef, ComponentKey, DesignComponent, Requirement, RequirementPlan,
    RequirementStatus, TraceabilityReport, TraceabilityState,
};
use egui::{RichText, Ui};

pub struct RequirementsUiState {
    pub selected_requirement: Option<String>,
    pub new_id: String,
    pub new_description: String,
    pub new_limit: String,
    pub new_block_id: String,
    pub new_block_label: String,
    pub new_conn_from: String,
    pub new_conn_to: String,
    pub new_conn_label: String,
    pub check_search: String,
    pub component_search: String,
    pub plan_path: String,
    pub status_message: Option<String>,
}

impl Default for RequirementsUiState {
    fn default() -> Self {
        Self {
            selected_requirement: None,
            new_id: String::new(),
            new_description: String::new(),
            new_limit: String::new(),
            new_block_id: String::new(),
            new_block_label: String::new(),
            new_conn_from: String::new(),
            new_conn_to: String::new(),
            new_conn_label: String::new(),
            check_search: String::new(),
            component_search: String::new(),
            plan_path: String::new(),
            status_message: None,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct RequirementsWindowResponse {
    pub selection: Option<SelectionRequest>,
    pub plan_changed: bool,
    pub save_now: bool,
    pub discard_changes: bool,
}

pub struct RequirementsView;

impl RequirementsView {
    #[allow(clippy::too_many_arguments)]
    pub fn render_window(
        ctx: &egui::Context,
        workspace: &mut ChecksViewState,
        plan: &mut RequirementPlan,
        report: &TraceabilityReport,
        design: &[DesignComponent],
        requirements_dirty: bool,
        persist_error: Option<&str>,
    ) -> RequirementsWindowResponse {
        let mut response = RequirementsWindowResponse::default();
        if !workspace.show_requirements_window {
            return response;
        }
        let mut open = workspace.show_requirements_window;
        {
            let catalog = &workspace.catalog;
            let traceability = &workspace.traceability;
            let requirements_ui = &mut workspace.requirements_ui;
            let active_tab = &mut workspace.active_tab;
            let show_checks_window = &mut workspace.show_checks_window;

            egui::Window::new("Requirements & Traceability")
                .open(&mut open)
                .collapsible(true)
                .resizable(true)
                .default_size(egui::vec2(780.0, 640.0))
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        Self::render_body(
                            ui,
                            plan,
                            catalog,
                            traceability,
                            report,
                            design,
                            requirements_ui,
                            active_tab,
                            show_checks_window,
                            requirements_dirty,
                            persist_error,
                            &mut response,
                        );
                    });
                });
        }
        workspace.show_requirements_window = open;
        response
    }

    #[allow(clippy::too_many_arguments)]
    fn render_body(
        ui: &mut Ui,
        plan: &mut RequirementPlan,
        catalog: &core_project::CheckCatalog,
        traceability: &TraceabilityState,
        report: &TraceabilityReport,
        design: &[DesignComponent],
        ui_state: &mut RequirementsUiState,
        active_tab: &mut ChecksTab,
        show_checks_window: &mut bool,
        requirements_dirty: bool,
        persist_error: Option<&str>,
        response: &mut RequirementsWindowResponse,
    ) {
        ui.horizontal_wrapped(|ui| {
            ui.label("Plan:");
            if ui
                .add(
                    egui::TextEdit::singleline(&mut plan.title)
                        .hint_text("Requirements plan title")
                        .desired_width(170.0),
                )
                .changed()
            {
                response.plan_changed = true;
            }
            ui.separator();
            let file_label = if ui_state.plan_path.trim().is_empty() {
                "(no project requirements file)".to_string()
            } else {
                ui_state.plan_path.clone()
            };
            ui.small(format!("Auto-save file: {file_label}"));
            if ui
                .button("Save Now")
                .on_hover_text("Write the requirements plan to the active project file")
                .clicked()
            {
                response.save_now = true;
            }
            if ui
                .add_enabled(requirements_dirty, egui::Button::new("Discard Changes"))
                .on_hover_text("Reload requirements from the project file, discarding edits")
                .clicked()
            {
                response.discard_changes = true;
            }
        });
        if requirements_dirty {
            ui.colored_label(
                MatteBlackTheme::WARN_TEXT,
                "Unsaved requirement changes: save or discard before switching projects.",
            );
        }
        if let Some(error) = persist_error {
            ui.colored_label(
                MatteBlackTheme::ERR_TEXT,
                format!("Requirement save failed: {error}"),
            );
        }
        if let Some(message) = &ui_state.status_message {
            ui.small(message);
        }
        ui.separator();

        // Add-requirement row.
        let mut add_requested = false;
        ui.horizontal_wrapped(|ui| {
            ui.label("New requirement:");
            ui.add(
                egui::TextEdit::singleline(&mut ui_state.new_id)
                    .hint_text("REQ-001")
                    .desired_width(90.0),
            );
            ui.add(
                egui::TextEdit::singleline(&mut ui_state.new_description)
                    .hint_text("Description")
                    .desired_width(190.0),
            );
            ui.add(
                egui::TextEdit::singleline(&mut ui_state.new_limit)
                    .hint_text("Limit e.g. <= 100 mA")
                    .desired_width(150.0),
            );
            if ui.button("Add Requirement").clicked() {
                add_requested = true;
            }
        });
        if add_requested {
            let id = if ui_state.new_id.trim().is_empty() {
                plan.suggest_next_id()
            } else {
                ui_state.new_id.trim().to_string()
            };
            let description = ui_state.new_description.trim().to_string();
            let limit = ui_state.new_limit.trim().to_string();
            if description.is_empty() {
                ui_state.status_message =
                    Some("Cannot add requirement: description must not be empty".into());
            } else {
                let requirement = Requirement::new(id.clone(), description, limit);
                match plan.add_requirement(requirement) {
                    Ok(()) => {
                        ui_state.selected_requirement = Some(id.clone());
                        ui_state.new_id.clear();
                        ui_state.new_description.clear();
                        ui_state.new_limit.clear();
                        ui_state.status_message = Some(format!("Added requirement {id}"));
                        response.plan_changed = true;
                    }
                    Err(err) => {
                        ui_state.status_message = Some(format!("Cannot add requirement: {err}"));
                    }
                }
            }
        }

        ui.add_space(4.0);
        ui.strong(format!("Requirements ({})", plan.requirements.len()));
        if plan.requirements.is_empty() {
            ui.small("No requirements defined yet. Add one above to start tracing.");
        } else {
            let mut select_id: Option<String> = None;
            let mut remove_id: Option<String> = None;
            egui::ScrollArea::vertical()
                .id_salt("requirements_list")
                .max_height(130.0)
                .show(ui, |ui| {
                    for req in &plan.requirements {
                        ui.horizontal_wrapped(|ui| {
                            let selected =
                                ui_state.selected_requirement.as_deref() == Some(req.id.as_str());
                            if ui
                                .selectable_label(
                                    selected,
                                    format!("{} [{}]", req.id, req.status.label()),
                                )
                                .clicked()
                            {
                                select_id = Some(req.id.clone());
                            }
                            let desc = if req.description.trim().is_empty() {
                                "(no description)"
                            } else {
                                req.description.as_str()
                            };
                            ui.label(desc);
                            if ui.small_button("Remove").clicked() {
                                remove_id = Some(req.id.clone());
                            }
                        });
                    }
                });
            if let Some(id) = select_id {
                ui_state.selected_requirement = Some(id);
            }
            if let Some(id) = remove_id {
                if plan.remove_requirement(&id).is_some() {
                    if ui_state.selected_requirement.as_deref() == Some(id.as_str()) {
                        ui_state.selected_requirement = None;
                    }
                    ui_state.status_message = Some(format!("Removed requirement {id}"));
                    response.plan_changed = true;
                }
            }
        }

        if ui_state
            .selected_requirement
            .as_deref()
            .map_or(true, |id| plan.requirement(id).is_none())
        {
            ui_state.selected_requirement = plan.requirements.first().map(|r| r.id.clone());
        }

        if let Some(selected_id) = ui_state.selected_requirement.clone() {
            if let Some(req) = plan.requirement_mut(&selected_id) {
                ui.separator();
                Self::render_requirement_details(
                    ui,
                    req,
                    catalog,
                    traceability,
                    design,
                    ui_state,
                    active_tab,
                    show_checks_window,
                    response,
                );
            }
        }

        // Unlinked and dangling reports.
        ui.separator();
        ui.strong("Unlinked Requirements");
        if report.unlinked_requirements.is_empty() {
            ui.colored_label(
                MatteBlackTheme::OK_TEXT,
                "None - every requirement has at least one component or check link.",
            );
        } else {
            for id in &report.unlinked_requirements {
                let desc = plan
                    .requirement(id)
                    .map(|r| r.description.as_str())
                    .unwrap_or("(missing requirement)");
                ui.colored_label(
                    MatteBlackTheme::WARN_TEXT,
                    format!("{id}: {desc} - link a component or a check"),
                );
            }
        }
        if !report.incomplete_requirements.is_empty() {
            ui.add_space(4.0);
            ui.strong("Requirements With Unresolved Links");
            for id in &report.incomplete_requirements {
                ui.colored_label(
                    MatteBlackTheme::ERR_TEXT,
                    format!("{id}: at least one linked component or check no longer resolves"),
                );
            }
        }
        if !report.dangling_links.is_empty() {
            ui.add_space(4.0);
            ui.strong("Dangling Links");
            for dangling in &report.dangling_links {
                ui.colored_label(
                    MatteBlackTheme::ERR_TEXT,
                    dangling_link_label(&dangling.requirement_id, &dangling.kind),
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn render_requirement_details(
        ui: &mut Ui,
        req: &mut Requirement,
        catalog: &core_project::CheckCatalog,
        traceability: &TraceabilityState,
        design: &[DesignComponent],
        ui_state: &mut RequirementsUiState,
        active_tab: &mut ChecksTab,
        show_checks_window: &mut bool,
        response: &mut RequirementsWindowResponse,
    ) {
        ui.horizontal_wrapped(|ui| {
            ui.strong(format!("Requirement {}", req.id));
            ui.separator();
            ui.label("Status:");
            let status_before = req.status;
            egui::ComboBox::from_id_salt("requirement_status_combo")
                .selected_text(req.status.label())
                .show_ui(ui, |ui| {
                    for status in RequirementStatus::ALL {
                        ui.selectable_value(&mut req.status, status, status.label());
                    }
                });
            if req.status != status_before {
                response.plan_changed = true;
            }
            ui.separator();
            ui.small("Check run status is tracked separately from requirement status.");
        });
        ui.horizontal(|ui| {
            ui.label("Description:");
            if ui
                .add(egui::TextEdit::singleline(&mut req.description).desired_width(f32::INFINITY))
                .changed()
            {
                response.plan_changed = true;
            }
        });
        ui.horizontal(|ui| {
            ui.label("Limit:");
            if ui
                .add(
                    egui::TextEdit::singleline(&mut req.limit)
                        .hint_text("Measurable acceptance limit / criterion")
                        .desired_width(f32::INFINITY),
                )
                .changed()
            {
                response.plan_changed = true;
            }
        });

        // Linked components (sheet-scoped keys, labels resolved live from the design).
        ui.add_space(4.0);
        let mut unlink_component: Option<ComponentKey> = None;
        ui.horizontal_wrapped(|ui| {
            ui.small("Linked components:");
            if req.linked_components.is_empty() {
                ui.small("none");
            }
            for key in &req.linked_components {
                match design
                    .iter()
                    .find(|c| c.sheet_id == key.sheet_id && c.component_id == key.component_id)
                {
                    Some(comp) => {
                        let label = format!(
                            "{} [{}#{}]",
                            comp.qualified_label(),
                            comp.sheet_id,
                            comp.component_id
                        );
                        if ui
                            .link(label)
                            .on_hover_text("Select this component on its schematic sheet")
                            .clicked()
                        {
                            response.selection = Some(SelectionRequest::Component {
                                sheet_id: key.sheet_id.clone(),
                                component_id: key.component_id,
                            });
                        }
                    }
                    None => {
                        ui.colored_label(
                            MatteBlackTheme::ERR_TEXT,
                            format!(
                                "missing component {} on sheet {}",
                                key.component_id, key.sheet_id
                            ),
                        );
                    }
                }
                if ui
                    .small_button("x")
                    .on_hover_text("Unlink this component")
                    .clicked()
                {
                    unlink_component = Some(key.clone());
                }
            }
        });
        if let Some(key) = unlink_component {
            if req.unlink_component(&key) {
                ui_state.status_message = Some(format!("Unlinked component {key}"));
                response.plan_changed = true;
            }
        }

        let mut link_component: Option<ComponentKey> = None;
        egui::CollapsingHeader::new("Link a component")
            .default_open(false)
            .show(ui, |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut ui_state.component_search)
                        .hint_text("Filter components by refdes, kind, or sheet")
                        .desired_width(260.0),
                );
                let filter = ui_state.component_search.trim().to_ascii_lowercase();
                egui::ScrollArea::vertical()
                    .id_salt("requirement_component_picker")
                    .max_height(110.0)
                    .show(ui, |ui| {
                        for comp in design {
                            let already_linked = req.linked_components.iter().any(|key| {
                                key.sheet_id == comp.sheet_id
                                    && key.component_id == comp.component_id
                            });
                            if already_linked {
                                continue;
                            }
                            if !filter.is_empty()
                                && !comp.ref_des.to_ascii_lowercase().contains(&filter)
                                && !comp.kind_name.to_ascii_lowercase().contains(&filter)
                                && !comp.sheet_id.to_ascii_lowercase().contains(&filter)
                                && !comp.sheet_title.to_ascii_lowercase().contains(&filter)
                            {
                                continue;
                            }
                            let label = format!(
                                "+ {} [{}#{}]",
                                comp.qualified_label(),
                                comp.sheet_id,
                                comp.component_id
                            );
                            if ui.button(label).clicked() {
                                link_component = Some(ComponentKey::new(
                                    comp.sheet_id.clone(),
                                    comp.component_id,
                                ));
                            }
                        }
                    });
            });
        if let Some(key) = link_component {
            if req.link_component(key.clone()) {
                ui_state.status_message = Some(format!("Linked component {key}"));
                response.plan_changed = true;
            }
        }

        // Linked checks and their independent run status.
        ui.add_space(4.0);
        let mut unlink_check: Option<CheckRef> = None;
        ui.horizontal_wrapped(|ui| {
            ui.small("Linked checks:");
            if req.linked_checks.is_empty() {
                ui.small("none");
            }
            for check in &req.linked_checks {
                let known = catalog.get(check);
                let status = traceability.status_of(check);
                let title = known
                    .map(|descriptor| descriptor.title.as_str())
                    .unwrap_or("unknown check");
                let status_text = if known.is_some() {
                    status.label()
                } else {
                    "not in catalog"
                };
                let color = if known.is_some() {
                    check_status_color(status)
                } else {
                    MatteBlackTheme::ERR_TEXT
                };
                let label = RichText::new(format!(
                    "{} {} [{}]",
                    check.kind.label(),
                    title,
                    status_text
                ))
                .color(color);
                if ui
                    .add(egui::Label::new(label).sense(egui::Sense::click()))
                    .on_hover_text(
                        "Click to view check status. Check run status resets to 'not run' when the design changes.",
                    )
                    .clicked()
                {
                    *active_tab = if check.kind == CheckKind::ErcRule {
                        ChecksTab::Erc
                    } else {
                        ChecksTab::Traceability
                    };
                    *show_checks_window = true;
                }
                if ui
                    .small_button("x")
                    .on_hover_text("Unlink this check")
                    .clicked()
                {
                    unlink_check = Some(check.clone());
                }
            }
        });
        if let Some(check) = unlink_check {
            if req.unlink_check(&check) {
                ui_state.status_message = Some(format!("Unlinked check {}", check.key()));
                response.plan_changed = true;
            }
        }

        let mut link_check: Option<CheckRef> = None;
        egui::CollapsingHeader::new("Link a check from catalog")
            .default_open(false)
            .show(ui, |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut ui_state.check_search)
                        .hint_text("Filter checks e.g. ERC-008 or Voltage Divider")
                        .desired_width(260.0),
                );
                let filter = ui_state.check_search.trim().to_ascii_lowercase();
                egui::ScrollArea::vertical()
                    .id_salt("requirement_check_picker")
                    .max_height(170.0)
                    .show(ui, |ui| {
                        for (kind, heading) in [
                            (CheckKind::ErcRule, "Electrical Rules (ERC)"),
                            (CheckKind::ValidationCase, "Known-Answer Validation"),
                        ] {
                            ui.label(RichText::new(heading).strong());
                            for descriptor in catalog
                                .descriptors()
                                .iter()
                                .filter(|d| d.reference.kind == kind)
                            {
                                if !filter.is_empty()
                                    && !descriptor
                                        .reference
                                        .id
                                        .to_ascii_lowercase()
                                        .contains(&filter)
                                    && !descriptor.title.to_ascii_lowercase().contains(&filter)
                                    && !descriptor
                                        .reference
                                        .key()
                                        .to_ascii_lowercase()
                                        .contains(&filter)
                                {
                                    continue;
                                }
                                ui.horizontal_wrapped(|ui| {
                                    if req.linked_checks.contains(&descriptor.reference) {
                                        ui.colored_label(
                                            check_status_color(
                                                traceability.status_of(&descriptor.reference),
                                            ),
                                            format!(
                                                "linked: {} {} [{}]",
                                                descriptor.reference.id,
                                                descriptor.title,
                                                traceability
                                                    .status_of(&descriptor.reference)
                                                    .label()
                                            ),
                                        );
                                    } else if ui
                                        .button(format!(
                                            "+ {} {}",
                                            descriptor.reference.id, descriptor.title
                                        ))
                                        .on_hover_text(&descriptor.description)
                                        .clicked()
                                    {
                                        link_check = Some(descriptor.reference.clone());
                                    }
                                });
                            }
                        }
                    });
            });
        if let Some(check) = link_check {
            if req.link_check(check.clone()) {
                ui_state.status_message = Some(format!("Linked check {}", check.key()));
                response.plan_changed = true;
            }
        }

        // Block diagram editor.
        ui.separator();
        ui.label(RichText::new("Block Diagram").strong());
        if req.block_diagram.is_empty() {
            ui.small("No blocks yet. Add blocks below, then connect them.");
        } else {
            egui::ScrollArea::horizontal().show(ui, |ui| {
                ui.monospace(req.block_diagram.render_ascii());
            });
        }

        ui.horizontal_wrapped(|ui| {
            ui.label("Block:");
            ui.add(
                egui::TextEdit::singleline(&mut ui_state.new_block_id)
                    .hint_text("id e.g. mcu")
                    .desired_width(90.0),
            );
            ui.add(
                egui::TextEdit::singleline(&mut ui_state.new_block_label)
                    .hint_text("label e.g. STM32 MCU")
                    .desired_width(150.0),
            );
            if ui.button("Add Block").clicked() {
                let id = ui_state.new_block_id.trim().to_string();
                let label = ui_state.new_block_label.trim().to_string();
                match req.block_diagram.add_block(id.clone(), label) {
                    Ok(()) => {
                        ui_state.new_block_id.clear();
                        ui_state.new_block_label.clear();
                        ui_state.status_message = Some(format!("Added block '{id}'"));
                        response.plan_changed = true;
                    }
                    Err(err) => {
                        ui_state.status_message = Some(format!("Add block failed: {err}"));
                    }
                }
            }
        });

        let block_choices: Vec<(String, String)> = req
            .block_diagram
            .blocks
            .iter()
            .map(|b| (b.id.clone(), b.label.clone()))
            .collect();
        if block_choices.is_empty() {
            ui.small("Add blocks before connecting them.");
        } else {
            ui.horizontal_wrapped(|ui| {
                egui::ComboBox::from_id_salt("diagram_conn_from")
                    .selected_text(if ui_state.new_conn_from.is_empty() {
                        "From..."
                    } else {
                        ui_state.new_conn_from.as_str()
                    })
                    .show_ui(ui, |ui| {
                        for (id, label) in &block_choices {
                            ui.selectable_value(
                                &mut ui_state.new_conn_from,
                                id.clone(),
                                format!("{label} ({id})"),
                            );
                        }
                    });
                ui.label("->");
                egui::ComboBox::from_id_salt("diagram_conn_to")
                    .selected_text(if ui_state.new_conn_to.is_empty() {
                        "To..."
                    } else {
                        ui_state.new_conn_to.as_str()
                    })
                    .show_ui(ui, |ui| {
                        for (id, label) in &block_choices {
                            ui.selectable_value(
                                &mut ui_state.new_conn_to,
                                id.clone(),
                                format!("{label} ({id})"),
                            );
                        }
                    });
                ui.add(
                    egui::TextEdit::singleline(&mut ui_state.new_conn_label)
                        .hint_text("signal")
                        .desired_width(100.0),
                );
                if ui.button("Connect").clicked() {
                    let from = ui_state.new_conn_from.clone();
                    let to = ui_state.new_conn_to.clone();
                    let label = ui_state.new_conn_label.clone();
                    if from.is_empty() || to.is_empty() {
                        ui_state.status_message =
                            Some("Connect failed: choose both source and target blocks".into());
                    } else {
                        match req.block_diagram.connect(from, to, Some(label)) {
                            Ok(()) => {
                                ui_state.new_conn_label.clear();
                                ui_state.status_message = Some("Added block connection".into());
                                response.plan_changed = true;
                            }
                            Err(err) => {
                                ui_state.status_message = Some(format!("Connect failed: {err}"));
                            }
                        }
                    }
                }
            });
        }

        if !req.block_diagram.blocks.is_empty() {
            let mut remove_block: Option<String> = None;
            ui.horizontal_wrapped(|ui| {
                for block in &req.block_diagram.blocks {
                    ui.label(format!("{} ({})", block.label, block.id));
                    if ui
                        .small_button("x")
                        .on_hover_text("Remove block and its connections")
                        .clicked()
                    {
                        remove_block = Some(block.id.clone());
                    }
                }
            });
            if let Some(id) = remove_block {
                req.block_diagram.remove_block(&id);
                ui_state.status_message = Some(format!("Removed block '{id}'"));
                response.plan_changed = true;
            }
        }
        if !req.block_diagram.connections.is_empty() {
            let mut remove_connection: Option<usize> = None;
            ui.horizontal_wrapped(|ui| {
                for (idx, conn) in req.block_diagram.connections.iter().enumerate() {
                    let label = conn
                        .label
                        .as_deref()
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or("signal");
                    ui.label(format!("{} -> {} ({label})", conn.from, conn.to));
                    if ui
                        .small_button("x")
                        .on_hover_text("Remove connection")
                        .clicked()
                    {
                        remove_connection = Some(idx);
                    }
                }
            });
            if let Some(idx) = remove_connection {
                if idx < req.block_diagram.connections.len() {
                    let removed = req.block_diagram.connections.remove(idx);
                    ui_state.status_message = Some(format!(
                        "Removed connection {} -> {}",
                        removed.from, removed.to
                    ));
                    response.plan_changed = true;
                }
            }
        }
    }
}
