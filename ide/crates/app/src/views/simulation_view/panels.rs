use super::*;

impl SimulationView {
    pub(super) fn render_right_panel(ui: &mut Ui, state: &mut SimulationViewState) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            // Section 1: Selected Component / Wire / Group Properties
            ui.label(RichText::new("PROPERTIES & INSPECTION").strong().color(Theme::text_primary()));
            ui.add_space(4.0);

            let multi_count = state.selected_component_ids.len() + state.selected_wire_ids.len();
            if multi_count > 1 {
                ui.group(|ui| {
                    ui.label(RichText::new("MULTI-SELECTION GROUP").strong().color(MatteBlackTheme::ACCENT_TEXT));
                    ui.label(format!("• Selected Components: {}", state.selected_component_ids.len()));
                    ui.label(format!("• Selected Wires: {}", state.selected_wire_ids.len()));
                    ui.add_space(4.0);
                    if ui.button(RichText::new("🗑 Delete Selected (Del)").color(MatteBlackTheme::ERR)).clicked() {
                        let comps: Vec<usize> = state.selected_component_ids.iter().copied().collect();
                        let wires: Vec<usize> = state.selected_wire_ids.iter().copied().collect();
                        state.schematic.remove_selection(&comps, &wires);
                        state.selected_component_ids.clear();
                        state.selected_wire_ids.clear();
                        state.selected_component_id = None;
                        state.selected_wire_id = None;
                        state.status_message = Some("Deleted selected elements.".into());
                    }
                });
            } else if let Some(wid) = state.selected_wire_id {
                ui.group(|ui| {
                    ui.label(RichText::new("SELECTED WIRE (NET INSPECTOR)").strong().color(MatteBlackTheme::ACCENT_TEXT));
                    if let Some(w) = state.schematic.wires.iter().find(|w| w.id == wid) {
                        let from_c = state.schematic.components.iter().find(|c| c.id == w.from.component_id);
                        let to_c = state.schematic.components.iter().find(|c| c.id == w.to.component_id);
                        let from_name = from_c.map(|c| format!("{}:P{}", c.ref_des, w.from.pin_id)).unwrap_or_else(|| format!("C{}:P{}", w.from.component_id, w.from.pin_id));
                        let to_name = to_c.map(|c| format!("{}:P{}", c.ref_des, w.to.pin_id)).unwrap_or_else(|| format!("C{}:P{}", w.to.component_id, w.to.pin_id));

                        ui.label(format!("Wire ID: #{}", wid));
                        ui.label(format!("Endpoints: {} ➔ {}", from_name, to_name));

                        if let Some(info) = state.get_wire_current(wid) {
                            ui.separator();
                            ui.label(RichText::new("Electrical Branch Measurements:").strong().color(Theme::text_primary()));
                            ui.label(format!("• Electrical Net: {}", info.net_name));
                            ui.colored_label(MatteBlackTheme::OK_TEXT, format!("• Measured Current: {}", info.format_current()));
                            ui.label(format!("• Raw Current: {:.6e} A", info.current_amps));
                            ui.label(format!("• Node Potential: {:.4} V", info.from_v));
                            ui.label(format!("• Current Direction: {}", info.direction_str()));
                            ui.label(format!("• Animation Speed: {:.2}x", state.animation_speed));
                        } else {
                            ui.label("No active DC operating point solution for this wire.");
                        }

                        ui.add_space(4.0);
                        if ui.button(RichText::new("🗑 Delete Wire (Del)").color(MatteBlackTheme::ERR)).clicked() {
                            state.schematic.wires.retain(|wire| wire.id != wid);
                            state.selected_wire_id = None;
                            state.selected_wire_ids.clear();
                            state.status_message = Some("Wire deleted.".into());
                        }
                    }
                });
            } else if let Some(id) = state.selected_component_id {
                let is_mcu = state.schematic.components.iter().find(|c| c.id == id).map_or(false, |c| c.kind == ComponentKind::Microcontroller);
                if is_mcu {
                    let reg = state.registry.clone();
                    if let Some(comp) = state.schematic.components.iter_mut().find(|c| c.id == id) {
                        Self::render_mcu_config_panel(ui, &reg, &mut state.export_header_text, comp);
                    }
                } else {
                    let comp = state.schematic.components.iter_mut().find(|c| c.id == id);
                    if let Some(c) = comp {
                        ui.group(|ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Reference:").strong());
                                if ui.text_edit_singleline(&mut c.ref_des).has_focus() {
                                    state.text_edit_focused = true;
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Value / Parameter:").strong());
                                let val_resp = ui.text_edit_singleline(&mut c.props.value_str);
                                if val_resp.has_focus() {
                                    state.text_edit_focused = true;
                                }
                                if val_resp.changed() {
                                    match core_simulation::units::parse_spice_unit(&c.props.value_str) {
                                        Ok(_) => {
                                            state.unit_parse_error = None;
                                        }
                                        Err(err) => {
                                            state.unit_parse_error = Some(format!("{}", err));
                                        }
                                    }
                                }
                            });

                            if let Some(ref err) = state.unit_parse_error {
                                ui.colored_label(MatteBlackTheme::ERR_TEXT, format!("❌ {}", err));
                                ui.label(RichText::new("Invalid engineering unit (e.g. 4.7k, 100n, 10u, 12V, 220). Input is preserved for editing without silent reverts.").size(10.0).color(Theme::text_disabled()));
                            } else if let Ok(val) = core_simulation::units::parse_spice_unit(&c.props.value_str) {
                                ui.colored_label(MatteBlackTheme::OK_TEXT, format!("✓ Valid Unit ({})", val));
                            }

                            if c.kind == ComponentKind::CurrentProbe {
                                ui.separator();
                                ui.label(RichText::new("CURRENT PROBE (AMMETER)").strong().color(Theme::text_primary()));
                                ui.label("Circuit Insertion: Series in-line");
                                ui.label("Burden: 0V ideal shunt ammeter (Zero circuit burden)");
                                if let Some(readout) = c.props.current_probe_readout {
                                    ui.colored_label(MatteBlackTheme::OK, format!("Measured Branch Current: {:.6} mA", readout * 1000.0));
                                } else {
                                    ui.label("Branch Current: Press '▶ Run Simulation' to measure");
                                }
                            }

                            match c.kind {
                                ComponentKind::Capacitor => {
                                    ui.horizontal(|ui| {
                                        ui.label("ESR (Ω):");
                                        let mut esr = c.props.esr_str.clone().unwrap_or_default();
                                        if ui.text_edit_singleline(&mut esr).changed() {
                                            c.props.esr_str = Some(esr);
                                        }
                                    });
                                }
                                ComponentKind::Inductor => {
                                    ui.horizontal(|ui| {
                                        ui.label("Series R (Ω):");
                                        let mut rser = c.props.r_series_str.clone().unwrap_or_default();
                                        if ui.text_edit_singleline(&mut rser).changed() {
                                            c.props.r_series_str = Some(rser);
                                        }
                                    });
                                }
                                ComponentKind::Diode => {
                                    ui.label("Physical SPICE Model:");
                                    let mut current_model = c.props.diode_model.clone().unwrap_or(DiodeModel::Switching1N4148);
                                    egui::ComboBox::from_id_salt("diode_model_picker")
                                        .selected_text(current_model.display_name())
                                        .show_ui(ui, |ui| {
                                            for m in DiodeModel::all() {
                                                if ui.selectable_value(&mut current_model, m.clone(), m.display_name()).clicked() {
                                                    c.props.value_str = m.model_name().into();
                                                    c.props.diode_model = Some(m.clone());
                                                }
                                            }
                                        });
                                    ui.label(
                                        RichText::new(format!("Typical Vf: {:.2} V", current_model.typical_forward_voltage()))
                                            .size(10.0)
                                            .color(Theme::text_disabled()),
                                    );
                                }
                                ComponentKind::DcMotor => {
                                    ui.colored_label(MatteBlackTheme::WARN, "⚠ Simplified Approximation (2nd-order RLC+Back-EMF).");
                                }
                                _ => {}
                            }

                            // Accuracy notice
                            ui.add_space(2.0);
                            ui.label(RichText::new(c.kind.accuracy_note()).size(10.0).color(Theme::text_disabled()));
                        });
                    }
                }
            } else {
                ui.label(RichText::new("No objects selected").color(Theme::text_secondary()));
                ui.label(RichText::new("Click a component or wire, or drag to marquee-select.").size(10.5).color(Theme::text_disabled()));
            }

            ui.add_space(6.0);
            egui::CollapsingHeader::new(
                RichText::new("Selection Filter")
                    .strong()
                    .color(Theme::text_primary()),
            )
            .id_salt("sim_selection_filter")
            .default_open(false)
            .show(ui, |ui| {
                Self::render_selection_filter_ui(ui, &mut state.selection_filter);
            });

            ui.add_space(6.0);
            egui::CollapsingHeader::new(
                RichText::new(format!("Components ({})", state.schematic.components.len()))
                    .strong()
                    .color(Theme::text_primary()),
            )
            .id_salt("sim_components_list")
            .default_open(true)
            .show(ui, |ui| {
                let mut select_comp: Option<usize> = None;
                for c in &state.schematic.components {
                    let is_sel = state.selected_component_id == Some(c.id);
                    let fp_hint = c
                        .props
                        .footprint_name
                        .as_deref()
                        .unwrap_or("Default");
                    let label = format!("{} — {} [{}]", c.ref_des, c.props.value_str, fp_hint);
                    if ui
                        .selectable_label(is_sel, RichText::new(label).size(11.0))
                        .clicked()
                    {
                        select_comp = Some(c.id);
                    }
                }
                if let Some(cid) = select_comp {
                    state.selected_component_id = Some(cid);
                    state.selected_component_ids.clear();
                    state.selected_wire_id = None;
                    state.selected_wire_ids.clear();
                }
            });

            if !state.show_print_frame {
                ui.add_space(10.0);
                ui.separator();

                // Section 2: Simulation Analysis Controls
                ui.label(RichText::new("ANALYSIS CONFIGURATION").strong().color(Theme::text_primary()));
            ui.add_space(4.0);

            ui.horizontal_wrapped(|ui| {
                let is_op = matches!(state.schematic.analysis, AnalysisCommand::OperatingPoint);
                if ui.selectable_label(is_op, "DC Op (.op)").clicked() {
                    state.schematic.analysis = AnalysisCommand::OperatingPoint;
                }
                let is_tran = matches!(state.schematic.analysis, AnalysisCommand::Transient { .. });
                if ui.selectable_label(is_tran, "Transient (.tran)").clicked() {
                    state.schematic.analysis = AnalysisCommand::Transient {
                        step: "10u".into(),
                        stop: "50m".into(),
                        start: None,
                        uic: false,
                    };
                }
                let is_ac = matches!(state.schematic.analysis, AnalysisCommand::AcSweep { .. });
                if ui.selectable_label(is_ac, "AC Sweep (.ac)").clicked() {
                    state.schematic.analysis = AnalysisCommand::AcSweep {
                        variation: "dec".into(),
                        points: 200,
                        start_freq: "10".into(),
                        stop_freq: "100k".into(),
                    };
                }
                let is_dc = matches!(state.schematic.analysis, AnalysisCommand::DcSweep { .. });
                if ui.selectable_label(is_dc, "DC Sweep (.dc)").clicked() {
                    state.schematic.analysis = AnalysisCommand::DcSweep {
                        source: "V1".into(),
                        start: "0".into(),
                        stop: "5".into(),
                        step: "0.1".into(),
                    };
                }
                let is_noise = matches!(state.schematic.analysis, AnalysisCommand::Noise { .. });
                if ui.selectable_label(is_noise, "Noise (.noise)").clicked() {
                    state.schematic.analysis = AnalysisCommand::Noise {
                        output_node: "out".into(),
                        input_source: "V1".into(),
                        variation: "dec".into(),
                        points: 50,
                        start_freq: "10".into(),
                        stop_freq: "100k".into(),
                    };
                }
                let is_temp = matches!(state.schematic.analysis, AnalysisCommand::TempSweep { .. });
                if ui.selectable_label(is_temp, "Temp (.temp)").clicked() {
                    state.schematic.analysis = AnalysisCommand::TempSweep {
                        temps_c: vec![-40.0, 25.0, 85.0],
                    };
                }
            });

            match &mut state.schematic.analysis {
                AnalysisCommand::OperatingPoint => {
                    ui.label("Calculates steady-state DC node voltages and source currents.");
                }
                AnalysisCommand::Transient { step, stop, uic, .. } => {
                    ui.horizontal(|ui| {
                        ui.label("Time Step:");
                        if ui.text_edit_singleline(step).has_focus() {
                            state.text_edit_focused = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("Stop Time:");
                        if ui.text_edit_singleline(stop).has_focus() {
                            state.text_edit_focused = true;
                        }
                    });
                    ui.checkbox(uic, "Use Initial Conditions (UIC)");
                }
                AnalysisCommand::AcSweep { points, start_freq, stop_freq, .. } => {
                    ui.horizontal(|ui| {
                        ui.label("Points/Decade:");
                        ui.add(egui::DragValue::new(points).range(10..=1000));
                    });
                    ui.horizontal(|ui| {
                        ui.label("Start Freq (Hz):");
                        if ui.text_edit_singleline(start_freq).has_focus() {
                            state.text_edit_focused = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("Stop Freq (Hz):");
                        if ui.text_edit_singleline(stop_freq).has_focus() {
                            state.text_edit_focused = true;
                        }
                    });
                }
                AnalysisCommand::DcSweep { source, start, stop, step } => {
                    ui.horizontal(|ui| {
                        ui.label("Source:");
                        if ui.text_edit_singleline(source).has_focus() {
                            state.text_edit_focused = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("Start / Stop / Step:");
                        if ui.text_edit_singleline(start).has_focus() {
                            state.text_edit_focused = true;
                        }
                        if ui.text_edit_singleline(stop).has_focus() {
                            state.text_edit_focused = true;
                        }
                        if ui.text_edit_singleline(step).has_focus() {
                            state.text_edit_focused = true;
                        }
                    });
                }
                AnalysisCommand::Noise { output_node, input_source, start_freq, stop_freq, .. } => {
                    ui.label(format!("Noise V({output_node}) / {input_source}: {start_freq}..{stop_freq} Hz"));
                }
                AnalysisCommand::TransferFunction { output_node, input_source } => {
                    ui.label(format!("DC Transfer Function: V({output_node}) / {input_source}"));
                }
                AnalysisCommand::Fourier { fund_freq, output_node, .. } => {
                    ui.label(format!("Fourier harmonics of V({output_node}) at {fund_freq} Hz"));
                }
                AnalysisCommand::Measure { expr, .. } => {
                    ui.label(format!("Measure expression: {expr}"));
                }
                AnalysisCommand::TempSweep { temps_c } => {
                    ui.label(format!("Temperature corners (°C): {:?}", temps_c));
                }
            }

            ui.add_space(10.0);
            ui.separator();

            // Section 3: Live Simulation Results
            ui.label(RichText::new("SIMULATION OUTPUT & WAVEFORMS").strong().color(Theme::text_primary()));
            ui.add_space(4.0);

            if let Some(ref err) = state.simulation_error {
                ui.colored_label(MatteBlackTheme::ERR, format!("❌ Error: {}", err));
            } else if let Some(ref out) = state.simulation_output {
                match out {
                    SimulationOutput::DcOp(dc) => {
                        ui.label(RichText::new("DC Node Voltages:").strong().color(MatteBlackTheme::ACCENT_TEXT));
                        let mut nodes: Vec<_> = dc.node_voltages.iter().collect();
                        nodes.sort_by_key(|(k, _)| k.to_string());
                        for (node, val) in nodes {
                            ui.label(format!("• Node {}: {:.6} V", node, val));
                        }

                        if !dc.branch_currents.is_empty() {
                            ui.add_space(4.0);
                            ui.label(RichText::new("Branch Currents:").strong().color(MatteBlackTheme::ACCENT_TEXT));
                            for (src, val) in &dc.branch_currents {
                                ui.label(format!("• I({}): {:.6} mA", src, val * 1000.0));
                            }
                        }
                    }
                    SimulationOutput::Transient(tran) => {
                        ui.label(format!("Time Points: {} samples", tran.time_points.len()));
                        Self::render_waveform_plot(ui, &tran.time_points, &tran.traces, "Time (s)", "Voltage (V)");
                    }
                    SimulationOutput::AcSweep(ac) => {
                        ui.label(format!("Frequency Points: {} samples", ac.freq_points.len()));
                        Self::render_waveform_plot(ui, &ac.freq_points, &ac.traces, "Frequency (Hz)", "Response (dB / V)");
                    }
                }
            } else {
                ui.label(RichText::new("No simulation run yet. Press '▶ Run Simulation' to execute.").color(Theme::text_disabled()));
            }
            } // end if !state.show_print_frame
        });
    }

    pub(super) fn render_waveform_plot(
        ui: &mut Ui,
        x_points: &[f64],
        traces: &HashMap<String, Vec<f64>>,
        x_label: &str,
        y_label: &str,
    ) {
        if x_points.is_empty() || traces.is_empty() {
            ui.label("No waveform data available.");
            return;
        }

        let plot_size = vec2(ui.available_width() - 8.0, 180.0);
        let (rect, _) = ui.allocate_exact_size(plot_size, Sense::hover());
        let painter = ui.painter_at(rect);

        // Plot frame
        painter.rect_filled(rect, CornerRadius::same(3), Theme::panel_bg());
        painter.rect_stroke(
            rect,
            CornerRadius::same(3),
            Stroke::new(1.0_f32, Theme::border()),
            egui::StrokeKind::Outside,
        );

        let (Some(&min_x), Some(&max_x)) = (x_points.first(), x_points.last()) else {
            return;
        };
        let range_x = (max_x - min_x).max(1e-12);

        // Find min and max Y across all traces
        let mut min_y = f64::INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for pts in traces.values() {
            for &v in pts {
                if v < min_y {
                    min_y = v;
                }
                if v > max_y {
                    max_y = v;
                }
            }
        }
        if min_y.is_infinite() || max_y.is_infinite() {
            min_y = 0.0;
            max_y = 1.0;
        }
        let range_y = (max_y - min_y).max(1e-12);

        let colors = [
            MatteBlackTheme::ACCENT,
            MatteBlackTheme::OK,
            MatteBlackTheme::WARN,
            MatteBlackTheme::INFO,
        ];

        let mut color_idx = 0;
        for (name, pts) in traces {
            let trace_color = colors[color_idx % colors.len()];
            color_idx += 1;

            let n = pts.len().min(x_points.len());
            let mut line_points = Vec::with_capacity(n);
            for i in 0..n {
                let px = rect.min.x
                    + ((x_points[i] - min_x) / range_x) as f32 * (rect.width() - 20.0)
                    + 10.0;
                let py = rect.max.y
                    - ((pts[i] - min_y) / range_y) as f32 * (rect.height() - 20.0)
                    - 10.0;
                line_points.push(pos2(px, py));
            }

            for seg in line_points.windows(2) {
                painter.line_segment([seg[0], seg[1]], Stroke::new(1.5_f32, trace_color));
            }

            // Legend label
            painter.text(
                pos2(
                    rect.min.x + 10.0 + (color_idx as f32 * 50.0),
                    rect.min.y + 6.0,
                ),
                Align2::LEFT_TOP,
                name,
                egui::FontId::proportional(10.0),
                trace_color,
            );
        }

        // Axes labels
        painter.text(
            pos2(rect.center().x, rect.max.y - 2.0),
            Align2::CENTER_BOTTOM,
            x_label,
            egui::FontId::proportional(9.0),
            Theme::text_disabled(),
        );
        painter.text(
            pos2(rect.min.x + 4.0, rect.min.y + 6.0),
            Align2::LEFT_TOP,
            y_label,
            egui::FontId::proportional(9.0),
            Theme::text_disabled(),
        );
    }

    pub(super) fn render_netlist_modal(ui: &mut Ui, state: &mut SimulationViewState) {
        let mut open = state.show_netlist_modal;
        egui::Window::new("Generated SPICE Netlist")
            .open(&mut open)
            .default_width(520.0)
            .default_height(400.0)
            .show(ui.ctx(), |ui| {
                ui.label("Actual netlist dispatched to ngspice engine:");
                ui.separator();
                let netlist = state.schematic.generate_netlist();
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut netlist.as_str())
                            .font(egui::TextStyle::Monospace)
                            .desired_width(f32::INFINITY),
                    );
                });
            });
        state.show_netlist_modal = open;
    }

    pub(super) fn render_validation_modal(ui: &mut Ui, state: &mut SimulationViewState) {
        let mut open = state.show_validation_modal;
        egui::Window::new("Known-Answer Validation Results (Textbook Test Cases)")
            .open(&mut open)
            .default_width(650.0)
            .default_height(350.0)
            .show(ui.ctx(), |ui| {
                ui.label(RichText::new("Textbook-Verified Numerical Accuracy").strong().color(Theme::text_primary()));
                ui.label("Every test asserts simulated SPICE output against closed-form analytic equations.");
                ui.separator();

                egui::Grid::new("val_grid").striped(true).show(ui, |ui| {
                    ui.label(RichText::new("Test Circuit").strong());
                    ui.label(RichText::new("Formula").strong());
                    ui.label(RichText::new("Expected").strong());
                    ui.label(RichText::new("Simulated").strong());
                    ui.label(RichText::new("Error %").strong());
                    ui.label(RichText::new("Status").strong());
                    ui.end_row();

                    for v in &state.validation_results {
                        ui.label(&v.name);
                        ui.label(&v.formula);
                        ui.label(format!("{:.4} {}", v.expected_value, v.unit));
                        ui.label(format!("{:.4} {}", v.simulated_value, v.unit));
                        ui.label(format!("{:.4}%", v.error_pct));
                        if v.passed {
                            ui.colored_label(MatteBlackTheme::OK, "PASS ✓");
                        } else {
                            ui.colored_label(MatteBlackTheme::ERR, "FAIL ✗");
                        }
                        ui.end_row();
                    }
                });
            });
        state.show_validation_modal = open;
    }

    pub(super) fn render_export_modal(ui: &mut Ui, state: &mut SimulationViewState) {
        let mut is_open = state.export_header_text.is_some();
        if is_open {
            egui::Window::new("Generated C Configuration Header")
                .open(&mut is_open)
                .default_width(620.0)
                .default_height(420.0)
                .show(ui.ctx(), |ui| {
                    ui.label(
                        RichText::new(
                            "C Configuration Header (Ready to copy into firmware project):",
                        )
                        .strong(),
                    );
                    ui.separator();
                    if let Some(ref text) = state.export_header_text {
                        ui.horizontal(|ui| {
                            if ui.button("📋 Copy to Clipboard").clicked() {
                                ui.ctx().copy_text(text.clone());
                            }
                        });
                        ui.add_space(4.0);
                        let mut display_text = text.clone();
                        egui::ScrollArea::vertical()
                            .max_height(320.0)
                            .show(ui, |ui| {
                                ui.add(
                                    egui::TextEdit::multiline(&mut display_text)
                                        .font(egui::TextStyle::Monospace)
                                        .desired_width(f32::INFINITY),
                                );
                            });
                    }
                });
            if !is_open {
                state.export_header_text = None;
            }
        }
    }

    pub(super) fn render_mcu_config_panel(
        ui: &mut Ui,
        registry: &core_device_db::ChipFamilyRegistry,
        export_text: &mut Option<String>,
        comp: &mut SchematicComponent,
    ) {
        let mcu = comp.props.mcu_config.get_or_insert_with(McuConfig::default);

        ui.group(|ui| {
            // Target Selector & Reference Header
            ui.horizontal(|ui| {
                ui.label(RichText::new("Target MCU:").strong().color(Theme::text_primary()));

                let parts = [
                    ("STM32F401RE", "STM32F4", "STM32F401RE (Cortex-M4 84MHz)"),
                    ("ESP32", "ESP32", "ESP32 (Classic BT+BLE, Dual LX6)"),
                    ("ESP32-S2", "ESP32", "ESP32-S2 (Wi-Fi Only, No BT, USB OTG)"),
                    ("ESP32-S3", "ESP32", "ESP32-S3 (BLE 5 Only, Dual LX7)"),
                    ("ESP32-C3", "ESP32", "ESP32-C3 (BLE 5 Only, RISC-V)"),
                    ("ESP32-C6", "ESP32", "ESP32-C6 (BLE 5.3 + 802.15.4, Wi-Fi 6)"),
                    ("STM32F030R8", "STM32F0", "STM32F030R8 [Simulation Queued]"),
                    ("STM32F103C8", "STM32F1", "STM32F103C8 [Simulation Queued]"),
                    ("RP2040", "RP2040", "RP2040 [Simulation Queued]"),
                ];

                let current_label = parts
                    .iter()
                    .find(|(p, _, _)| *p == mcu.part_number.as_str())
                    .map(|(_, _, label)| *label)
                    .unwrap_or(mcu.part_number.as_str());

                egui::ComboBox::from_id_salt("mcu_part_selector")
                    .selected_text(current_label)
                    .show_ui(ui, |ui| {
                        for (part, fam, label) in parts {
                            let is_sel = mcu.part_number == part;
                            if ui.selectable_label(is_sel, label).clicked() {
                                mcu.part_number = part.to_string();
                                mcu.family_name = fam.to_string();
                                comp.props.value_str = part.to_string();
                                mcu.conflict_message = None;

                                if fam == "STM32F4" {
                                    mcu.clock_source_is_hse = false;
                                    mcu.pll_m = 16;
                                    mcu.pll_n = 336;
                                    mcu.pll_p = 4;
                                    mcu.ahb_prescaler = 1;
                                    mcu.apb1_prescaler = 2;
                                    mcu.apb2_prescaler = 1;
                                } else if fam == "ESP32" {
                                    mcu.clock_source_is_hse = false;
                                    mcu.pll_m = 1;
                                    mcu.pll_n = 6;
                                    mcu.pll_p = 1;
                                    mcu.ahb_prescaler = 1;
                                    mcu.apb1_prescaler = 3;
                                    mcu.apb2_prescaler = 3;
                                }
                            }
                        }
                    });
            });

            // If selected family is queued for simulation, show clean notice
            let is_supported = mcu.family_name == "STM32F4" || mcu.family_name == "ESP32";
            if !is_supported {
                ui.add_space(6.0);
                ui.colored_label(MatteBlackTheme::WARN, "⚠ Simulation config: queued");
                ui.label(
                    RichText::new(
                        "Detailed simulation pin mapping, clock tree modeling, and peripheral configurations \
                         for this family are queued for subsequent phases per docs/chip-queue.md.\n\
                         Currently supported for simulation: STM32F4 and ESP32 series.",
                    )
                    .size(10.5)
                    .color(Theme::text_disabled()),
                );
                return;
            }

            ui.add_space(4.0);

            // Tab Bar & Export Button
            ui.horizontal(|ui| {
                let is_pins = mcu.active_tab == McuConfigTab::Pins;
                if ui.selectable_label(is_pins, "📌 Pins").clicked() {
                    mcu.active_tab = McuConfigTab::Pins;
                }
                let is_clock = mcu.active_tab == McuConfigTab::Clock;
                if ui.selectable_label(is_clock, "⏱ Clock Tree").clicked() {
                    mcu.active_tab = McuConfigTab::Clock;
                }
                let is_periph = mcu.active_tab == McuConfigTab::Peripherals;
                if ui.selectable_label(is_periph, "📡 Peripherals").clicked() {
                    mcu.active_tab = McuConfigTab::Peripherals;
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("📋 Export Header").on_hover_text("Generate copyable C configuration header").clicked() {
                        let clock_tree = registry.get_clock_tree(&mcu.family_name, &mcu.part_number);
                        let calc = clock_tree.as_ref().map(|ct| {
                            let src = if mcu.clock_source_is_hse { ct.hse_frequency_hz } else { ct.hsi_frequency_hz };
                            ct.compute(src, mcu.pll_m, mcu.pll_n, mcu.pll_p, mcu.ahb_prescaler, mcu.apb1_prescaler, mcu.apb2_prescaler)
                        });
                        let header = registry.export_configuration_header(
                            &mcu.family_name,
                            &mcu.part_number,
                            &mcu.pin_assignments,
                            calc.as_ref(),
                        );
                        *export_text = Some(header);
                    }
                });
            });

            ui.separator();

            match mcu.active_tab {
                McuConfigTab::Pins => {
                    Self::render_mcu_pins_tab(ui, registry, mcu);
                }
                McuConfigTab::Clock => {
                    Self::render_mcu_clock_tab(ui, registry, mcu);
                }
                McuConfigTab::Peripherals => {
                    Self::render_mcu_peripherals_tab(ui, registry, mcu);
                }
            }
        });
    }

    pub(super) fn render_mcu_pins_tab(
        ui: &mut Ui,
        registry: &core_device_db::ChipFamilyRegistry,
        mcu: &mut McuConfig,
    ) {
        let pins = registry.get_pins(&mcu.family_name, &mcu.part_number);

        ui.horizontal(|ui| {
            // Quick test trigger for known-answer check 2:
            if ui
                .button("⚡ Test PA2 & PD5 USART2_TX Conflict")
                .on_hover_text("Assigns USART2_TX to PA2 then attempts to assign to PD5")
                .clicked()
            {
                mcu.pin_assignments.insert("PA2".into(), "USART2_TX".into());
                let res = core_device_db::validate_pin_assignment(
                    &pins,
                    &mcu.pin_assignments,
                    "PD5",
                    "USART2_TX",
                );
                if let Err(e) = res {
                    mcu.conflict_message = Some(e);
                }
            }

            if ui.button("↺ Reset Pins").clicked() {
                mcu.pin_assignments.clear();
                mcu.conflict_message = None;
            }

            ui.label(format!("Assigned: {} pins", mcu.pin_assignments.len()));
        });

        // Display Conflict Alert if any
        if let Some(ref conflict) = mcu.conflict_message {
            ui.add_space(4.0);
            egui::Frame::NONE
                .fill(MatteBlackTheme::STATUS_ERROR_BG)
                .stroke(Stroke::new(1.0_f32, MatteBlackTheme::STATUS_ERROR_BORDER))
                .inner_margin(6.0)
                .corner_radius(CornerRadius::same(4))
                .show(ui, |ui| {
                    ui.colored_label(
                        MatteBlackTheme::STATUS_ERROR_TEXT,
                        format!("❌ {}", conflict),
                    );
                });
            ui.add_space(4.0);
        }

        ui.separator();

        egui::ScrollArea::vertical()
            .max_height(300.0)
            .show(ui, |ui| {
                egui::Grid::new("pins_table")
                    .striped(true)
                    .min_col_width(70.0)
                    .show(ui, |ui| {
                        ui.label(RichText::new("Pin").strong());
                        ui.label(RichText::new("Pos").strong());
                        ui.label(RichText::new("Default").strong());
                        ui.label(RichText::new("Alternate Function Assignment").strong());
                        ui.end_row();

                        for p in &pins {
                            ui.label(RichText::new(&p.pin_name).strong());
                            ui.label(format!("{}", p.package_position));
                            ui.label(&p.default_function);

                            let pin_upper = p.pin_name.to_ascii_uppercase();
                            let def_upper = p.default_function.to_ascii_uppercase();
                            let is_ground = pin_upper.starts_with("VSS")
                                || pin_upper.contains("GND")
                                || def_upper.contains("GROUND");
                            let is_power = !is_ground
                                && (pin_upper.starts_with("VDD")
                                    || pin_upper.starts_with("VCC")
                                    || pin_upper == "VBAT"
                                    || pin_upper == "VREF+"
                                    || def_upper.contains("POWER"));
                            let is_boot = pin_upper.starts_with("BOOT");
                            let is_reset = pin_upper == "NRST"
                                || pin_upper == "RESET"
                                || pin_upper == "RST"
                                || pin_upper == "EN";

                            if is_ground {
                                ui.colored_label(MatteBlackTheme::TEXT_2, "⏚ Ground (Standalone)");
                            } else if is_power {
                                let rail = mcu
                                    .pin_assignments
                                    .entry(p.pin_name.clone())
                                    .or_insert_with(|| "Power (+3.3V)".into());
                                ui.horizontal(|ui| {
                                    ui.colored_label(MatteBlackTheme::WARN_TEXT, "⚡ Power:");
                                    ui.add(
                                        egui::TextEdit::singleline(rail)
                                            .desired_width(110.0)
                                            .hint_text("e.g. +3.3V"),
                                    );
                                });
                            } else if is_boot {
                                ui.colored_label(
                                    MatteBlackTheme::TEXT_1,
                                    "🥾 Boot Pin (Standalone)",
                                );
                            } else if is_reset {
                                ui.colored_label(
                                    MatteBlackTheme::TEXT_1,
                                    "↺ Reset Pin (Standalone)",
                                );
                            } else {
                                let current_func = mcu
                                    .pin_assignments
                                    .get(&p.pin_name)
                                    .cloned()
                                    .unwrap_or_else(|| "GPIO (Digital)".into());

                                egui::ComboBox::from_id_salt(format!("pin_af_{}", p.pin_name))
                                    .selected_text(&current_func)
                                    .show_ui(ui, |ui| {
                                        for base_mode in [
                                            "GPIO (Digital)",
                                            "GPIO Input",
                                            "GPIO Output",
                                            "Analog (ADC/DAC)",
                                        ] {
                                            let is_sel = current_func == base_mode;
                                            if ui.selectable_label(is_sel, base_mode).clicked() {
                                                if base_mode == "GPIO (Digital)" {
                                                    mcu.pin_assignments.remove(&p.pin_name);
                                                } else {
                                                    mcu.pin_assignments.insert(
                                                        p.pin_name.clone(),
                                                        base_mode.into(),
                                                    );
                                                }
                                                mcu.conflict_message = None;
                                            }
                                        }

                                        for af in &p.alternate_functions {
                                            let assigned_other_pin =
                                                mcu.pin_assignments.iter().find(|(k, v)| {
                                                    k.as_str() != p.pin_name.as_str()
                                                        && v.as_str() == af.function_name.as_str()
                                                });
                                            let item_label =
                                                if let Some((other_pin, _)) = assigned_other_pin {
                                                    format!(
                                                        "{} (AF{} - assigned to {})",
                                                        af.function_name, af.af_number, other_pin
                                                    )
                                                } else {
                                                    format!(
                                                        "{} (AF{} - {})",
                                                        af.function_name,
                                                        af.af_number,
                                                        af.peripheral_instance
                                                    )
                                                };

                                            let is_af_sel = current_func == af.function_name;
                                            if ui.selectable_label(is_af_sel, item_label).clicked()
                                            {
                                                let val_res =
                                                    core_device_db::validate_pin_assignment(
                                                        &pins,
                                                        &mcu.pin_assignments,
                                                        &p.pin_name,
                                                        &af.function_name,
                                                    );
                                                match val_res {
                                                    Ok(()) => {
                                                        mcu.conflict_message = None;
                                                        mcu.pin_assignments.insert(
                                                            p.pin_name.clone(),
                                                            af.function_name.clone(),
                                                        );
                                                    }
                                                    Err(err) => {
                                                        mcu.conflict_message = Some(err);
                                                    }
                                                }
                                            }
                                        }
                                    });
                            }

                            ui.end_row();
                        }
                    });
            });
    }

    pub(super) fn render_mcu_clock_tab(
        ui: &mut Ui,
        registry: &core_device_db::ChipFamilyRegistry,
        mcu: &mut McuConfig,
    ) {
        let clock_tree = registry.get_clock_tree(&mcu.family_name, &mcu.part_number);
        let Some(ct) = clock_tree else {
            ui.label("No clock tree model defined for this microcontroller.");
            return;
        };

        // Presets row
        ui.horizontal(|ui| {
            if ui
                .button("⚡ Test 128 MHz Overclock (Known-Answer 1)")
                .on_hover_text(
                    "HSI 16MHz * 8x = 128 MHz, AHB /1, APB1 /4 -> 32MHz (Exceeds 84MHz limit)",
                )
                .clicked()
            {
                mcu.clock_source_is_hse = false;
                mcu.pll_m = 1;
                mcu.pll_n = 8;
                mcu.pll_p = 1;
                mcu.ahb_prescaler = 1;
                mcu.apb1_prescaler = 4;
                mcu.apb2_prescaler = 1;
            }

            if ui
                .button("Nominal 84 MHz")
                .on_hover_text("HSE 8MHz /8 * 336 /4 = 84MHz, APB1 /2 = 42MHz")
                .clicked()
            {
                mcu.clock_source_is_hse = true;
                mcu.pll_m = 8;
                mcu.pll_n = 336;
                mcu.pll_p = 4;
                mcu.ahb_prescaler = 1;
                mcu.apb1_prescaler = 2;
                mcu.apb2_prescaler = 1;
            }
        });

        ui.add_space(4.0);

        // Clock Source
        ui.horizontal(|ui| {
            ui.label(RichText::new("Clock Source:").strong());
            let hsi_label = format!("HSI ({:.1} MHz RC)", ct.hsi_frequency_hz as f64 / 1e6);
            let hse_label = format!("HSE ({:.1} MHz OSC)", ct.hse_frequency_hz as f64 / 1e6);
            if ui.radio(!mcu.clock_source_is_hse, hsi_label).clicked() {
                mcu.clock_source_is_hse = false;
            }
            if ui.radio(mcu.clock_source_is_hse, hse_label).clicked() {
                mcu.clock_source_is_hse = true;
            }
        });

        let source_freq = if mcu.clock_source_is_hse {
            ct.hse_frequency_hz
        } else {
            ct.hsi_frequency_hz
        };

        // Prescalers and PLL controls
        ui.horizontal(|ui| {
            ui.label("PLL M (/):");
            ui.add(
                egui::DragValue::new(&mut mcu.pll_m)
                    .range(ct.pll_limits.m_min..=ct.pll_limits.m_max),
            );

            ui.label("PLL N (×):");
            ui.add(
                egui::DragValue::new(&mut mcu.pll_n)
                    .range(ct.pll_limits.n_min..=ct.pll_limits.n_max),
            );

            ui.label("PLL P (/):");
            egui::ComboBox::from_id_salt("pll_p_combo")
                .selected_text(format!("/{}", mcu.pll_p))
                .show_ui(ui, |ui| {
                    for opt in &ct.pll_limits.p_options {
                        if ui
                            .selectable_value(&mut mcu.pll_p, *opt, format!("/{}", opt))
                            .clicked()
                        {}
                    }
                });
        });

        ui.horizontal(|ui| {
            ui.label("AHB Div:");
            egui::ComboBox::from_id_salt("ahb_combo")
                .selected_text(format!("/{}", mcu.ahb_prescaler))
                .show_ui(ui, |ui| {
                    for opt in &ct.ahb_prescalers {
                        if ui
                            .selectable_value(&mut mcu.ahb_prescaler, *opt, format!("/{}", opt))
                            .clicked()
                        {}
                    }
                });

            ui.label("APB1 Div (Low-Speed):");
            egui::ComboBox::from_id_salt("apb1_combo")
                .selected_text(format!("/{}", mcu.apb1_prescaler))
                .show_ui(ui, |ui| {
                    for opt in &ct.apb1_prescalers {
                        if ui
                            .selectable_value(&mut mcu.apb1_prescaler, *opt, format!("/{}", opt))
                            .clicked()
                        {}
                    }
                });

            ui.label("APB2 Div (High-Speed):");
            egui::ComboBox::from_id_salt("apb2_combo")
                .selected_text(format!("/{}", mcu.apb2_prescaler))
                .show_ui(ui, |ui| {
                    for opt in &ct.apb2_prescalers {
                        if ui
                            .selectable_value(&mut mcu.apb2_prescaler, *opt, format!("/{}", opt))
                            .clicked()
                        {}
                    }
                });
        });

        // Compute live bus frequencies
        let calc = ct.compute(
            source_freq,
            mcu.pll_m,
            mcu.pll_n,
            mcu.pll_p,
            mcu.ahb_prescaler,
            mcu.apb1_prescaler,
            mcu.apb2_prescaler,
        );

        ui.separator();

        // Overall validation status badge
        if calc.overall_valid {
            egui::Frame::NONE
                .fill(MatteBlackTheme::STATUS_OK_BG)
                .stroke(Stroke::new(1.0_f32, MatteBlackTheme::STATUS_OK_BORDER))
                .inner_margin(6.0)
                .corner_radius(CornerRadius::same(4))
                .show(ui, |ui| {
                    ui.colored_label(
                        MatteBlackTheme::STATUS_OK_TEXT,
                        "● ALL BUS FREQUENCIES VALID (Within Datasheet Limits)",
                    );
                });
        } else {
            egui::Frame::NONE
                .fill(MatteBlackTheme::STATUS_ERROR_BG)
                .stroke(Stroke::new(1.0_f32, MatteBlackTheme::STATUS_ERROR_BORDER))
                .inner_margin(6.0)
                .corner_radius(CornerRadius::same(4))
                .show(ui, |ui| {
                    ui.colored_label(
                        MatteBlackTheme::STATUS_ERROR_TEXT,
                        "❌ FREQUENCY LIMIT EXCEEDED",
                    );
                    for err in &calc.error_messages {
                        ui.colored_label(MatteBlackTheme::ERR_TEXT, format!("• {}", err));
                    }
                });
        }

        ui.add_space(4.0);

        // Frequency Grid
        egui::Grid::new("clock_calc_grid")
            .striped(true)
            .min_col_width(85.0)
            .show(ui, |ui| {
                ui.label(RichText::new("Clock Domain").strong());
                ui.label(RichText::new("Computed Frequency").strong());
                ui.label(RichText::new("Datasheet Maximum").strong());
                ui.label(RichText::new("Limit Check").strong());
                ui.end_row();

                // SYSCLK
                ui.label("SYSCLK (Core):");
                ui.label(format!("{:.2} MHz", calc.sysclk_hz as f64 / 1e6));
                ui.label(format!(
                    "{:.2} MHz",
                    ct.bus_limits.max_sysclk_hz as f64 / 1e6
                ));
                if calc.sysclk_valid {
                    ui.colored_label(MatteBlackTheme::OK, "[OK]");
                } else {
                    ui.colored_label(MatteBlackTheme::ERR_TEXT, "[EXCEEDS 84 MHz LIMIT]");
                }
                ui.end_row();

                // AHB
                ui.label("AHB Bus (HCLK):");
                ui.label(format!("{:.2} MHz", calc.ahb_hz as f64 / 1e6));
                ui.label(format!("{:.2} MHz", ct.bus_limits.max_ahb_hz as f64 / 1e6));
                if calc.ahb_valid {
                    ui.colored_label(MatteBlackTheme::OK, "[OK]");
                } else {
                    ui.colored_label(MatteBlackTheme::ERR_TEXT, "[EXCEEDS 84 MHz LIMIT]");
                }
                ui.end_row();

                // APB1
                ui.label("APB1 (Low-Speed):");
                ui.label(format!("{:.2} MHz", calc.apb1_hz as f64 / 1e6));
                ui.label(format!("{:.2} MHz", ct.bus_limits.max_apb1_hz as f64 / 1e6));
                if calc.apb1_valid {
                    ui.colored_label(MatteBlackTheme::OK, "[OK <= 42 MHz]");
                } else {
                    ui.colored_label(MatteBlackTheme::ERR_TEXT, "[EXCEEDS 42 MHz LIMIT]");
                }
                ui.end_row();

                // APB2
                ui.label("APB2 (High-Speed):");
                ui.label(format!("{:.2} MHz", calc.apb2_hz as f64 / 1e6));
                ui.label(format!("{:.2} MHz", ct.bus_limits.max_apb2_hz as f64 / 1e6));
                if calc.apb2_valid {
                    ui.colored_label(MatteBlackTheme::OK, "[OK]");
                } else {
                    ui.colored_label(MatteBlackTheme::ERR_TEXT, "[EXCEEDS 84 MHz LIMIT]");
                }
                ui.end_row();
            });

        ui.add_space(4.0);
        ui.label(
            RichText::new(ct.citation)
                .size(9.5)
                .color(Theme::text_disabled()),
        );
    }

    pub(super) fn render_mcu_peripherals_tab(
        ui: &mut Ui,
        registry: &core_device_db::ChipFamilyRegistry,
        mcu: &mut McuConfig,
    ) {
        let periph = registry.get_peripheral_capabilities(&mcu.family_name, &mcu.part_number);
        let Some(p) = periph else {
            ui.label("No peripheral capability specification defined for this microcontroller.");
            return;
        };

        // Radio & Wireless Section
        ui.label(
            RichText::new("RADIO & WIRELESS CAPABILITIES")
                .strong()
                .color(Theme::text_primary()),
        );
        ui.add_space(2.0);

        match p.radio {
            RadioCapabilities::None => {
                if mcu.part_number == "ESP32-S2" {
                    egui::Frame::NONE
                        .fill(MatteBlackTheme::STATUS_ERROR_BG)
                        .stroke(Stroke::new(1.0_f32, MatteBlackTheme::STATUS_ERROR_BORDER))
                        .inner_margin(8.0)
                        .corner_radius(CornerRadius::same(4))
                        .show(ui, |ui| {
                            ui.colored_label(
                                MatteBlackTheme::STATUS_ERROR_TEXT,
                                "❌ Bluetooth: NOT SUPPORTED ON THIS SILICON",
                            );
                            ui.label(
                                RichText::new(
                                    "Hardware Notice: ESP32-S2 silicon does not include a Bluetooth or 802.15.4 radio.\n\
                                     Single-band 2.4 GHz Wi-Fi (802.11 b/g/n) only (ESP32-S2 Datasheet v1.4 §1.1).\n\
                                     Bluetooth controls and protocols are not available on this part.",
                                )
                                .size(11.0)
                                .color(Theme::text_secondary()),
                            );
                        });
                } else {
                    ui.label("No integrated wireless radio (Wired microcontroller).");
                }
            }
            RadioCapabilities::BtClassicAndBle => {
                egui::Frame::NONE
                    .fill(MatteBlackTheme::STATUS_OK_BG)
                    .stroke(Stroke::new(1.0_f32, MatteBlackTheme::STATUS_OK_BORDER))
                    .inner_margin(8.0)
                    .corner_radius(CornerRadius::same(4))
                    .show(ui, |ui| {
                        ui.colored_label(
                            MatteBlackTheme::STATUS_OK_TEXT,
                            "● Bluetooth Classic (BR/EDR) + Bluetooth Low Energy (BLE 4.2)",
                        );
                        ui.label(
                            RichText::new("Wi-Fi: 802.11 b/g/n (up to 150 Mbps) • Bluetooth: Dual-mode BR/EDR + BLE (Datasheet v4.3 §1.2)")
                                .size(11.0)
                                .color(Theme::text_secondary()),
                        );
                    });
            }
            RadioCapabilities::BleOnly => {
                egui::Frame::NONE
                    .fill(MatteBlackTheme::STATUS_OK_BG)
                    .stroke(Stroke::new(1.0_f32, MatteBlackTheme::STATUS_OK_BORDER))
                    .inner_margin(8.0)
                    .corner_radius(CornerRadius::same(4))
                    .show(ui, |ui| {
                        ui.colored_label(
                            MatteBlackTheme::STATUS_OK_TEXT,
                            "● Bluetooth 5 (BLE Only - No Bluetooth Classic)",
                        );
                        ui.label(
                            RichText::new("Wi-Fi: 802.11 b/g/n • Bluetooth: LE 5.0 with Long Range & Mesh support")
                                .size(11.0)
                                .color(Theme::text_secondary()),
                        );
                    });
            }
            RadioCapabilities::BlePlus802154 => {
                egui::Frame::NONE
                    .fill(MatteBlackTheme::STATUS_OK_BG)
                    .stroke(Stroke::new(1.0_f32, MatteBlackTheme::STATUS_OK_BORDER))
                    .inner_margin(8.0)
                    .corner_radius(CornerRadius::same(4))
                    .show(ui, |ui| {
                        ui.colored_label(
                            MatteBlackTheme::STATUS_OK_TEXT,
                            "● Bluetooth 5.3 LE + IEEE 802.15.4 (Thread / Zigbee)",
                        );
                        ui.label(
                            RichText::new("Wi-Fi: Wi-Fi 6 (802.11ax) • 802.15.4: Thread, Zigbee, Matter (ESP32-C6 Datasheet v1.0 §1.1)")
                                .size(11.0)
                                .color(Theme::text_secondary()),
                        );
                    });
            }
        }

        ui.add_space(8.0);
        ui.separator();

        // Peripheral Hardware Instances
        ui.label(
            RichText::new("ON-CHIP PERIPHERALS")
                .strong()
                .color(Theme::text_primary()),
        );
        ui.add_space(2.0);

        egui::Grid::new("periph_grid")
            .striped(true)
            .min_col_width(120.0)
            .show(ui, |ui| {
                ui.label("UART / USART:");
                ui.label(format!(
                    "{} instances ({})",
                    p.uart_count,
                    p.uart_instances.join(", ")
                ));
                ui.end_row();

                ui.label("SPI Controllers:");
                ui.label(format!(
                    "{} instances ({})",
                    p.spi_count,
                    p.spi_instances.join(", ")
                ));
                ui.end_row();

                ui.label("I2C Interfaces:");
                ui.label(format!(
                    "{} instances ({})",
                    p.i2c_count,
                    p.i2c_instances.join(", ")
                ));
                ui.end_row();

                ui.label("Analog ADC:");
                ui.label(format!(
                    "{} channels ({}-bit SAR)",
                    p.adc_channels, p.adc_resolution_bits
                ));
                ui.end_row();

                ui.label("Digital-to-Analog DAC:");
                ui.label(format!("{} channels", p.dac_channels));
                ui.end_row();

                ui.label("USB Controller:");
                ui.label(p.usb_type.display_name());
                ui.end_row();

                ui.label("Hardware Timers:");
                ui.label(format!("{} timers", p.timers_count));
                ui.end_row();
            });

        ui.add_space(4.0);
        ui.label(
            RichText::new(p.citation)
                .size(9.5)
                .color(Theme::text_disabled()),
        );
    }
}
