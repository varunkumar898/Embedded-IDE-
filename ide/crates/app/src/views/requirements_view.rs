//! Requirements editor with acceptance limits, block diagram, traceability
//! links (stable component IDs and catalogued checks), and unlinked reports.

use crate::theme::MatteBlackTheme;
use crate::views::checks_view::{
    check_status_color, dangling_link_label, ChecksTab, ChecksViewState, SelectionRequest,
};
use core_project::{
    CheckKind, CheckRef, DesignComponent, Requirement, RequirementPlan, RequirementStatus,
    TraceabilityReport, TraceabilityState,
};
use egui::{RichText, Ui};
use std::path::Path;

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
            plan_path: "requirements.toml".into(),
            status_message: None,
        }
    }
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
    ) -> Option<SelectionRequest> {
        if !workspace.show_requirements_window {
            return None;
        }
        let mut open = workspace.show_requirements_window;
        let mut selection = None;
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
                            &mut selection,
                        );
                    });
                });
        }
        workspace.show_requirements_window = open;
        selection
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
        selection: &mut Option<SelectionRequest>,
    ) {
        let mut save_requested = false;
        let mut load_requested = false;
        ui.horizontal_wrapped(|ui| {
            ui.label("Plan:");
            ui.add(
                egui::TextEdit::singleline(&mut plan.title)
                    .hint_text("Requirements plan title")
                    .desired_width(170.0),
            );
            ui.separator();
            ui.label("TOML file:");
            ui.add(
                egui::TextEdit::singleline(&mut ui_state.plan_path)
                    .hint_text("requirements.toml")
                    .desired_width(210.0),
            );
            if ui.button("Save TOML").clicked() {
                save_requested = true;
            }
            if ui.button("Load TOML").clicked() {
                load_requested = true;
            }
        });
        if save_requested {
            let path = ui_state.plan_path.trim().to_string();
            if path.is_empty() {
                ui_state.status_message = Some("Save failed: enter a TOML file path".into());
            } else {
                match plan.save_to_path(Path::new(&path)) {
                    Ok(()) => {
                        ui_state.status_message = Some(format!("Saved requirements to {path}"));
                    }
                    Err(err) => {
                        ui_state.status_message = Some(format!("Save failed: {err}"));
                    }
                }
            }
        }
        if load_requested {
            let path = ui_state.plan_path.trim().to_string();
            if path.is_empty() {
                ui_state.status_message = Some("Load failed: enter a TOML file path".into());
            } else {
                match RequirementPlan::load_from_path(Path::new(&path)) {
                    Ok(loaded) => {
                        *plan = loaded;
                        ui_state.selected_requirement =
                            plan.requirements.first().map(|r| r.id.clone());
                        ui_state.status_message = Some(format!("Loaded requirements from {path}"));
                    }
                    Err(err) => {
                        ui_state.status_message = Some(format!("Load failed: {err}"));
                    }
                }
            }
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
                    selection,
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
        selection: &mut Option<SelectionRequest>,
    ) {
        ui.horizontal_wrapped(|ui| {
            ui.strong(format!("Requirement {}", req.id));
            ui.separator();
            ui.label("Status:");
            egui::ComboBox::from_id_salt("requirement_status_combo")
                .selected_text(req.status.label())
                .show_ui(ui, |ui| {
                    for status in RequirementStatus::ALL {
                        ui.selectable_value(&mut req.status, status, status.label());
                    }
                });
            ui.separator();
            ui.small("Check run status is tracked separately from requirement status.");
        });
        ui.horizontal(|ui| {
            ui.label("Description:");
            ui.add(egui::TextEdit::singleline(&mut req.description).desired_width(f32::INFINITY));
        });
        ui.horizontal(|ui| {
            ui.label("Limit:");
            ui.add(
                egui::TextEdit::singleline(&mut req.limit)
                    .hint_text("Measurable acceptance limit / criterion")
                    .desired_width(f32::INFINITY),
            );
        });

        // Linked components (stable IDs, labels resolved live from the design).
        ui.add_space(4.0);
        let mut unlink_component: Option<usize> = None;
        ui.horizontal_wrapped(|ui| {
            ui.small("Linked components:");
            if req.linked_components.is_empty() {
                ui.small("none");
            }
            for &component_id in &req.linked_components {
                match design.iter().find(|c| c.id == component_id) {
                    Some(comp) => {
                        if ui
                            .link(comp.label())
                            .on_hover_text("Select this component in the schematic view")
                            .clicked()
                        {
                            *selection = Some(SelectionRequest::Component { component_id });
                        }
                    }
                    None => {
                        ui.colored_label(
                            MatteBlackTheme::ERR_TEXT,
                            format!("missing component id {component_id}"),
                        );
                    }
                }
                if ui
                    .small_button("x")
                    .on_hover_text("Unlink this component")
                    .clicked()
                {
                    unlink_component = Some(component_id);
                }
            }
        });
        if let Some(component_id) = unlink_component {
            if req.unlink_component(component_id) {
                ui_state.status_message = Some(format!("Unlinked component id {component_id}"));
            }
        }

        let mut link_component: Option<usize> = None;
        egui::CollapsingHeader::new("Link a component")
            .default_open(false)
            .show(ui, |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut ui_state.component_search)
                        .hint_text("Filter components by refdes or kind")
                        .desired_width(240.0),
                );
                let filter = ui_state.component_search.trim().to_ascii_lowercase();
                egui::ScrollArea::vertical()
                    .id_salt("requirement_component_picker")
                    .max_height(110.0)
                    .show(ui, |ui| {
                        for comp in design {
                            if req.linked_components.contains(&comp.id) {
                                continue;
                            }
                            if !filter.is_empty()
                                && !comp.ref_des.to_ascii_lowercase().contains(&filter)
                                && !comp.kind_name.to_ascii_lowercase().contains(&filter)
                            {
                                continue;
                            }
                            if ui.button(format!("+ {}", comp.label())).clicked() {
                                link_component = Some(comp.id);
                            }
                        }
                    });
            });
        if let Some(component_id) = link_component {
            if req.link_component(component_id) {
                ui_state.status_message = Some(format!("Linked component id {component_id}"));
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
                }
            }
        }
    }
}
