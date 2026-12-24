use super::*;

impl eframe::App for EmbeddedIdeApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        if Theme::is_glass_active() {
            [0.04, 0.04, 0.05, 0.72]
        } else {
            Theme::window_bg().to_normalized_gamma_f32()
        }
    }

    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.frame_counter += 1;
        Theme::paint_glass_backdrop(ctx);

        // Drain asynchronous startup detection results without blocking UI
        let mut startup_disconnected = false;
        let mut received_startup_msg = false;
        if let Some(ref rx) = self.startup_detect_rx {
            loop {
                match rx.try_recv() {
                    Ok(msg) => {
                        received_startup_msg = true;
                        match msg {
                            StartupDetectMsg::Ngspice(st) => {
                                self.simulation_view_state.ngspice_status = st;
                            }
                            StartupDetectMsg::KiCad(st) => {
                                self.pcb_view_state.kicad_status = st;
                            }
                            StartupDetectMsg::LocalGcc(ver) => {
                                self.local_gcc_version = ver;
                            }
                            StartupDetectMsg::Toolchains(list) => {
                                self.tools_list = list;
                            }
                            StartupDetectMsg::RustTargets(list) => {
                                self.rust_targets_list = list;
                            }
                            StartupDetectMsg::Ghidra(detected) => {
                                self.re_analysis_engine = if detected {
                                    "Ghidra analyzeHeadless Bridge (Detected)".to_string()
                                } else {
                                    "Ghidra Bridge (Native Fast Fallback Engine)".to_string()
                                };
                            }
                            StartupDetectMsg::Devices {
                                serial_ports,
                                probes,
                                serial_bridges,
                            } => {
                                self.available_serial_ports = serial_ports;
                                self.available_probes = probes;
                                self.detected_serial_bridges = serial_bridges;
                                if let Some(p) = self.available_serial_ports.first() {
                                    self.flash_selected_port = p.port_name.clone();
                                    self.serial_config.port_name = p.port_name.clone();
                                }
                                if let Some(p) = self.available_probes.first() {
                                    self.flash_selected_probe = p.description.clone();
                                }
                            }
                            StartupDetectMsg::BuildServer(st) => {
                                self.build_server_detector.force_check(|| st);
                            }
                        }
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        startup_disconnected = true;
                        break;
                    }
                }
            }
        }
        if startup_disconnected {
            self.startup_detect_rx = None;
        }
        if received_startup_msg {
            ctx.request_repaint();
        }

        if self.screenshot_request.is_some() {
            ctx.request_repaint();
            eprintln!("[DEBUG_SHOT] frame: {}", self.frame_counter);
        }

        // Handle screenshot capture request
        let mut screenshot_saved = false;
        ctx.input(|i| {
            for event in &i.raw.events {
                if let egui::Event::Screenshot { image, .. } = event {
                    if let Some(ref path_str) = self.screenshot_request {
                        let path = std::path::Path::new(path_str);
                        if let Some(parent) = path.parent() {
                            let _ = std::fs::create_dir_all(parent);
                        }
                        let _ = image::save_buffer(
                            path,
                            image.as_raw(),
                            image.width() as u32,
                            image.height() as u32,
                            image::ColorType::Rgba8,
                        );
                        eprintln!("Saved screenshot to {}", path_str);
                        screenshot_saved = true;
                    }
                }
            }
        });
        if screenshot_saved {
            // Stop the capture loop and let eframe return normally. Calling
            // std::process::exit here can deadlock on background threads.
            self.screenshot_request = None;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }

        if let Some(ref fw) = self.wizard_focus_target {
            let card_id = egui::Id::new(format!("fw_card_{}", fw));
            ctx.memory_mut(|m| m.request_focus(card_id));
        }

        if self.screenshot_request.is_some() && self.frame_counter == 2 {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
        }

        // License & Terms Acceptance Gate:
        // Blocks ALL workbench rendering and background processing until explicitly accepted.
        if !self.is_license_accepted {
            egui::CentralPanel::default()
                .frame(
                    egui::Frame::NONE
                        .fill(Theme::window_bg())
                        .inner_margin(16.0),
                )
                .show(ctx, |ui| {
                    let action = crate::views::license_view::LicenseView::render(
                        ui,
                        &mut self.license_dialog_state,
                    );
                    match action {
                        crate::views::license_view::LicenseActionResult::Accepted => {
                            if let Err(e) = crate::license::save_app_acceptance() {
                                eprintln!("Error saving acceptance record: {}", e);
                            }
                            self.is_license_accepted = true;
                            self.initialize_workbench_subsystems();
                        }
                        crate::views::license_view::LicenseActionResult::Declined => {
                            eprintln!("License declined by user. Exiting application.");
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            std::process::exit(0);
                        }
                        _ => {}
                    }
                });
            return;
        }

        // Periodic hardware probe & target refresh (IDE mode only, 15s interval)
        if self.active_workspace_mode == core_project::WorkspaceMode::Ide {
            let poll_due = self
                .last_hardware_poll
                .map(|t| t.elapsed() >= std::time::Duration::from_secs(15))
                .unwrap_or(false);
            if poll_due {
                self.last_hardware_poll = Some(std::time::Instant::now());
                self.available_probes = core_transport::DeviceDiscovery::scan_probes();
                self.available_serial_ports = core_transport::DeviceDiscovery::scan_serial_ports();
                self.detected_serial_bridges = core_serial::bridge::scan_serial_bridge_devices();
                self.update_target_from_probe();
            } else if self.last_hardware_poll.is_none() {
                self.last_hardware_poll = Some(std::time::Instant::now());
            }
        }

        // Drain incoming RX bytes and disconnect notifications from active serial session
        let had_serial_events = self.poll_serial_session();
        if had_serial_events {
            ctx.request_repaint();
        } else if self.serial_connected {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }

        // Drain asynchronous build output line by line into console logs
        if let Some(ref rx) = self.active_build_rx {
            while let Ok(entry) = rx.try_recv() {
                self.build_logs.push(entry);
            }
        }

        // Check if asynchronous build has finished
        if let Some(ref rx) = self.active_build_finish_rx {
            if let Ok(res_result) = rx.try_recv() {
                self.is_building = false;
                self.active_build_rx = None;
                self.active_build_finish_rx = None;
                self.active_build_cancel = None;
                self.build_start_time = None;

                match res_result {
                    Ok(res) => {
                        self.server_error_banner = None;
                        self.map_report = res.map_report.clone();
                        self.diagnostics = res.diagnostics;

                        // Remember the exact linked ELF so the next debug launch
                        // can resolve source breakpoints from real DWARF data.
                        if let Some(ref relative) = res.artifact_path {
                            let project_dir = self
                                .active_project
                                .as_ref()
                                .and_then(|p| p.project_dir.as_ref())
                                .map(|p| p.as_std_path().to_path_buf());
                            let candidate = match project_dir {
                                Some(base) => base.join(relative),
                                None => std::path::PathBuf::from(relative),
                            };
                            self.last_artifact_path = if candidate.exists() {
                                Some(candidate)
                            } else {
                                Some(std::path::PathBuf::from(relative))
                            };
                        }

                        if let Some(ref rep) = res.map_report {
                            self.footprint = Some(BuildFootprint {
                                text_bytes: rep.flash_region.used_bytes,
                                data_bytes: 512,
                                bss_bytes: rep.ram_region.used_bytes.saturating_sub(512),
                                total_flash_bytes: rep.flash_region.used_bytes,
                                total_ram_bytes: rep.ram_region.used_bytes,
                                sections: vec![
                                    MemorySection {
                                        name: ".text".into(),
                                        size_bytes: rep.flash_region.used_bytes,
                                        vma: 0x08000000,
                                    },
                                    MemorySection {
                                        name: ".data".into(),
                                        size_bytes: 512,
                                        vma: 0x20000000,
                                    },
                                    MemorySection {
                                        name: ".bss".into(),
                                        size_bytes: rep.ram_region.used_bytes.saturating_sub(512),
                                        vma: 0x20000200,
                                    },
                                ],
                            });
                        }

                        self.run_complexity_analysis();
                        self.build_status = if res.success {
                            "SUCCESS".into()
                        } else {
                            "FAILED".into()
                        };

                        if res.success && self.run_after_build {
                            self.run_after_build = false;
                            self.trigger_flash();
                            if let Some(ref msg) = self.flash_status_msg {
                                if !msg.to_lowercase().contains("fail")
                                    && !msg.to_lowercase().contains("block")
                                    && !msg.to_lowercase().contains("error")
                                {
                                    self.active_perspective = Perspective::Monitor;
                                }
                            }
                        } else {
                            self.run_after_build = false;
                        }
                    }
                    Err(e) => {
                        if matches!(e, core_build::BuildBackendError::ServerUnavailable) {
                            self.server_error_banner = Some(
                                "Build server not running. Start Docker Desktop, then click Retry."
                                    .into(),
                            );
                        }
                        self.build_logs.push(BuildLogEntry {
                            kind: BuildLogKind::Error,
                            message: format!("Build backend error: {}", e),
                        });
                        self.build_status = "FAILED".into();
                        self.run_after_build = false;
                    }
                }
            }
        }

        // Repaint frequently while background operations are running
        if self.is_building || self.flashing_in_progress {
            ctx.request_repaint_after(std::time::Duration::from_millis(16));
        }

        // Debug session watchdog: detect probe disconnection within 3 seconds
        if self.debug_execution_state != "Disconnected" {
            let probe_connected = self.active_probe.is_some() || !self.available_probes.is_empty();
            if !probe_connected {
                self.debug_stop_session();
                self.build_logs.push(BuildLogEntry::error(
                    "Debug watchdog: Probe connection lost. Debug session aborted and probe released.",
                ));
            }
        }

        // Global Keyboard Shortcuts (standard IDE conventions)
        if ctx.input(|i| i.key_pressed(Key::F11)) {
            self.active_perspective = Perspective::Debug;
        }
        // Ctrl+B / F7 → Build
        if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(Key::B))
            || ctx.input(|i| i.key_pressed(Key::F7))
        {
            self.trigger_build();
        }
        // F5 → Flash
        if ctx.input(|i| !i.modifiers.ctrl && i.key_pressed(Key::F5)) {
            self.trigger_flash();
        }
        // Ctrl+F5 → Run (Build + Flash + Monitor)
        if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(Key::F5)) {
            self.trigger_run();
        }
        // Ctrl+S → Save active tab
        if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(Key::S)) {
            self.save_active_editor_tab();
        }

        // Modal Dialogs
        if self.show_debug_config_dialog {
            let mut open = self.show_debug_config_dialog;
            egui::Window::new("Debug Configurations")
                .open(&mut open)
                .resizable(true)
                .default_width(480.0)
                .show(ctx, |ui| {
                    DebugConfigDialog::render(
                        ui,
                        &mut self.debug_config,
                        &self.available_probes,
                        &mut || {
                            self.active_perspective = Perspective::Debug;
                            self.show_debug_config_dialog = false;
                        },
                    );
                });
            self.show_debug_config_dialog = open;
        }

        if self.show_first_run_wizard {
            let mut open = self.show_first_run_wizard;
            let family_name = self.first_run_wizard_state.selected_family.clone();
            egui::Window::new(format!("{} Target & Framework Setup", family_name))
                .open(&mut open)
                .resizable(true)
                .default_width(840.0)
                .default_height(580.0)
                .min_width(680.0)
                .min_height(480.0)
                .frame(
                    egui::Frame::NONE
                        .fill(Theme::raised_bg())
                        .stroke(Stroke::new(1.0_f32, Theme::border_strong()))
                        .inner_margin(12.0),
                )
                .show(ctx, |ui| {
                    let mut cancel = false;
                    if let Some(opts) = FirstRunWizard::render(
                        ui,
                        &mut self.first_run_wizard_state,
                        &self.device_db,
                        &mut || {
                            cancel = true;
                        },
                    ) {
                        let starter_example = self.first_run_wizard_state.starter_example;
                        let framework_kind = self.first_run_wizard_state.selected_framework;
                        let git_init = self.first_run_wizard_state.git_init;

                        match execute_finish_transaction(
                            &opts,
                            starter_example,
                            framework_kind,
                            git_init,
                            &self.family_registry,
                        ) {
                            Ok(new_proj) => {
                                self.apply_target_changed(new_proj, opts.language);
                                self.show_first_run_wizard = false;
                                self.first_run_wizard_state.transaction_error = None;
                            }
                            Err(err) => {
                                self.first_run_wizard_state.transaction_error = Some(err);
                            }
                        }
                    }
                    if cancel {
                        self.show_first_run_wizard = false;
                        self.first_run_wizard_state.transaction_error = None;
                    }
                });
            if !open {
                self.show_first_run_wizard = false;
            }
        }

        if self.show_new_project_wizard {
            let mut open = self.show_new_project_wizard;
            egui::Window::new("New Project Wizard")
                .open(&mut open)
                .resizable(true)
                .default_width(540.0)
                .show(ctx, |ui| {
                    if let Some(opts) = NewProjectWizard::render(
                        ui,
                        &mut self.new_project_wizard_state,
                        &self.device_db,
                    ) {
                        let custom_ld = if self.new_project_wizard_state.use_custom_linker {
                            Some(self.new_project_wizard_state.custom_linker_path.as_str())
                        } else {
                            None
                        };
                        if let Ok(new_proj) =
                            core_project::generate_project_with_linker(&opts, custom_ld)
                        {
                            let lang = new_proj.language;
                            self.apply_target_changed(new_proj, lang);
                            self.show_new_project_wizard = false;
                        }
                    }
                });
            if !open {
                self.show_new_project_wizard = false;
            }
        }

        if self.has_pending_project_change() {
            let mut action: Option<u8> = None;
            let project_name = self
                .pending_project_change
                .as_ref()
                .map(|pending| pending.project.name.clone())
                .unwrap_or_default();
            let persist_error = self.requirements_persist_error.clone();
            let requirements_path = self
                .requirements_file_path()
                .map(|path| path.to_string())
                .unwrap_or_else(|| "(no active project directory)".into());
            egui::Window::new("Unsaved Requirements")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .fixed_size(egui::vec2(540.0, 190.0))
                .show(ctx, |ui| {
                    ui.label(format!(
                        "Requirements have unsaved changes. Save them before opening '{project_name}'?"
                    ));
                    ui.small(format!("Auto-save file: {requirements_path}"));
                    if let Some(error) = &persist_error {
                        ui.colored_label(
                            MatteBlackTheme::ERR_TEXT,
                            format!("Last save failed: {error}"),
                        );
                    }
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui.button("Save and Switch").clicked() {
                            action = Some(1);
                        }
                        if ui.button("Discard and Switch").clicked() {
                            action = Some(2);
                        }
                        if ui.button("Cancel").clicked() {
                            action = Some(3);
                        }
                    });
                });
            match action {
                Some(1) => self.resolve_pending_project_change_save(),
                Some(2) => self.resolve_pending_project_change_discard(),
                Some(3) => self.cancel_pending_project_change(),
                _ => {}
            }
        }

        if self.show_license_viewer {
            let mut open = true;
            let mut close_requested = false;
            let mut viewer_state = crate::license::LicenseDialogState {
                is_read_only_viewer: true,
                has_scrolled_to_bottom: true,
                ..self.license_dialog_state.clone()
            };
            egui::Window::new("Licenses, Notices & Terms")
                .open(&mut open)
                .resizable(true)
                .default_width(720.0)
                .default_height(520.0)
                .show(ctx, |ui| {
                    let action =
                        crate::views::license_view::LicenseView::render(ui, &mut viewer_state);
                    if action == crate::views::license_view::LicenseActionResult::Closed {
                        close_requested = true;
                    }
                });
            if !open || close_requested {
                self.show_license_viewer = false;
            }
        }

        if self.show_workspace_picker {
            let mut open = true;
            let mut action = None;
            egui::Window::new("Choose Your Workspace - Embedded Studio")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .fixed_size(egui::vec2(680.0, 480.0))
                .show(ctx, |ui| {
                    action = crate::views::workspace_picker::WorkspacePicker::render(
                        ui,
                        &mut self.workspace_picker_selected_mode,
                        &mut self.workspace_picker_project_name,
                    );
                });
            if !open {
                self.show_workspace_picker = false;
            } else if let Some(crate::views::workspace_picker::WorkspacePickerAction::Launch(
                mode,
            )) = action
            {
                self.active_workspace_mode = mode;
                self.show_workspace_picker = false;
                if mode == core_project::WorkspaceMode::Ide {
                    self.show_first_run_wizard = true;
                }
            } else if let Some(crate::views::workspace_picker::WorkspacePickerAction::Cancel) =
                action
            {
                self.show_workspace_picker = false;
            }
        }

        if self.show_connect_modal {
            let mut open = self.show_connect_modal;
            let mut rescan = false;
            let mut select_probe: Option<core_transport::ProbeDescriptor> = None;
            let mut select_uart_flash: Option<(String, String)> = None;
            let mut select_serial_mon: Option<(String, u32)> = None;
            let mut select_chip: Option<String> = None;
            let mut install_driver: Option<core_serial::bridge::DriverInstallerInfo> = None;

            egui::Window::new("Connect to Any Microcontroller")
                .open(&mut open)
                .collapsible(false)
                .resizable(true)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .default_size(egui::vec2(640.0, 400.0))
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        if ui.button("🔄 Rescan Hardware").clicked() {
                            rescan = true;
                        }
                        if let Some(ref msg) = self.connect_status_msg {
                            ui.label(RichText::new(msg).color(Theme::text_secondary()));
                        }
                    });
                    ui.separator();

                    egui::ScrollArea::vertical().show(ui, |ui| {
                        if self.detected_devices.is_empty() {
                            ui.label(
                                RichText::new("No hardware detected. Plug in an ST-LINK, Nucleo, ESP32, RP2040, or USB-UART bridge and click Rescan.")
                                    .color(Theme::warn_text()),
                            );
                        }
                        for dev in &self.detected_devices {
                            egui::Frame::group(ui.style())
                                .fill(Theme::panel_bg())
                                .inner_margin(8.0_f32)
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new(&dev.display_name).strong().color(Theme::text_primary()));
                                        if let (Some(v), Some(p)) = (dev.vid, dev.pid) {
                                            ui.label(
                                                RichText::new(format!("VID:{:04X} PID:{:04X}", v, p))
                                                    .monospace()
                                                    .size(11.0)
                                                    .color(Theme::text_secondary()),
                                            );
                                        }
                                    });
                                    let chip_line = match (&dev.inferred_family, &dev.inferred_chip) {
                                        (Some(fam), Some(chip)) => format!("Target: {} ({}) — {}", chip, fam, dev.inference_reason),
                                        (Some(fam), None) => format!("Family: {} — {}", fam, dev.inference_reason),
                                        _ => dev.inference_reason.clone(),
                                    };
                                    ui.label(RichText::new(chip_line).size(11.5).color(Theme::text_secondary()));

                                    if let Some(ref drv) = dev.driver_missing {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(format!("⚠ Driver missing for {}", drv.vendor_name))
                                                    .color(Theme::warn_text()),
                                            );
                                            if ui.button("Install Driver...").clicked() {
                                                install_driver = Some(drv.clone());
                                            }
                                        });
                                    }

                                    ui.horizontal_wrapped(|ui| {
                                        for path in &dev.available_paths {
                                            match path {
                                                core_detect::CommunicationPath::SwdJtagDebug { probe, .. } => {
                                                    if ui.button(format!("🐞 {}", path.short_label())).clicked() {
                                                        select_probe = Some(probe.clone());
                                                        if let Some(ref c) = dev.inferred_chip {
                                                            select_chip = Some(c.clone());
                                                        }
                                                    }
                                                }
                                                core_detect::CommunicationPath::UartBootloaderFlash { port_name, protocol_hint } => {
                                                    if ui.button(format!("⚡ {}", path.short_label())).clicked() {
                                                        select_uart_flash = Some((port_name.clone(), protocol_hint.clone()));
                                                        if let Some(ref c) = dev.inferred_chip {
                                                            select_chip = Some(c.clone());
                                                        }
                                                    }
                                                }
                                                core_detect::CommunicationPath::SerialMonitor { port_name, default_baud } => {
                                                    if ui.button(format!("📟 {}", path.short_label())).clicked() {
                                                        select_serial_mon = Some((port_name.clone(), *default_baud));
                                                        if let Some(ref c) = dev.inferred_chip {
                                                            select_chip = Some(c.clone());
                                                        }
                                                    }
                                                }
                                                core_detect::CommunicationPath::MassStorageFlash { drive_path, board_label } => {
                                                    ui.label(
                                                        RichText::new(format!("💾 MSD: {} ({})", board_label, drive_path))
                                                            .size(11.0)
                                                            .color(Theme::ok_text()),
                                                    );
                                                }
                                            }
                                        }
                                    });
                                });
                            ui.add_space(4.0_f32);
                        }
                    });
                });

            if !open {
                self.show_connect_modal = false;
            }
            if rescan {
                self.trigger_connect();
            }
            if let Some(chip) = select_chip {
                if let Ok(def) = self.device_db.get(&chip) {
                    self.active_device = Some(def.clone());
                }
            }
            if let Some(probe) = select_probe {
                self.active_probe = Some(probe.clone());
                self.flash_selected_probe = probe.description.clone();
                self.connect_status_msg =
                    Some(format!("Selected debug probe: {}", probe.description));
                self.show_connect_modal = false;
            }
            if let Some((port, proto)) = select_uart_flash {
                self.flash_selected_port = port.clone();
                self.serial_config.port_name = port.clone();
                if proto.contains("ESP") {
                    self.flash_options.protocol = core_flash::FlashingProtocol::EspRomUart;
                } else {
                    self.flash_options.protocol = core_flash::FlashingProtocol::Stm32UartTtl;
                }
                self.connect_status_msg =
                    Some(format!("Selected UART flash path: {} ({})", port, proto));
                self.show_connect_modal = false;
            }
            if let Some((port, baud)) = select_serial_mon {
                self.serial_config.port_name = port.clone();
                self.flash_selected_port = port.clone();
                self.serial_config.baud_rate = baud;
                self.active_perspective = Perspective::Monitor;
                self.connect_status_msg =
                    Some(format!("Serial Monitor bound to {} @ {} baud", port, baud));
                self.show_connect_modal = false;
            }
            if let Some(drv) = install_driver {
                self.active_driver_installer_modal = Some(drv);
            }
        }

        if self.show_about_dialog {
            let mut open = true;
            let mut close_dialog = false;
            egui::Window::new("About Embedded Studio")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .fixed_size(egui::vec2(620.0, 460.0))
                .show(ctx, |ui| {
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.heading("Embedded Studio Workbench");
                            ui.colored_label(MatteBlackTheme::ACCENT_TEXT, format!("v{}", env!("CARGO_PKG_VERSION")));
                        });
                        ui.label("Unified environment for simulation, embedded firmware, and hardware engineering.");
                        ui.add_space(8.0);
                        ui.separator();

                        ui.add_space(4.0);
                        ui.heading("Binary Identity & Runtime Integrity");
                        ui.colored_label(
                            MatteBlackTheme::TEXT_2,
                            "The SHA-256 hash below is computed dynamically by the running process from its own executable on disk:",
                        );

                        let exe_path_buf = std::env::current_exe().unwrap_or_default();
                        let exe_display = exe_path_buf.display().to_string();

                        let (exe_hash, exe_size_str) = if exe_path_buf.exists() {
                            let metadata = std::fs::metadata(&exe_path_buf).ok();
                            let size = metadata.as_ref().map(|m| m.len()).unwrap_or(0);
                            let size_fmt = format!("{:.2} MB ({} bytes)", size as f64 / 1_048_576.0, size);

                            let hash = if let Ok(bytes) = std::fs::read(&exe_path_buf) {
                                crate::license::compute_sha256_bytes(&bytes)
                            } else {
                                "Failed to read binary for hashing".into()
                            };

                            (hash, size_fmt)
                        } else {
                            ("Binary not found on disk".into(), "Unknown".into())
                        };

                        ui.add_space(4.0);
                        egui::Grid::new("about_binary_grid").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                            ui.colored_label(MatteBlackTheme::TEXT_2, "Executable Path:");
                            ui.label(&exe_display);
                            ui.end_row();

                            ui.colored_label(MatteBlackTheme::TEXT_2, "File Size:");
                            ui.label(&exe_size_str);
                            ui.end_row();

                            ui.colored_label(MatteBlackTheme::TEXT_2, "Host Target:");
                            ui.label(format!("{} on {} (64-bit)", std::env::consts::ARCH, std::env::consts::OS));
                            ui.end_row();

                            ui.colored_label(MatteBlackTheme::TEXT_2, "Binary SHA-256:");
                            ui.horizontal(|ui| {
                                ui.monospace(&exe_hash);
                                if ui.button("📋 Copy").on_hover_text("Copy SHA-256 hash to clipboard").clicked() {
                                    ui.ctx().copy_text(exe_hash.clone());
                                }
                            });
                            ui.end_row();
                        });

                        ui.add_space(8.0);
                        ui.separator();
                        ui.heading("Embedded Toolchains & Subsystems");

                        let stm32_toolchain = core_toolchain::BundledToolchainManager::check_stm32_toolchain();
                        let badge_text = stm32_toolchain.display_badge();
                        ui.label(format!("ARM Toolchain: {}", badge_text));

                        let spice_badge = self.simulation_view_state.ngspice_status.display_badge();
                        ui.label(format!("SPICE Engine: {}", spice_badge));

                        let generator = core_build::CMakeOrchestrator::detect_generator_with_reason()
                            .map(|(_, r)| r)
                            .unwrap_or_else(|e| format!("Missing ({e})"));
                        ui.label(format!("Build Generator: {}", generator));

                        ui.label("Serial Connectivity: Windows Native User-Mode COM Bridge (No Kernel Driver)");

                        ui.add_space(12.0);
                        ui.separator();
                        ui.horizontal(|ui| {
                            if ui.button("Close").clicked() {
                                close_dialog = true;
                            }
                        });
                    });
                });
            if !open || close_dialog {
                self.show_about_dialog = false;
            }
        }

        // 0. Persistent Mode Switcher Bar at the Very Top: [ ⚡ Simulation | 💻 Embedded IDE | 🔌 PCB Design ]
        TopBottomPanel::top("workbench_mode_bar")
            .exact_height(Theme::TOOLBAR_HEIGHT)
            .frame(
                egui::Frame::NONE
                    .fill(Theme::panel_bg())
                    .stroke(Stroke::new(1.0_f32, Theme::border())),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    let sim_active =
                        self.active_workspace_mode == core_project::WorkspaceMode::Simulation;
                    let ide_active = self.active_workspace_mode == core_project::WorkspaceMode::Ide;

                    let sim_text = if sim_active {
                        egui::RichText::new("⚡ Simulation")
                            .color(MatteBlackTheme::SELECTION_FG)
                            .strong()
                    } else {
                        egui::RichText::new("⚡ Simulation").color(MatteBlackTheme::TEXT_1)
                    };
                    if ui
                        .selectable_label(sim_active, sim_text)
                        .on_hover_text("Switch to SPICE Circuit Simulation")
                        .clicked()
                    {
                        self.switch_workspace_mode(core_project::WorkspaceMode::Simulation);
                    }

                    let ide_text = if ide_active {
                        egui::RichText::new("💻 Embedded IDE")
                            .color(MatteBlackTheme::SELECTION_FG)
                            .strong()
                    } else {
                        egui::RichText::new("💻 Embedded IDE").color(MatteBlackTheme::TEXT_1)
                    };
                    if ui
                        .selectable_label(ide_active, ide_text)
                        .on_hover_text("Switch to Embedded Firmware IDE")
                        .clicked()
                    {
                        self.switch_workspace_mode(core_project::WorkspaceMode::Ide);
                    }

                    let pcb_active =
                        self.active_workspace_mode == core_project::WorkspaceMode::PcbDesign;
                    let pcb_text = if pcb_active {
                        egui::RichText::new("🔌 PCB Design")
                            .color(MatteBlackTheme::SELECTION_FG)
                            .strong()
                    } else {
                        egui::RichText::new("🔌 PCB Design").color(MatteBlackTheme::TEXT_1)
                    };
                    if ui
                        .selectable_label(pcb_active, pcb_text)
                        .on_hover_text("Switch to PCB Design & Layout")
                        .clicked()
                    {
                        self.switch_workspace_mode(core_project::WorkspaceMode::PcbDesign);
                    }

                    // Right-aligned global controls
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.menu_button("Help", |ui| {
                            if ui.button("📄 View License and Notices").clicked() {
                                self.show_license_viewer = true;
                                ui.close_menu();
                            }
                            if ui.button("ℹ About Embedded Studio").clicked() {
                                self.show_about_dialog = true;
                                ui.close_menu();
                            }
                        });

                        ui.menu_button("⚙ Settings", |ui| {
                            let mut cfg = Theme::config();
                            let mut glass_on =
                                cfg.mode == ThemeMode::Glass && !cfg.reduce_transparency;
                            if ui
                                .checkbox(&mut glass_on, "Glassmorphism (Translucent Wallpaper)")
                                .changed()
                            {
                                if glass_on {
                                    cfg.mode = ThemeMode::Glass;
                                    cfg.reduce_transparency = false;
                                } else {
                                    cfg.mode = ThemeMode::MatteBlack;
                                    cfg.reduce_transparency = true;
                                }
                                Theme::set_config(cfg.clone());
                                Theme::apply(ctx);
                            }
                            if glass_on {
                                let mut glass_changed = false;
                                if ui
                                    .add(
                                        egui::Slider::new(&mut cfg.glass_intensity, 0.1..=1.0)
                                            .text("Frosted Intensity"),
                                    )
                                    .changed()
                                {
                                    glass_changed = true;
                                }
                                if ui
                                    .add(
                                        egui::Slider::new(&mut cfg.glass_opacity, 0.02..=0.65)
                                            .text("Glass Opacity"),
                                    )
                                    .changed()
                                {
                                    glass_changed = true;
                                }
                                if glass_changed {
                                    Theme::set_config(cfg.clone());
                                    Theme::apply(ctx);
                                }
                            }
                            ui.separator();
                            let mut is_compact = cfg.density == UiDensity::Compact;
                            if ui.checkbox(&mut is_compact, "Compact Density").changed() {
                                cfg.density = if is_compact {
                                    UiDensity::Compact
                                } else {
                                    UiDensity::Comfortable
                                };
                                Theme::set_config(cfg);
                                Theme::apply(ctx);
                            }

                            ui.separator();
                            ui.checkbox(
                                &mut self.allow_all_mcu_flashing,
                                "Allow flashing all MCU families",
                            );
                            if ui
                                .checkbox(
                                    &mut self.couple_all_environments,
                                    "Couple IDE + Simulation + PCB Target",
                                )
                                .changed()
                            {
                                self.simulation_view_state.couple_all_environments =
                                    self.couple_all_environments;
                            }
                            let (active_family, _) = self.active_family_hardware_status();
                            let family_key = active_family.to_uppercase();
                            let mut family_allowed =
                                self.allow_unverified_family_flash.contains(&family_key);
                            if ui
                                .checkbox(
                                    &mut family_allowed,
                                    format!("Allow flashing unverified family: {}", active_family),
                                )
                                .changed()
                            {
                                if family_allowed {
                                    self.allow_unverified_family_flash.insert(family_key);
                                } else {
                                    self.allow_unverified_family_flash.remove(&family_key);
                                }
                            }
                        });

                        ui.menu_button("View", |ui| {
                            ui.menu_button("Theme", |ui| {
                                let mut cfg = Theme::config();
                                let mut changed = false;

                                if ui
                                    .radio(cfg.mode == ThemeMode::Glass, "Frosted Glass (Default)")
                                    .clicked()
                                {
                                    cfg.mode = ThemeMode::Glass;
                                    changed = true;
                                }
                                if ui
                                    .radio(
                                        cfg.mode == ThemeMode::MatteBlack,
                                        "Matte Black (Classic)",
                                    )
                                    .clicked()
                                {
                                    cfg.mode = ThemeMode::MatteBlack;
                                    changed = true;
                                }

                                ui.separator();

                                if ui
                                    .checkbox(
                                        &mut cfg.reduce_transparency,
                                        "Reduce transparency (Solid surfaces)",
                                    )
                                    .changed()
                                {
                                    changed = true;
                                }

                                ui.separator();
                                ui.label(RichText::new("Glass Intensity:").size(11.0));
                                let slider = egui::Slider::new(&mut cfg.glass_intensity, 0.0..=1.0)
                                    .show_value(true)
                                    .text("Intensity");
                                if ui.add(slider).changed() {
                                    changed = true;
                                }

                                if changed {
                                    Theme::set_config(cfg);
                                    Theme::apply(ctx);
                                }
                            });

                            ui.menu_button("Density", |ui| {
                                let mut cfg = Theme::config();
                                let mut changed = false;

                                if ui
                                    .radio(cfg.density == UiDensity::Compact, "Compact (Default)")
                                    .clicked()
                                {
                                    cfg.density = UiDensity::Compact;
                                    changed = true;
                                }
                                if ui
                                    .radio(cfg.density == UiDensity::Comfortable, "Comfortable")
                                    .clicked()
                                {
                                    cfg.density = UiDensity::Comfortable;
                                    changed = true;
                                }

                                if changed {
                                    Theme::set_config(cfg);
                                }
                            });
                            ui.menu_button("Keyboard Scheme", |ui| {
                                if ui
                                    .radio(
                                        self.keyboard_scheme
                                            == crate::keyboard::KeyboardScheme::Default,
                                        "Default",
                                    )
                                    .clicked()
                                {
                                    self.keyboard_scheme = crate::keyboard::KeyboardScheme::Default;
                                    self.simulation_view_state.keyboard_scheme =
                                        crate::keyboard::KeyboardScheme::Default;
                                }
                                if ui
                                    .radio(
                                        self.keyboard_scheme
                                            == crate::keyboard::KeyboardScheme::KiCad,
                                        "KiCad (eeschema)",
                                    )
                                    .clicked()
                                {
                                    self.keyboard_scheme = crate::keyboard::KeyboardScheme::KiCad;
                                    self.simulation_view_state.keyboard_scheme =
                                        crate::keyboard::KeyboardScheme::KiCad;
                                }
                            });
                        });
                    });
                });
            });

        // 1. Top Menu Bar (IDE Mode Only, Height: 24px)
        if self.active_workspace_mode == core_project::WorkspaceMode::Ide {
            TopBottomPanel::top("workbench_menu_bar")
                .exact_height(Theme::MENU_BAR_HEIGHT)
                .frame(egui::Frame::NONE.fill(Theme::window_bg()))
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        egui::menu::bar(ui, |ui| {
                            ui.menu_button("File", |ui| {
                                if ui.button("🗂 Choose Workspace Mode...").clicked() {
                                    self.show_workspace_picker = true;
                                    ui.close_menu();
                                }
                                ui.separator();
                                if ui.button("✨ New Embedded Project... (Ctrl+N)").clicked() {
                                    self.show_first_run_wizard = true;
                                    ui.close_menu();
                                }
                                if ui.button("💾 Save (Ctrl+S)").clicked() {
                                    self.save_active_editor_tab();
                                    ui.close_menu();
                                }
                                ui.separator();
                                if ui.button("Exit").clicked() {
                                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                }
                            });

                            ui.menu_button("Edit", |ui| {
                                let _ = ui.button("Undo (Ctrl+Z)");
                                let _ = ui.button("Redo (Ctrl+Y)");
                                ui.separator();
                                let _ = ui.button("Find / Replace (Ctrl+F)");
                            });

                            ui.menu_button("Source", |ui| {
                                let _ = ui.button("Format Source Code");
                                let _ = ui.button("Toggle Comment (Ctrl+/)");
                            });

                            ui.menu_button("Refactor", |ui| {
                                let _ = ui.button("Rename Symbol (F2)");
                            });

                            ui.menu_button("Navigate", |ui| {
                                let _ = ui.button("Quick Open (Ctrl+P)");
                                let _ = ui.button("Go to Line... (Ctrl+G)");
                            });

                            ui.menu_button("Search", |ui| {
                                let _ = ui.button("Find in Files (Ctrl+Shift+F)");
                            });

                            ui.menu_button("Project", |ui| {
                                if ui.button("🔨 Build Project (Ctrl+B / F7)").clicked() {
                                    self.trigger_build();
                                    ui.close_menu();
                                }
                                if ui.button("🧹 Clean Project").clicked() {
                                    self.build_logs.clear();
                                    self.build_status = "CLEANED".into();
                                    ui.close_menu();
                                }
                                ui.separator();
                                if ui
                                    .checkbox(
                                        &mut self.couple_all_environments,
                                        "🔗 Couple IDE + Simulation + PCB Target",
                                    )
                                    .on_hover_text("Synchronize target MCU selection across Embedded IDE, Circuit Simulation, and PCB Design.")
                                    .changed()
                                {
                                    self.simulation_view_state.couple_all_environments =
                                        self.couple_all_environments;
                                }
                            });

                            ui.menu_button("Run", |ui| {
                                let run_reason = self.run_disabled_reason();
                                let run_btn = ui.add_enabled(
                                    run_reason.is_none(),
                                    egui::Button::new("▶ Run (Ctrl+F5)"),
                                );
                                if let Some(ref reason) = run_reason {
                                    run_btn.on_disabled_hover_text(reason);
                                } else if run_btn.clicked() {
                                    self.trigger_run();
                                    ui.close_menu();
                                }

                                let flash_reason = self.flash_disabled_reason();
                                let flash_btn = ui.add_enabled(
                                    flash_reason.is_none(),
                                    egui::Button::new("⚡ Flash Target (F5)"),
                                );
                                if let Some(ref reason) = flash_reason {
                                    flash_btn.on_disabled_hover_text(reason);
                                } else if flash_btn.clicked() {
                                    self.trigger_flash();
                                    ui.close_menu();
                                }

                                let debug_reason = self.debug_disabled_reason();
                                let debug_btn = ui.add_enabled(
                                    debug_reason.is_none(),
                                    egui::Button::new("🐞 Start Debugging (F11)"),
                                );
                                if let Some(ref reason) = debug_reason {
                                    debug_btn.on_disabled_hover_text(reason);
                                } else if debug_btn.clicked() {
                                    self.trigger_debug();
                                    ui.close_menu();
                                }

                                ui.separator();
                                if ui
                                    .button("🔄 Force Reset Debug & Build State")
                                    .on_hover_text(
                                        "Recover from frozen or crashed debug/build operations",
                                    )
                                    .clicked()
                                {
                                    self.force_reset_debug_state();
                                    ui.close_menu();
                                }

                                ui.separator();
                                ui.checkbox(
                                    &mut self.use_local_toolchain,
                                    "Use local toolchain if found",
                                );
                                ui.separator();
                                if ui.button("⚙ Debug Configurations...").clicked() {
                                    self.show_debug_config_dialog = true;
                                    ui.close_menu();
                                }
                            });

                            ui.menu_button("Window", |ui| {
                                ui.menu_button("Perspective", |ui| {
                                    if ui.button("Develop").clicked() {
                                        self.active_perspective = Perspective::Develop;
                                        ui.close_menu();
                                    }
                                    if ui.button("Debug").clicked() {
                                        self.active_perspective = Perspective::Debug;
                                        ui.close_menu();
                                    }
                                    if ui.button("Device Config").clicked() {
                                        self.active_perspective = Perspective::DeviceConfig;
                                        ui.close_menu();
                                    }
                                    if ui.button("Monitor").clicked() {
                                        self.active_perspective = Perspective::Monitor;
                                        ui.close_menu();
                                    }
                                    if ui.button("Reverse Engineering").clicked() {
                                        self.active_perspective = Perspective::ReverseEngineering;
                                        ui.close_menu();
                                    }
                                });
                            });

                            ui.menu_button("View", |ui| {
                                ui.menu_button("Theme", |ui| {
                                    let mut cfg = Theme::config();
                                    let mut changed = false;

                                    if ui
                                        .radio(
                                            cfg.mode == ThemeMode::Glass,
                                            "Frosted Glass (Default)",
                                        )
                                        .clicked()
                                    {
                                        cfg.mode = ThemeMode::Glass;
                                        changed = true;
                                    }
                                    if ui
                                        .radio(
                                            cfg.mode == ThemeMode::MatteBlack,
                                            "Matte Black (Classic)",
                                        )
                                        .clicked()
                                    {
                                        cfg.mode = ThemeMode::MatteBlack;
                                        changed = true;
                                    }

                                    ui.separator();

                                    if ui
                                        .checkbox(
                                            &mut cfg.reduce_transparency,
                                            "Reduce transparency (Solid surfaces)",
                                        )
                                        .changed()
                                    {
                                        changed = true;
                                    }

                                    ui.separator();
                                    ui.label(RichText::new("Glass Intensity:").size(11.0));
                                    let slider =
                                        egui::Slider::new(&mut cfg.glass_intensity, 0.0..=1.0)
                                            .show_value(true)
                                            .text("Intensity");
                                    if ui.add(slider).changed() {
                                        changed = true;
                                    }

                                    if changed {
                                        Theme::set_config(cfg);
                                        Theme::apply(ctx);
                                    }
                                });

                                ui.menu_button("Density", |ui| {
                                    let mut cfg = Theme::config();
                                    let mut changed = false;

                                    if ui
                                        .radio(
                                            cfg.density == UiDensity::Compact,
                                            "Compact (Default)",
                                        )
                                        .clicked()
                                    {
                                        cfg.density = UiDensity::Compact;
                                        changed = true;
                                    }
                                    if ui
                                        .radio(cfg.density == UiDensity::Comfortable, "Comfortable")
                                        .clicked()
                                    {
                                        cfg.density = UiDensity::Comfortable;
                                        changed = true;
                                    }

                                    if changed {
                                        Theme::set_config(cfg);
                                    }
                                });
                                ui.menu_button("Keyboard Scheme", |ui| {
                                    if ui
                                        .radio(
                                            self.keyboard_scheme
                                                == crate::keyboard::KeyboardScheme::Default,
                                            "Default",
                                        )
                                        .clicked()
                                    {
                                        self.keyboard_scheme =
                                            crate::keyboard::KeyboardScheme::Default;
                                        self.simulation_view_state.keyboard_scheme =
                                            crate::keyboard::KeyboardScheme::Default;
                                    }
                                    if ui
                                        .radio(
                                            self.keyboard_scheme
                                                == crate::keyboard::KeyboardScheme::KiCad,
                                            "KiCad (eeschema)",
                                        )
                                        .clicked()
                                    {
                                        self.keyboard_scheme =
                                            crate::keyboard::KeyboardScheme::KiCad;
                                        self.simulation_view_state.keyboard_scheme =
                                            crate::keyboard::KeyboardScheme::KiCad;
                                    }
                                });
                            });

                            if self.show_density_menu_preview {
                                let density_menu_id = egui::Id::new("density_menu_preview_popup");
                                egui::Area::new(density_menu_id)
                                    .fixed_pos(egui::pos2(120.0, 26.0))
                                    .order(egui::Order::Foreground)
                                    .show(ctx, |ui| {
                                        egui::Frame::menu(&ctx.style())
                                            .fill(Theme::raised_bg())
                                            .stroke(Stroke::new(1.0_f32, Theme::border_strong()))
                                            .inner_margin(8.0)
                                            .show(ui, |ui| {
                                                ui.label(
                                                    RichText::new("View > Density")
                                                        .strong()
                                                        .color(MatteBlackTheme::TEXT_1),
                                                );
                                                ui.separator();
                                                let mut cfg = Theme::config();
                                                ui.radio_value(
                                                    &mut cfg.density,
                                                    UiDensity::Compact,
                                                    "Compact (Default)",
                                                );
                                                ui.radio_value(
                                                    &mut cfg.density,
                                                    UiDensity::Comfortable,
                                                    "Comfortable",
                                                );
                                            });
                                    });
                            }

                            ui.menu_button("Help", |ui| {
                                if ui.button("📄 View License and Notices").clicked() {
                                    self.show_license_viewer = true;
                                    ui.close_menu();
                                }
                                if ui.button("ℹ About Embedded Studio").clicked() {
                                    self.show_about_dialog = true;
                                    ui.close_menu();
                                }
                            });
                        });
                    });
                });
        }

        // 2. Main Workbench Toolbar (IDE Mode Only, Height: 36px)
        if self.active_workspace_mode == core_project::WorkspaceMode::Ide {
            TopBottomPanel::top("workbench_main_toolbar")
                .exact_height(Theme::TOOLBAR_HEIGHT)
                .frame(
                    egui::Frame::NONE
                        .fill(Theme::panel_bg())
                        .stroke(Stroke::new(1.0_f32, Theme::border())),
                )
                .show(ctx, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        // Actions: New, Save
                        if crate::icons::icon_button(ui, crate::icons::IconKind::NewFile, Some("New"), "Create New MCU Project (Ctrl+N)").clicked() {
                            self.show_first_run_wizard = true;
                        }
                        if crate::icons::icon_button(ui, crate::icons::IconKind::Save, Some("Save"), "Save Active Editor Tab (Ctrl+S)").clicked() {
                            self.save_active_editor_tab();
                        }

                        ui.separator();

                    // Gate Sub-Condition Trace Logging (Step 2.2)
                    if self.frame_counter == 1 || self.frame_counter % 300 == 0 {
                        let (fam, hw_st) = self.active_family_hardware_status();
                        let is_hw_ver = hw_st == HardwareValidationStatus::Verified;
                        let bld_r = self.build_disabled_reason();
                        let dbg_r = self.debug_disabled_reason();
                        let run_r = self.run_disabled_reason();
                        let flsh_r = self.flash_disabled_reason();

                        let log_msg = format!(
                            "[TOOLBAR_GATES] frame: {}, family: '{}', hw_status: {:?}, is_hw_verified: {}, target_unknown: {}, is_building: {}, flashing_in_progress: {}, debug_execution_state: '{}', active_probe: {:?}, build_reason: {:?}, debug_reason: {:?}, run_reason: {:?}, flash_reason: {:?}",
                            self.frame_counter,
                            fam,
                            hw_st,
                            is_hw_ver,
                            self.target_unknown,
                            self.is_building,
                            self.flashing_in_progress,
                            self.debug_execution_state,
                            self.active_probe.as_ref().map(|p| p.description.as_str()),
                            bld_r,
                            dbg_r,
                            run_r,
                            flsh_r
                        );
                        core_transport::log_hardware_event("GATE", "EVALUATION", &log_msg);
                        eprintln!("{}", log_msg);
                    }

                    // Unified Connect to Any Microcontroller
                    if crate::icons::icon_button(
                        ui,
                        crate::icons::IconKind::Sync,
                        Some("Connect"),
                        "Scan & connect to any plugged-in microcontroller (SWD/JTAG, UART Bootloader, USB-CDC)",
                    )
                    .clicked()
                    {
                        self.trigger_connect();
                    }

                    // Build & Cancel Build
                    if self.is_building {
                        let elapsed = self.build_start_time.map(|t| t.elapsed().as_secs_f32()).unwrap_or(0.0);
                        ui.colored_label(MatteBlackTheme::ACCENT_TEXT, format!("Building ({:.1}s)...", elapsed));
                        if crate::icons::icon_button(ui, crate::icons::IconKind::Stop, Some("Cancel Build"), "Terminate the running build process tree").clicked() {
                            self.trigger_cancel_build();
                        }
                    } else {
                        let build_reason = self.build_disabled_reason();
                        let tip = build_reason.as_deref().unwrap_or("Compile and link target firmware (Ctrl+B)");
                        if crate::icons::icon_button_enabled(ui, crate::icons::IconKind::Build, build_reason.is_none(), Some("Build"), tip).clicked() {
                            self.trigger_build();
                        }
                    }

                    // Debug & Stop Debug
                    if self.debug_execution_state != "Disconnected" {
                        if crate::icons::icon_button(ui, crate::icons::IconKind::Stop, Some("Stop Debug"), "Stop active debug session and release probe").clicked() {
                            self.debug_stop_session();
                        }
                    } else {
                        let debug_reason = self.debug_disabled_reason();
                        let tip = debug_reason.as_deref().unwrap_or("Launch Debug Session (F11)");
                        if crate::icons::icon_button_enabled(ui, crate::icons::IconKind::Bug, debug_reason.is_none(), Some("Debug"), tip).clicked() {
                            self.trigger_debug();
                        }
                    }

                    // Run Button
                    let run_reason = self.run_disabled_reason();
                    let run_tip = run_reason.as_deref().unwrap_or("Build -> Flash -> Reset -> Open Monitor (Ctrl+F5)");
                    if crate::icons::icon_button_enabled(ui, crate::icons::IconKind::Play, run_reason.is_none(), Some("Run"), run_tip).clicked() {
                        self.trigger_run();
                    }

                    ui.separator();

                    // Flash Button
                    let flash_reason = self.flash_disabled_reason();
                    let flash_tip = flash_reason.as_deref().unwrap_or("Program target flash via probe or UART bootloader (F5)");
                    if crate::icons::icon_button_enabled(ui, crate::icons::IconKind::Flash, flash_reason.is_none(), Some("Flash"), flash_tip).clicked() {
                        self.trigger_flash();
                    }

                    ui.separator();

                    if crate::icons::icon_button(ui, crate::icons::IconKind::Reset, Some("Reset"), "Force reset debug & build state if stuck or frozen").clicked() {
                        self.force_reset_debug_state();
                    }

                    ui.separator();

                    let toolchain_hint = self.active_project_toolchain_hint();
                    ui.checkbox(&mut self.use_local_toolchain, "Local toolchain")
                        .on_hover_text(format!("If {} is found on PATH, build locally without Docker", toolchain_hint));

                    ui.separator();

                    // Probe Selector (Anti-fabricated data: shows "No probe detected" if not attached)
                    let probe_label = if let Some(ref p) = self.active_probe {
                        format!("🔌 {}", p.description)
                    } else if let Some(p) = self.available_probes.first() {
                        format!("🔌 {}", p.description)
                    } else {
                        "🔌 No probe detected".into()
                    };
                    ui.colored_label(
                        if self.active_probe.is_some() || !self.available_probes.is_empty() { MatteBlackTheme::OK_TEXT } else { MatteBlackTheme::TEXT_1 },
                        probe_label,
                    );

                    if self.active_probe.is_some()
                        && crate::icons::icon_button(ui, crate::icons::IconKind::NoConnect, Some("Detach"), "Safely release probe and serial handles before unplugging").clicked()
                    {
                        self.trigger_detach();
                    }

                    // Target MCU
                    let target_name = self.active_project.as_ref()
                        .map(|p| p.target.part_number.clone())
                        .unwrap_or_else(|| "No Target".into());
                    ui.colored_label(MatteBlackTheme::TEXT_1, format!("🎯 Target: {}", target_name));

                    if let Some(ref cw) = self.clone_warning {
                        ui.colored_label(MatteBlackTheme::WARN, format!("⚠ {}", cw));
                    }

                    // Perspective Switcher on Right Edge
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let perspectives = [
                            (Perspective::ReverseEngineering, "ASS"),
                            (Perspective::Monitor, "📈 Monitor"),
                            (Perspective::DeviceConfig, "📌 Config"),
                            (Perspective::Debug, "🐞 Debug"),
                            (Perspective::Develop, "💻 Develop"),
                        ];

                        for (p, label) in perspectives {
                            let is_selected = self.active_perspective == p;
                            let text = if is_selected {
                                egui::RichText::new(label).color(MatteBlackTheme::SELECTION_FG).strong()
                            } else {
                                egui::RichText::new(label).color(MatteBlackTheme::TEXT_1)
                            };

                            let resp = ui.selectable_label(is_selected, text);
                            let resp = if p == Perspective::ReverseEngineering {
                                resp.on_hover_text("Assembly / Disassembly")
                            } else {
                                resp
                            };
                            if is_selected && ui.is_rect_visible(resp.rect) {
                                let indicator = egui::Rect::from_min_max(
                                    egui::pos2(resp.rect.left(), resp.rect.bottom() - 2.0),
                                    resp.rect.right_bottom(),
                                );
                                ui.painter().rect_filled(indicator, egui::CornerRadius::ZERO, MatteBlackTheme::ACCENT);
                            }
                            if resp.clicked() {
                                self.active_perspective = p;
                            }
                        }
                    });
                });
            });

            // 2b. Hardware Driver Missing Banner (shown if an unconfigured USB serial adapter is detected)
            let missing_driver = self.detected_serial_bridges.iter().find_map(|dev| {
                if let core_serial::bridge::VcpDeviceStatus::DriverMissing {
                    chip_family,
                    installer,
                    ..
                } = dev
                {
                    Some((*chip_family, installer.clone()))
                } else {
                    None
                }
            });

            if let Some((family, installer)) = missing_driver {
                let base_dir = core_toolchain::BundledToolchainManager::base_app_dir();
                let is_bundled = installer.is_bundled_and_valid(&base_dir);

                TopBottomPanel::top("workbench_driver_missing_banner")
                .exact_height(28.0)
                .frame(
                    egui::Frame::NONE
                        .fill(MatteBlackTheme::STATUS_ERROR_BG)
                        .stroke(Stroke::new(1.0_f32, MatteBlackTheme::STATUS_ERROR_BORDER))
                        .inner_margin(4.0),
                )
                .show(ctx, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        let notice = if is_bundled {
                            format!("⚠ Unconfigured {} USB serial adapter detected (No COM port driver bound).", family.display_name())
                        } else {
                            format!("⚠ Unconfigured {} USB serial adapter detected (Manual driver download required).", family.display_name())
                        };
                        ui.colored_label(MatteBlackTheme::STATUS_ERROR_TEXT, notice);

                        let button_text = if is_bundled {
                            "📦 Install Bundled Driver"
                        } else {
                            "🌐 Open Vendor Download Page"
                        };

                        if ui.button(button_text).on_hover_text("View driver setup details and vendor download page").clicked() {
                            self.active_driver_installer_modal = Some(installer);
                        }
                    });
                });
            }
        } // End of IDE Mode toolbar & banners

        // 2.1 PCB Workbench Toolbar (PCB Design Mode Only)
        if self.active_workspace_mode == core_project::WorkspaceMode::PcbDesign {
            TopBottomPanel::top("pcb_main_toolbar")
                .min_height(Theme::TOOLBAR_HEIGHT)
                .frame(
                    egui::Frame::NONE
                        .fill(Theme::panel_bg())
                        .inner_margin(egui::Margin::symmetric(6, 4))
                        .stroke(Stroke::new(1.0_f32, Theme::border())),
                )
                .show(ctx, |ui| {
                    let mcu_cfg = self.simulation_view_state.find_mcu_config();
                    crate::views::pcb_view::PcbView::render_toolbar(
                        ui,
                        &mut self.pcb_view_state,
                        &mut self.simulation_view_state,
                        mcu_cfg.as_ref(),
                    );
                });
        }

        // 3. Status Bar (Isolated per mode — removed from IDE & Simulation per user request)
        match self.active_workspace_mode {
            core_project::WorkspaceMode::Ide | core_project::WorkspaceMode::Simulation => {}
            core_project::WorkspaceMode::PcbDesign => {
                TopBottomPanel::bottom("pcb_status_bar")
                    .exact_height(Theme::STATUS_BAR_HEIGHT)
                    .frame(
                        egui::Frame::NONE
                            .fill(Theme::panel_bg())
                            .stroke(Stroke::new(1.0_f32, Theme::border())),
                    )
                    .show(ctx, |ui| {
                        crate::views::pcb_view::PcbView::render_status_bar(
                            ui,
                            &mut self.pcb_view_state,
                        );
                    });
            }
        }

        // 4. Central Docking Workbench or Circuit Simulation Canvas
        CentralPanel::default()
            .frame(egui::Frame::NONE.fill(Theme::window_bg()))
            .show(ctx, |ui| match self.active_workspace_mode {
                core_project::WorkspaceMode::Simulation => {
                    crate::views::simulation_view::SimulationView::render(
                        ui,
                        &mut self.simulation_view_state,
                    );
                    if self.simulation_view_state.switch_to_pcb_requested {
                        self.simulation_view_state.switch_to_pcb_requested = false;
                        let mcu_cfg = self.simulation_view_state.find_mcu_config();
                        let report = core_pcb::sync_schematic_to_board_checked(
                            &self.simulation_view_state.schematic,
                            &mut self.pcb_view_state.board,
                            mcu_cfg.as_ref(),
                        );
                        self.pcb_view_state.needs_auto_fit = true;
                        self.pcb_view_state.last_sync_report = Some(report);
                        self.active_workspace_mode = core_project::WorkspaceMode::PcbDesign;
                    }
                }
                core_project::WorkspaceMode::Ide => {
                    let mut dock_state = self
                        .dock_states
                        .remove(&self.active_perspective)
                        .unwrap_or_else(WorkbenchDockStates::develop);

                    let mut viewer = WorkbenchTabViewer { app: self };
                    egui_dock::DockArea::new(&mut dock_state)
                        .style(Theme::dock_style(ctx))
                        .show(ctx, &mut viewer);

                    self.dock_states.insert(self.active_perspective, dock_state);
                }
                core_project::WorkspaceMode::PcbDesign => {
                    let mcu_cfg = self.simulation_view_state.find_mcu_config();
                    crate::views::pcb_view::PcbView::render(
                        ui,
                        &mut self.pcb_view_state,
                        &mut self.simulation_view_state,
                        mcu_cfg.as_ref(),
                    );
                }
            });

        // 4.5 Requirements, traceability, and electrical-rules checks windows.
        crate::views::checks_view::ChecksView::integrate(self, ctx);

        // 5. Vendor Driver Installer Modal (if requested)
        if let Some(installer) = self.active_driver_installer_modal.clone() {
            let base_dir = core_toolchain::BundledToolchainManager::base_app_dir();
            let is_bundled = installer.is_bundled_and_valid(&base_dir);
            let mut close_modal = false;

            egui::Window::new(format!("Vendor Driver Setup: {}", installer.vendor_name))
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .fixed_size(egui::vec2(580.0, 420.0))
                .show(ctx, |ui| {
                    ui.vertical(|ui| {
                        ui.heading(format!("Driver Setup for {}", installer.chip_family.display_name()));
                        ui.add_space(8.0);
                        ui.label(format!("Vendor: {}", installer.vendor_name));
                        ui.horizontal(|ui| {
                            ui.label("Official Vendor Portal:");
                            if ui.link(&installer.official_url).clicked() {
                                #[cfg(target_os = "windows")]
                                let _ = std::process::Command::new("cmd").args(["/c", "start", "", &installer.official_url]).spawn();
                            }
                        });
                        ui.add_space(6.0);

                        if is_bundled {
                            ui.colored_label(MatteBlackTheme::OK, "● Driver installer package is bundled locally with Embedded Studio.");
                        } else {
                            ui.colored_label(
                                MatteBlackTheme::WARN,
                                "○ Vendor Distribution Policy: Due to manufacturer licensing and redistribution terms, this installer is not pre-bundled. Please download it directly from the vendor's official portal.",
                            );
                        }

                        ui.add_space(8.0);
                        ui.separator();
                        ui.colored_label(MatteBlackTheme::TEXT_2, "Vendor Terms & License Information:");

                        let license_text = std::fs::read_to_string(&installer.license_rel_path)
                            .unwrap_or_else(|_| installer.license_summary.clone());

                        egui::ScrollArea::vertical().max_height(140.0).show(ui, |ui| {
                            ui.monospace(&license_text);
                        });

                        ui.separator();
                        ui.horizontal(|ui| {
                            if is_bundled {
                                if ui.button("✔ Accept Terms & Run Bundled Installer").clicked() {
                                    let full_installer_path = installer.resolve_installer_path(&base_dir);
                                    let _ = std::process::Command::new(&full_installer_path).spawn();
                                    close_modal = true;
                                }
                            } else {
                                if ui.button("🌐 Open Official Vendor Download Page").clicked() {
                                    #[cfg(target_os = "windows")]
                                    let _ = std::process::Command::new("cmd").args(["/c", "start", "", &installer.official_url]).spawn();
                                    close_modal = true;
                                }
                            }
                            if ui.button("Close").clicked() {
                                close_modal = true;
                            }
                        });
                    });
                });

            if close_modal {
                self.active_driver_installer_modal = None;
            }
        }
    }
}
