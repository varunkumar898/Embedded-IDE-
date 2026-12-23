use super::*;

impl PcbView {
    /// Render Left Explorer Panel (Minimal Project Structure):
    /// 1. Project name
    /// 2. Schematic (sheets)
    /// 3. PCB (board + View Nets + Gerbers / Export)
    /// 4. Imported Components (custom/imported components + Browse Libraries)
    /// 5. KiCad Inspector (CLI status, board summary, project export, footprint import)
    pub(super) fn render_left_panel(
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
                            RichText::new("KiCad Libraries:")
                                .size(10.0)
                                .color(MatteBlackTheme::TEXT_DISABLED),
                        );
                        if ui.small_button("Refresh").clicked() {
                            state.unified_catalog =
                                core_pcb::unified_component::UnifiedComponentCatalog::build();
                        }
                        if ui
                            .small_button("APIs")
                            .on_hover_text("Octopart, Digi-Key & Mouser API Keys / Search")
                            .clicked()
                        {
                            state.show_sourcing_modal = true;
                        }
                    });
                    ui.add(
                        egui::TextEdit::singleline(&mut state.library_filter_text)
                            .hint_text("Search KiCad symbols & footprints (e.g. R_0603, STM32)...")
                            .desired_width(f32::INFINITY),
                    );
                    let lib_q = state.library_filter_text.trim().to_lowercase();
                    let mut grouped: std::collections::BTreeMap<
                        String,
                        Vec<&core_pcb::unified_component::UnifiedComponent>,
                    > = std::collections::BTreeMap::new();
                    let mut total_matched = 0usize;
                    for uc in &state.unified_catalog {
                        let matches = lib_q.is_empty()
                            || uc.name.to_lowercase().contains(&lib_q)
                            || uc.description.to_lowercase().contains(&lib_q)
                            || uc.default_footprint.to_lowercase().contains(&lib_q);
                        if !matches {
                            continue;
                        }
                        total_matched += 1;
                        let lib_group = uc
                            .name
                            .split(':')
                            .next()
                            .filter(|s| !s.is_empty() && uc.name.contains(':'))
                            .unwrap_or(&uc.category)
                            .to_string();
                        grouped.entry(lib_group).or_default().push(uc);
                        if total_matched >= 300 {
                            break;
                        }
                    }
                    ui.label(
                        RichText::new(format!(
                            "Showing {} matches across {} libraries ({} total)",
                            total_matched,
                            grouped.len(),
                            state.unified_catalog.len()
                        ))
                        .size(9.5)
                        .color(MatteBlackTheme::TEXT_DISABLED),
                    );
                    let auto_open = !lib_q.is_empty() && grouped.len() <= 8;
                    for (lib_name, items) in grouped {
                        egui::CollapsingHeader::new(
                            RichText::new(format!("{} ({})", lib_name, items.len()))
                                .size(10.5)
                                .color(MatteBlackTheme::TEXT_PRIMARY),
                        )
                        .id_salt(format!("kicad_lib_grp_{}", lib_name))
                        .default_open(auto_open)
                        .show(ui, |ui| {
                            for uc in items.into_iter().take(60) {
                                let is_uc_sel =
                                    state.selected_catalog_component.as_ref().map(|s| &s.id)
                                        == Some(&uc.id);
                                let short_name =
                                    uc.name.split(':').nth(1).unwrap_or(&uc.name);
                                let row = format!(
                                    "{} · {}p [{}]",
                                    short_name,
                                    uc.pin_count,
                                    uc.source.badge()
                                );
                                if ui
                                    .selectable_label(is_uc_sel, RichText::new(row).size(10.5))
                                    .on_hover_text(format!(
                                        "{}\nFootprint: {}",
                                        uc.description, uc.default_footprint
                                    ))
                                    .clicked()
                                {
                                    state.selected_catalog_component = Some(uc.clone());
                                    state.selected_footprint_id = None;
                                    state.right_panel_tab = RightPanelTab::Selection;
                                }
                            }
                        });
                    }
                }
            });

            ui.add_space(MatteBlackTheme::SPACE_4);

            // 5. KiCad Inspector (additive read/import surface)
            Self::render_kicad_inspector(ui, state, schematic_mut.as_deref());
        });
    }

    /// Render Supplier API Keys & Online Component Search (Octopart, Digi-Key, Mouser)
    pub(super) fn render_sourcing_modal(ui: &mut Ui, state: &mut PcbViewState) {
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
    pub(super) fn render_3d_import_modal(ui: &mut Ui, state: &mut PcbViewState) {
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

    pub(super) fn render_stackup_dialog(ui: &mut Ui, state: &mut PcbViewState) {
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
}
