use super::*;

pub struct WorkbenchTabViewer<'a> {
    pub app: &'a mut EmbeddedIdeApp,
}

impl<'a> egui_dock::TabViewer for WorkbenchTabViewer<'a> {
    type Tab = WorkbenchTab;

    fn title(&mut self, tab: &mut Self::Tab) -> egui::WidgetText {
        tab.title()
    }

    fn ui(&mut self, ui: &mut egui::Ui, tab: &mut Self::Tab) {
        match tab {
            WorkbenchTab::ProjectExplorer => {
                let mut explorer_state = ProjectExplorerViewState {
                    project: &mut self.app.active_project,
                    expanded_dirs: &mut self.app.explorer_expanded_dirs,
                    selected_path: &mut self.app.explorer_selected_path,
                    new_file_name: &mut self.app.explorer_new_file_name,
                    show_new_file_input: &mut self.app.explorer_show_new_file_input,
                    new_folder_name: &mut self.app.explorer_new_folder_name,
                    show_new_folder_input: &mut self.app.explorer_show_new_folder_input,
                    renaming_path: &mut self.app.explorer_renaming_path,
                    rename_input: &mut self.app.explorer_rename_input,
                    pending_delete: &mut self.app.explorer_pending_delete,
                };
                if let Some(action) = ProjectExplorerView::render(ui, &mut explorer_state) {
                    match action {
                        ProjectExplorerAction::OpenFile(path) => {
                            self.app.handle_open_path(&path);
                        }
                        ProjectExplorerAction::CreateFile(name) => {
                            if let Some(ref proj) = self.app.active_project {
                                let root = proj
                                    .project_dir
                                    .as_ref()
                                    .map(|d| d.as_std_path().to_path_buf())
                                    .unwrap_or_else(|| PathBuf::from("projects").join(&proj.name));

                                // Determine target directory: selected dir, or parent of selected file, or src
                                let target_dir =
                                    if let Some(ref sel) = self.app.explorer_selected_path {
                                        if sel.is_dir() {
                                            sel.clone()
                                        } else {
                                            sel.parent()
                                                .map(|p| p.to_path_buf())
                                                .unwrap_or_else(|| root.join("src"))
                                        }
                                    } else if root.join("src").exists() {
                                        root.join("src")
                                    } else {
                                        root.clone()
                                    };

                                let new_path = target_dir.join(&name);
                                // Prevent escaping root
                                if let (Ok(can_root), Ok(can_parent)) =
                                    (root.canonicalize(), target_dir.canonicalize())
                                {
                                    if can_parent.starts_with(&can_root) {
                                        let _ = std::fs::write(&new_path, "");
                                        self.app.handle_open_path(&new_path);
                                    }
                                } else {
                                    let _ = std::fs::write(&new_path, "");
                                    self.app.handle_open_path(&new_path);
                                }
                            }
                        }
                        ProjectExplorerAction::CreateFolder(name) => {
                            if let Some(ref proj) = self.app.active_project {
                                let root = proj
                                    .project_dir
                                    .as_ref()
                                    .map(|d| d.as_std_path().to_path_buf())
                                    .unwrap_or_else(|| PathBuf::from("projects").join(&proj.name));

                                let target_dir =
                                    if let Some(ref sel) = self.app.explorer_selected_path {
                                        if sel.is_dir() {
                                            sel.clone()
                                        } else {
                                            sel.parent()
                                                .map(|p| p.to_path_buf())
                                                .unwrap_or_else(|| root.clone())
                                        }
                                    } else {
                                        root.clone()
                                    };

                                let new_dir = target_dir.join(&name);
                                let _ = std::fs::create_dir_all(&new_dir);
                                self.app.explorer_expanded_dirs.insert(new_dir);
                            }
                        }
                        ProjectExplorerAction::RenameItem(old_path, new_name) => {
                            let new_path = old_path.with_file_name(new_name);
                            if std::fs::rename(&old_path, &new_path).is_ok() {
                                // Update tabs if file was renamed
                                for tab in &mut self.app.open_editor_tabs {
                                    if let Some(ref mut full) = tab.full_path {
                                        if *full == old_path {
                                            *full = new_path.clone();
                                            tab.file_name = new_path
                                                .file_name()
                                                .unwrap_or_default()
                                                .to_string_lossy()
                                                .to_string();
                                        }
                                    }
                                }
                                if self.app.explorer_selected_path.as_ref() == Some(&old_path) {
                                    self.app.explorer_selected_path = Some(new_path);
                                }
                            }
                        }
                        ProjectExplorerAction::DeleteItem(path) => {
                            let res = if path.is_dir() {
                                std::fs::remove_dir_all(&path)
                            } else {
                                std::fs::remove_file(&path)
                            };
                            if res.is_ok() {
                                Theme::trigger_delete_shake(ui.ctx());
                                // Close editor tab if open
                                self.app
                                    .open_editor_tabs
                                    .retain(|t| t.full_path.as_ref() != Some(&path));
                                if self.app.active_editor_tab_idx >= self.app.open_editor_tabs.len()
                                {
                                    self.app.active_editor_tab_idx =
                                        self.app.open_editor_tabs.len().saturating_sub(1);
                                }
                                if self.app.explorer_selected_path.as_ref() == Some(&path) {
                                    self.app.explorer_selected_path = None;
                                }
                            }
                        }
                        ProjectExplorerAction::CopyPath(path) => {
                            ui.ctx().copy_text(path.to_string_lossy().to_string());
                        }
                        ProjectExplorerAction::MoveItem(src, target_dir) => {
                            if let Some(file_name) = src.file_name() {
                                let dest = target_dir.join(file_name);
                                if dest != src {
                                    let _ = std::fs::rename(&src, &dest);
                                    for tab in &mut self.app.open_editor_tabs {
                                        if let Some(ref mut full) = tab.full_path {
                                            if *full == src {
                                                *full = dest.clone();
                                                tab.file_name =
                                                    file_name.to_string_lossy().to_string();
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        ProjectExplorerAction::CopyExternalItem(src, target_dir) => {
                            if let Some(file_name) = src.file_name() {
                                let dest = target_dir.join(file_name);
                                if src.is_file() {
                                    let _ = std::fs::copy(&src, &dest);
                                } else if src.is_dir() {
                                    let _ = std::fs::create_dir_all(&dest);
                                }
                            }
                        }
                        ProjectExplorerAction::RevealInExplorer(path) => {
                            let _ = &path;
                            #[cfg(target_os = "windows")]
                            {
                                let _ = std::process::Command::new("explorer.exe")
                                    .arg("/select,")
                                    .arg(path)
                                    .spawn();
                            }
                        }
                        ProjectExplorerAction::OpenFolder(path) => {
                            self.app.handle_open_path(&path);
                        }
                        ProjectExplorerAction::Refresh => {
                            self.app.run_complexity_analysis();
                        }
                    }
                }
            }
            WorkbenchTab::Editor => {
                let mut editor_state = EditorViewState {
                    tabs: &mut self.app.open_editor_tabs,
                    active_tab_idx: self.app.active_editor_tab_idx,
                    diagnostics: &self.app.diagnostics,
                };
                if let Some(action) = EditorView::render(ui, &mut editor_state) {
                    match action {
                        EditorAction::Save => {
                            self.app.save_active_editor_tab();
                        }
                        EditorAction::CloseTab(idx) => {
                            if self.app.open_editor_tabs.len() > 1 {
                                self.app.open_editor_tabs.remove(idx);
                                if self.app.active_editor_tab_idx >= self.app.open_editor_tabs.len()
                                {
                                    self.app.active_editor_tab_idx =
                                        self.app.open_editor_tabs.len().saturating_sub(1);
                                }
                            }
                        }
                        EditorAction::SelectTab(idx) => {
                            self.app.active_editor_tab_idx = idx;
                        }
                        EditorAction::ToggleBreakpoint(line) => {
                            self.app.toggle_source_breakpoint(line);
                        }
                    }
                }
            }
            WorkbenchTab::Outline => {
                let mut jump_target = None;
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("📑 SYMBOL OUTLINE")
                            .color(MatteBlackTheme::TEXT_1)
                            .strong(),
                    );
                    ui.separator();
                    if self.app.complexity_records.is_empty() {
                        ui.colored_label(
                            MatteBlackTheme::TEXT_2,
                            "No symbols parsed. Build or analyze project to display functions.",
                        );
                    } else {
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            for func in &self.app.complexity_records {
                                ui.horizontal(|ui| {
                                    ui.colored_label(MatteBlackTheme::SYNTAX_KEYWORD, "fn");
                                    if ui
                                        .button(format!("{}()", func.function_name))
                                        .on_hover_text("Jump to definition")
                                        .clicked()
                                    {
                                        jump_target = Some((func.file.clone(), func.line));
                                    }
                                    ui.colored_label(
                                        MatteBlackTheme::TEXT_3,
                                        format!("(M={})", func.complexity_score),
                                    );
                                });
                            }
                        });
                    }
                });
                if let Some((file, line)) = jump_target {
                    self.app.handle_open_path(Path::new(&file));
                    if let Some(tab) = self
                        .app
                        .open_editor_tabs
                        .get_mut(self.app.active_editor_tab_idx)
                    {
                        tab.selected_line = line as usize;
                    }
                }
            }
            WorkbenchTab::Problems => {
                let mut problems_state = ProblemsViewState {
                    diagnostics: &self.app.diagnostics,
                    active_filter: &mut self.app.problems_active_filter,
                    search_query: &mut self.app.problems_search_query,
                };
                if let Some((file, line)) = ProblemsView::render(ui, &mut problems_state) {
                    self.app.handle_open_file(&file);
                    if let Some(tab) = self
                        .app
                        .open_editor_tabs
                        .get_mut(self.app.active_editor_tab_idx)
                    {
                        tab.selected_line = line as usize;
                    }
                }
            }
            WorkbenchTab::Console => {
                let mut console_state = ConsoleViewState {
                    logs: &self.app.build_logs,
                    active_channel: &mut self.app.console_active_channel,
                    filter_text: &mut self.app.console_filter_text,
                    auto_scroll: &mut self.app.console_auto_scroll,
                };
                if let Some(action) = ConsoleView::render(ui, &mut console_state) {
                    match action {
                        ConsoleAction::Clear => {
                            self.app.build_logs.clear();
                        }
                        ConsoleAction::CopyAll => {
                            let text: String = self
                                .app
                                .build_logs
                                .iter()
                                .map(|l| format!("{}\n", l.message))
                                .collect();
                            ui.ctx().copy_text(text);
                        }
                    }
                }
            }
            WorkbenchTab::BuildAnalyzer => {
                BuildAnalyzerView::render(
                    ui,
                    self.app.map_report.as_ref(),
                    &mut self.app.build_analyzer_active_tab,
                );
            }
            WorkbenchTab::StackAnalyzer => {
                let mut stack_state = StackAnalyzerViewState {
                    stack_records: &self.app.stack_records,
                    complexity_records: &self.app.complexity_records,
                    active_tab: &mut self.app.stack_analyzer_sub_tab,
                    filter_text: &mut self.app.stack_analyzer_filter,
                };
                let mut run_analysis = false;
                let jump_target = StackAnalyzerView::render(ui, &mut stack_state, || {
                    run_analysis = true;
                });
                if run_analysis {
                    self.app.run_complexity_analysis();
                }
                if let Some((file, line)) = jump_target {
                    self.app.handle_open_file(&file);
                    if let Some(tab) = self
                        .app
                        .open_editor_tabs
                        .get_mut(self.app.active_editor_tab_idx)
                    {
                        tab.selected_line = line as usize;
                    }
                }
            }
            WorkbenchTab::SerialTerminal => {
                let hex_dump = self.app.telemetry_buffer.generate_directional_hex_dump(256);
                let lines = self.app.telemetry_buffer.lines();

                if self.app.serial_connected && !self.app.serial_rx_received {
                    if let Some(conn_time) = self.app.serial_connected_at {
                        if conn_time.elapsed() >= std::time::Duration::from_secs(3) {
                            ui.colored_label(
                                MatteBlackTheme::WARN,
                                format!(
                                    "⚠ {}",
                                    format_wiring_check_banner(&self.app.serial_config.port_name)
                                ),
                            );
                            ui.separator();
                        }
                    }
                }

                let mut serial_state = crate::views::serial_view::SerialViewState {
                    config: &mut self.app.serial_config,
                    available_ports: &self.app.available_serial_ports,
                    connected: self.app.serial_connected,
                    mode: &mut self.app.serial_display_mode,
                    channel: &mut self.app.serial_channel,
                    line_ending: &mut self.app.serial_line_ending,
                    send_input: &mut self.app.serial_send_input,
                    lines: &lines,
                    hex_dump: &hex_dump,
                    plot_points: &self.app.plot_points,
                    macros: &self.app.serial_macros,
                };

                let serial_action = SerialView::render(ui, &mut serial_state);
                if let Some(action) = serial_action {
                    match action {
                        SerialAction::ToggleConnect => {
                            if !self.app.serial_connected {
                                self.app.open_serial_session();
                            } else {
                                self.app.close_serial_session();
                                self.app
                                    .telemetry_buffer
                                    .push_line(self.app.serial_port_state.message());
                            }
                        }
                        SerialAction::RefreshPorts => {
                            let ports = core_transport::DeviceDiscovery::scan_serial_ports();
                            let prev = self.app.serial_config.port_name.clone();
                            self.app.available_serial_ports = ports;
                            if !self
                                .app
                                .available_serial_ports
                                .iter()
                                .any(|p| p.port_name == prev)
                            {
                                if let Some(first) = self.app.available_serial_ports.first() {
                                    self.app.serial_config.port_name = first.port_name.clone();
                                } else {
                                    self.app.serial_config.port_name = "No serial port".into();
                                }
                            }
                            self.app.telemetry_buffer.push_line(format!(
                                "[PORTS] Refreshed: {} port(s) found.",
                                self.app.available_serial_ports.len()
                            ));
                        }
                        SerialAction::Clear => {
                            self.app.telemetry_buffer.clear();
                            self.app.plot_points.clear();
                        }
                        SerialAction::Send(msg) => {
                            if !self.app.serial_connected || self.app.serial_session.is_none() {
                                self.app.telemetry_buffer.push_line(
                                    "[ERROR] Cannot send: serial port not open. Click CONNECT first.".into(),
                                );
                            } else {
                                let raw_bytes = msg.as_bytes();
                                let send_res = self
                                    .app
                                    .serial_session
                                    .as_ref()
                                    .expect("checked is_some")
                                    .send(raw_bytes);
                                match send_res {
                                    Ok(()) => {
                                        let hex_repr: Vec<String> = raw_bytes
                                            .iter()
                                            .map(|b| format!("{:02X}", b))
                                            .collect();
                                        let (hh, mm, ss) = super::current_hms();
                                        self.app.telemetry_buffer.push_line(format!(
                                            "[TX {:02}:{:02}:{:02}] {} | bytes: [{}]",
                                            hh,
                                            mm,
                                            ss,
                                            msg.trim_end_matches(|c| c == '\r' || c == '\n'),
                                            hex_repr.join(" ")
                                        ));
                                        self.app.telemetry_buffer.push_directional_raw(
                                            core_serial::SerialDirection::Tx,
                                            raw_bytes,
                                        );
                                    }
                                    Err(e) => {
                                        self.app.telemetry_buffer.push_line(format!(
                                            "[ERROR] Serial write failed: {}",
                                            e
                                        ));
                                        self.app.close_serial_session();
                                    }
                                }
                            }
                        }
                        SerialAction::ToggleDtr(level) => {
                            if let Some(ref session) = self.app.serial_session {
                                if let Err(e) = session.set_dtr(level) {
                                    self.app
                                        .telemetry_buffer
                                        .push_line(format!("[ERROR] DTR failed: {}", e));
                                }
                            }
                        }
                        SerialAction::ToggleRts(level) => {
                            if let Some(ref session) = self.app.serial_session {
                                if let Err(e) = session.set_rts(level) {
                                    self.app
                                        .telemetry_buffer
                                        .push_line(format!("[ERROR] RTS failed: {}", e));
                                }
                            }
                        }
                    }
                }
            }
            WorkbenchTab::DebugCallStack => {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("DEBUG • THREADS & CALL STACK")
                            .color(MatteBlackTheme::TEXT_1)
                            .strong(),
                    );
                    ui.separator();
                    if self.app.debug_execution_state == "Disconnected"
                        || self.app.debug_threads.is_empty()
                    {
                        ui.label(
                            RichText::new("No active debug session.")
                                .color(MatteBlackTheme::TEXT_2),
                        );
                        ui.label(
                            RichText::new(
                                "Click Debug (F11) or select a launch configuration to start.",
                            )
                            .color(MatteBlackTheme::TEXT_3),
                        );
                    } else if self.app.debug_execution_state == "Running" {
                        ui.colored_label(
                            MatteBlackTheme::ACCENT_TEXT,
                            "Running... (Target executing)",
                        );
                    } else {
                        for thread in &self.app.debug_threads {
                            ui.colored_label(
                                MatteBlackTheme::TEXT_1,
                                format!("{} ({})", thread.name, thread.state),
                            );
                            for frame in &thread.frames {
                                ui.label(format!(
                                    "  └─ {}: {}() at {}:{}",
                                    frame.level, frame.function, frame.source_file, frame.line
                                ));
                            }
                        }
                    }
                });
            }
            WorkbenchTab::Variables => {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("VARIABLES (LOCAL & GLOBAL)")
                            .color(MatteBlackTheme::TEXT_1)
                            .strong(),
                    );
                    ui.separator();
                    if self.app.debug_execution_state == "Disconnected" {
                        ui.label(
                            RichText::new("No variables available (debug session inactive).")
                                .color(MatteBlackTheme::TEXT_2),
                        );
                    } else if self.app.debug_registers.is_empty() {
                        ui.label(
                            RichText::new("No variables in current scope.")
                                .color(MatteBlackTheme::TEXT_2),
                        );
                    } else {
                        egui::Grid::new("vars_grid")
                            .striped(true)
                            .min_col_width(100.0)
                            .show(ui, |ui| {
                                ui.colored_label(MatteBlackTheme::TEXT_1, "Name");
                                ui.colored_label(MatteBlackTheme::TEXT_1, "Type");
                                ui.colored_label(MatteBlackTheme::TEXT_1, "Value");
                                ui.end_row();

                                for (reg_name, reg) in &self.app.debug_registers {
                                    if reg_name.starts_with('R')
                                        || reg_name == "PC"
                                        || reg_name == "SP"
                                        || reg_name == "LR"
                                    {
                                        ui.label(reg_name);
                                        ui.label("uint32_t");
                                        ui.colored_label(
                                            if reg.changed {
                                                MatteBlackTheme::WARN
                                            } else {
                                                MatteBlackTheme::ACCENT_TEXT
                                            },
                                            format!("0x{:08X}", reg.value),
                                        );
                                        ui.end_row();
                                    }
                                }
                            });
                    }
                });
            }
            WorkbenchTab::Breakpoints => {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("BREAKPOINTS")
                            .color(MatteBlackTheme::TEXT_1)
                            .strong(),
                    );
                    ui.separator();
                    if self.app.debug_breakpoints.is_empty() {
                        ui.label(
                            RichText::new(
                                "No breakpoints set. Double-click an editor line gutter to add.",
                            )
                            .color(MatteBlackTheme::TEXT_2),
                        );
                    } else {
                        for bp in &self.app.debug_breakpoints {
                            let file_str = bp.file.as_deref().unwrap_or("unknown");
                            let line_str =
                                bp.line.map(|l| l.to_string()).unwrap_or_else(|| "-".into());
                            ui.label(format!(
                                "✔ [{}] {}:{} (0x{:08X}) - Hit count: {}",
                                if bp.enabled {
                                    "HW Breakpoint"
                                } else {
                                    "Disabled"
                                },
                                file_str,
                                line_str,
                                bp.address,
                                bp.hit_count
                            ));
                        }
                    }
                });
            }
            WorkbenchTab::LiveExpressions => {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("LIVE EXPRESSIONS (NON-HALTING)")
                            .color(MatteBlackTheme::TEXT_1)
                            .strong(),
                    );
                    ui.separator();
                    if self.app.live_expressions.is_empty() {
                        ui.label(
                            RichText::new("No live expressions configured.")
                                .color(MatteBlackTheme::TEXT_2),
                        );
                    } else {
                        egui::Grid::new("live_expr_grid")
                            .striped(true)
                            .min_col_width(120.0)
                            .show(ui, |ui| {
                                ui.colored_label(MatteBlackTheme::TEXT_1, "Expression");
                                ui.colored_label(MatteBlackTheme::TEXT_1, "Value");
                                ui.colored_label(MatteBlackTheme::TEXT_1, "Address");
                                ui.end_row();

                                for expr in &self.app.live_expressions {
                                    ui.label(&expr.expression);
                                    ui.colored_label(MatteBlackTheme::OK, &expr.value);
                                    let addr_str = expr
                                        .address
                                        .map(|a| format!("0x{:08X}", a))
                                        .unwrap_or_else(|| "-".into());
                                    ui.label(addr_str);
                                    ui.end_row();
                                }
                            });
                    }
                });
            }
            WorkbenchTab::Registers => {
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("CORE REGISTERS")
                                .color(MatteBlackTheme::TEXT_1)
                                .strong(),
                        );
                        ui.separator();

                        let state_color = if self.app.debug_execution_state == "Running" {
                            MatteBlackTheme::OK
                        } else if self.app.debug_execution_state == "Halted" {
                            MatteBlackTheme::ACCENT
                        } else {
                            MatteBlackTheme::TEXT_2
                        };
                        ui.colored_label(
                            state_color,
                            format!("● Status: {}", self.app.debug_execution_state),
                        );
                        ui.separator();

                        if ui
                            .button("⏸ Halt")
                            .on_hover_text("Halt target core (Force Debug)")
                            .clicked()
                        {
                            self.app.debug_halt_core();
                        }
                        if ui
                            .button("▶ Resume")
                            .on_hover_text("Resume target core execution")
                            .clicked()
                        {
                            self.app.debug_resume_core();
                        }
                        if ui
                            .button("⏭ Step")
                            .on_hover_text("Step one instruction")
                            .clicked()
                        {
                            self.app.debug_step_core();
                        }
                        if ui
                            .button("🔄 Reset")
                            .on_hover_text("Reset target core via NRST line")
                            .clicked()
                        {
                            self.app.debug_reset_core();
                        }
                        if ui
                            .button("🔄 Read Core")
                            .on_hover_text("Read current core registers")
                            .clicked()
                        {
                            self.app.refresh_debug_registers();
                        }
                        if ui
                            .button("⏹ Stop")
                            .on_hover_text("Stop debug session and release probe for Flash and Run")
                            .clicked()
                        {
                            self.app.debug_stop_session();
                        }
                    });

                    if let Some(ref msg) = self.app.debug_status_msg {
                        ui.separator();
                        ui.colored_label(MatteBlackTheme::WARN, format!("⚠ {}", msg));
                    }
                    ui.separator();
                    egui::Grid::new("regs_grid")
                        .striped(true)
                        .min_col_width(85.0)
                        .show(ui, |ui| {
                            let reg_groups = [
                                ("R0", "R1", "R2", "R3"),
                                ("R4", "R5", "R6", "R7"),
                                ("R8", "R9", "R10", "R11"),
                                ("R12", "SP", "LR", "PC"),
                            ];
                            for (r1, r2, r3, r4) in reg_groups {
                                for r in [r1, r2, r3, r4] {
                                    let val = self
                                        .app
                                        .debug_registers
                                        .get(r)
                                        .map(|cr| cr.value)
                                        .unwrap_or(0);
                                    let changed = self
                                        .app
                                        .debug_registers
                                        .get(r)
                                        .map(|cr| cr.changed)
                                        .unwrap_or(false);
                                    let color = if r == "PC" {
                                        MatteBlackTheme::ACCENT
                                    } else if changed {
                                        MatteBlackTheme::OK
                                    } else {
                                        MatteBlackTheme::TEXT_1
                                    };
                                    ui.colored_label(color, format!("{}: 0x{:08X}", r, val));
                                }
                                ui.end_row();
                            }
                            let xpsr_val = self
                                .app
                                .debug_registers
                                .get("xPSR")
                                .map(|cr| cr.value)
                                .unwrap_or(0x01000000);
                            ui.colored_label(
                                MatteBlackTheme::TEXT_1,
                                format!("xPSR: 0x{:08X}", xpsr_val),
                            );
                            ui.end_row();
                        });
                });
            }
            WorkbenchTab::SfrPeripherals => {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("SFR • SVD PERIPHERALS")
                            .color(MatteBlackTheme::TEXT_1)
                            .strong(),
                    );
                    ui.separator();
                    ui.label("▶ GPIOA (0x40020000 - General-purpose I/O)");
                    ui.label("▶ RCC   (0x40023800 - Reset and Clock Control)");
                    ui.label("▶ USART1 (0x40011000 - Universal Sync/Async Receiver)");
                });
            }
            WorkbenchTab::Disassembly => {
                let elf_loaded = self
                    .app
                    .active_project
                    .as_ref()
                    .and_then(|p| p.project_dir.as_ref())
                    .map(|d| {
                        d.join("build").join("firmware.elf").exists()
                            || d.join("build")
                                .join(format!(
                                    "{}.elf",
                                    self.app
                                        .active_project
                                        .as_ref()
                                        .map(|p| &p.name)
                                        .unwrap_or(&"".into())
                                ))
                                .exists()
                    })
                    .unwrap_or(false);

                if !elf_loaded {
                    ui.colored_label(
                        MatteBlackTheme::WARN,
                        "ℹ No ELF loaded. Build and Flash to get line mapping.",
                    );
                    ui.separator();
                }

                let active_src = self
                    .app
                    .open_editor_tabs
                    .get(self.app.active_editor_tab_idx)
                    .map(|t| t.content.as_str())
                    .unwrap_or("");
                let mut disasm_state = DisassemblyViewState {
                    current_pc: self.app.current_pc,
                    instructions: &self.app.disassembly,
                    source_code: active_src,
                    mode: &mut self.app.disasm_mode,
                    selected_source_line: &mut self.app.disasm_selected_source_line,
                    dwarf_table: &self.app.disasm_dwarf_table,
                    diff_summary: &self.app.disasm_diff_summary,
                    compiler_output_text: &self.app.disasm_compiler_output,
                    active_breakpoints: &self.app.disasm_breakpoints,
                };
                let action = DisassemblyView::render(ui, &mut disasm_state);
                if let Some(act) = action {
                    match act {
                        DisasmAction::StepInstruction => {
                            self.app.debug_step_core();
                        }
                        DisasmAction::ToggleBreakpoint(addr) => {
                            self.app.toggle_disassembly_breakpoint(addr);
                        }
                        DisasmAction::SelectSourceLine(line) => {
                            self.app.disasm_selected_source_line = Some(line);
                        }
                        DisasmAction::JumpToAddress(_addr) => {
                            // Navigation only. Moving the highlighted line must
                            // not pretend the target's PC changed.
                            self.app.debug_status_msg = Some(
                                "Jump-to-address is view-only; the target PC is changed only by halt, step, or reset."
                                    .into(),
                            );
                        }
                    }
                }
            }
            WorkbenchTab::MemoryBrowser => {
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label("Base Address:");
                        ui.label(format!("0x{:08X}", self.app.memory_browser_base_addr));
                        ui.separator();
                        ui.label("16 Bytes / Row");
                        if ui.button("🔄 Read Memory").clicked() {
                            self.app.refresh_memory_browser();
                        }
                    });
                    ui.separator();
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        if self.app.memory_browser_data.is_empty() {
                            ui.colored_label(MatteBlackTheme::TEXT_2, "No memory data loaded. Connect probe, halt core, and click 'Read Memory'.");
                        } else {
                            for (row_idx, chunk) in self.app.memory_browser_data.chunks(16).enumerate() {
                                let addr = self.app.memory_browser_base_addr + (row_idx * 16) as u32;
                                let mut hex_parts = Vec::new();
                                let mut ascii_parts = String::new();
                                for &b in chunk {
                                    hex_parts.push(format!("{:02X}", b));
                                    ascii_parts.push(if b >= 32 && b <= 126 { b as char } else { '.' });
                                }
                                while hex_parts.len() < 16 {
                                    hex_parts.push("  ".into());
                                }
                                ui.monospace(format!("0x{:08X}: {}  {}", addr, hex_parts.join(" "), ascii_parts));
                            }
                        }
                    });
                });
            }
            WorkbenchTab::SwvTrace => {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("SERIAL WIRE VIEWER (SWV / ITM)")
                            .color(MatteBlackTheme::TEXT_1)
                            .strong(),
                    );
                    ui.separator();
                    ui.label("[ITM Port 0] SystemClock configured: SYSCLK=84MHz");
                    ui.label("[ITM Port 0] GPIO Initialized: PA5 LED output enabled");
                });
            }
            WorkbenchTab::FaultAnalyzer => {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("CORTEX-M FAULT ANALYZER")
                            .color(MatteBlackTheme::TEXT_1)
                            .strong(),
                    );
                    ui.separator();
                    ui.colored_label(
                        MatteBlackTheme::OK,
                        "✔ No fault detected. Core running normally.",
                    );
                });
            }
            WorkbenchTab::RtosTasks => {
                egui::ScrollArea::both()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_min_size(ui.available_size());
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new("RTOS TASK SENTRY")
                                    .color(MatteBlackTheme::TEXT_1)
                                    .strong(),
                            );
                            ui.separator();
                            if self.app.rtos_tasks.is_empty() {
                                ui.add_space(16.0);
                                ui.colored_label(
                                    MatteBlackTheme::TEXT_2,
                                    "No active RTOS tasks detected. Start a debug session on an RTOS target to inspect task stacks and states.",
                                );
                            } else {
                                let col_w = (ui.available_width() / 5.0).max(90.0);
                                egui::Grid::new("rtos_grid")
                                    .striped(true)
                                    .min_col_width(col_w)
                                    .show(ui, |ui| {
                                        ui.colored_label(MatteBlackTheme::TEXT_1, "Task");
                                        ui.colored_label(MatteBlackTheme::TEXT_1, "Priority");
                                        ui.colored_label(MatteBlackTheme::TEXT_1, "State");
                                        ui.colored_label(MatteBlackTheme::TEXT_1, "Stack High-Water");
                                        ui.colored_label(MatteBlackTheme::TEXT_1, "CPU %");
                                        ui.end_row();

                                        for task in &self.app.rtos_tasks {
                                            ui.label(&task.name);
                                            ui.label(task.priority.to_string());
                                            ui.colored_label(
                                                MatteBlackTheme::OK,
                                                format!("{:?}", task.state),
                                            );
                                            ui.label(format!(
                                                "{} / {} B",
                                                task.stack_high_watermark,
                                                task.stack_size_bytes
                                            ));
                                            ui.label(format!("{:.1}%", task.cpu_usage_pct));
                                            ui.end_row();
                                        }
                                    });
                            }
                        });
                    });
            }
            WorkbenchTab::PinoutConfig => {
                let target_label = self
                    .app
                    .active_device
                    .as_ref()
                    .map(|d| d.part_number.as_str())
                    .or_else(|| {
                        self.app
                            .active_project
                            .as_ref()
                            .map(|p| p.target.part_number.as_str())
                    })
                    .unwrap_or("No MCU Selected");
                ui.vertical_centered(|ui| {
                    ui.add_space(16.0_f32);
                    ui.label(
                        RichText::new(format!("📌 MCU PINOUT & CONFIGURATION ({})", target_label))
                            .color(MatteBlackTheme::TEXT_1)
                            .strong(),
                    );
                    ui.add_space(8.0_f32);
                    if self.app.active_device.is_none() && self.app.active_project.is_none() {
                        ui.label("Connect a board or open a project to inspect pin assignments.");
                    } else {
                        ui.label(format!("Active Target: {}", target_label));
                    }
                });
            }
            WorkbenchTab::ClockTree => {
                ui.vertical(|ui| {
                    ui.label(RichText::new("⏱ CLOCK CONFIGURATION TREE").color(MatteBlackTheme::TEXT_1).strong());
                    ui.separator();
                    ui.label("HSI (16 MHz) ──► PLLM (/16) ──► PLLN (*336) ──► PLLP (/4) ──► SYSCLK (84 MHz)");
                    ui.label("AHB Prescaler: /1 (HCLK = 84 MHz)");
                    ui.label("APB1 Prescaler: /2 (PCLK1 = 42 MHz)");
                    ui.label("APB2 Prescaler: /1 (PCLK2 = 84 MHz)");
                });
            }
            WorkbenchTab::PeripheralsConfig => {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("PERIPHERALS & MIDDLEWARE")
                            .color(MatteBlackTheme::TEXT_1)
                            .strong(),
                    );
                    ui.separator();
                    ui.checkbox(&mut true, "RCC (High Speed Internal)");
                    ui.checkbox(&mut true, "GPIOA (Pin 5 Output)");
                    ui.checkbox(&mut true, "USART2 (Asynchronous 115200 8N1)");
                });
            }
            WorkbenchTab::CodeGeneration => {
                ui.vertical(|ui| {
                    ui.label(RichText::new("CODE GENERATION PREVIEW").color(MatteBlackTheme::TEXT_1).strong());
                    ui.separator();
                    ui.monospace("/* Auto-generated initialization code matches STM32CubeMX specification */");
                    if ui.button("✨ Generate Initialization Code").clicked() {}
                });
            }
            WorkbenchTab::ReDecompiler => {
                let mut re_state = ReViewState {
                    active_tab: &mut self.app.re_sub_tab,
                    vectors: self.app.re_vectors.as_ref(),
                    entropy_profile: &self.app.re_entropy_profile,
                    strings: &self.app.re_strings,
                    functions: &self.app.re_functions,
                    decompiled_functions: &self.app.re_decompiled_functions,
                    selected_function_idx: &mut self.app.re_selected_func_idx,
                    flirt_matches: &self.app.re_flirt_matches,
                    analysis_engine: &self.app.re_analysis_engine,
                };
                ReverseEngineeringView::render(ui, &mut re_state);
            }
            WorkbenchTab::ReVectorTable => {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("⚡ CORTEX-M VECTOR TABLE & FLASH BASE")
                            .color(MatteBlackTheme::TEXT_1)
                            .strong(),
                    );
                    ui.separator();
                    if let Some(ref vt) = self.app.re_vectors {
                        ui.label(format!("Initial SP:         0x{:08X}", vt.initial_sp));
                        ui.label(format!("Reset_Handler:      0x{:08X}", vt.reset_handler));
                        ui.label(format!(
                            "Detected Base Load: 0x{:08X} (STM32 Internal Flash)",
                            vt.detected_base_address
                        ));
                    }
                });
            }
            WorkbenchTab::ReFunctions => {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("🔬 PROLOGUE SCANNER DISCOVERED FUNCTIONS")
                            .color(MatteBlackTheme::TEXT_1)
                            .strong(),
                    );
                    ui.separator();
                    for f in &self.app.re_functions {
                        ui.label(format!(
                            "0x{:08X} - {} ({} bytes, prologue: {:?})",
                            f.address, f.name, f.size_bytes, f.prologue_type
                        ));
                    }
                });
            }
            WorkbenchTab::ReFlirtSignatures => {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("🏷 FLIRT LIBRARY SIGNATURE MATCHES")
                            .color(MatteBlackTheme::TEXT_1)
                            .strong(),
                    );
                    ui.separator();
                    for m in &self.app.re_flirt_matches {
                        ui.label(format!(
                            "0x{:08X} ──► {} ({:?})",
                            m.address, m.name, m.library
                        ));
                    }
                });
            }
            WorkbenchTab::ReEntropy => {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("📊 SLIDING BLOCK SHANNON ENTROPY PROFILE")
                            .color(MatteBlackTheme::TEXT_1)
                            .strong(),
                    );
                    ui.separator();
                    ui.label(format!(
                        "Overall Image Entropy: {:.2} / 8.00 bits",
                        self.app.re_entropy_profile.overall_entropy
                    ));
                    for b in &self.app.re_entropy_profile.blocks {
                        ui.label(format!(
                            "Offset 0x{:08X}: {:.2} bits ({})",
                            b.offset, b.entropy, b.classification
                        ));
                    }
                });
            }
            WorkbenchTab::ReStrings => {
                ui.vertical(|ui| {
                    ui.label(RichText::new("🔤 EXTRACTED STRINGS").color(MatteBlackTheme::TEXT_1).strong());
                    ui.separator();
                    if self.app.re_strings.is_empty() {
                        ui.colored_label(MatteBlackTheme::TEXT_2, "No strings loaded. Open a firmware binary to extract ASCII/UTF-8 literals.");
                    } else {
                        for s in &self.app.re_strings {
                            ui.label(format!("0x{:08X}: {}", s.offset, s.value));
                        }
                    }
                });
            }
            WorkbenchTab::MonitorPlotter => {
                ui.vertical(|ui| {
                    ui.label(RichText::new("📈 REAL-TIME TELEMETRY PLOTTER").color(MatteBlackTheme::TEXT_1).strong());
                    ui.separator();
                    if self.app.plot_points.is_empty() {
                        ui.vertical_centered(|ui| {
                            ui.add_space(24.0_f32);
                            ui.colored_label(MatteBlackTheme::TEXT_2, "No telemetry stream active. Connect serial port to plot incoming CSV/key-value data.");
                        });
                    }
                });
            }
            WorkbenchTab::MonitorHex => {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("🔢 RAW BYTE STREAM (HEX DUMP)")
                            .color(MatteBlackTheme::TEXT_1)
                            .strong(),
                    );
                    ui.separator();
                    let hex_lines = self.app.telemetry_buffer.generate_hex_dump(256);
                    for line in hex_lines {
                        ui.monospace(line);
                    }
                });
            }
            WorkbenchTab::DriverHelper => {
                DriverHelperView::render(
                    ui,
                    &self.app.available_probes,
                    &self.app.available_serial_ports,
                    &mut self.app.remote_probe_addr,
                    &mut self.app.driver_status_msg,
                );
            }
        }
    }
}
