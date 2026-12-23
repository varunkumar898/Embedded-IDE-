use super::*;

impl SimulationView {
    pub(super) fn render_canvas(ui: &mut Ui, state: &mut SimulationViewState) {
        let (canvas_rect, response) = ui.allocate_exact_size(
            vec2(ui.available_width(), ui.available_height().max(380.0)),
            Sense::click_and_drag(),
        );
        state.last_canvas_rect = Some(canvas_rect);
        if response.clicked() || response.drag_started() {
            response.request_focus();
        }

        // Auto-run Zoom to Fit on first open
        if state.show_print_frame
            && !state.a4_sheet_fitted
            && canvas_rect.width() > 100.0
            && canvas_rect.height() > 100.0
        {
            state.fit_a4_sheet(canvas_rect);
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
                let new_zoom = (state.zoom * factor).clamp(0.15, 5.0);
                if let Some(mpos) = ui.ctx().pointer_latest_pos() {
                    let world_x = (mpos.x - canvas_rect.min.x - state.pan_offset.x) / state.zoom;
                    let world_y = (mpos.y - canvas_rect.min.y - state.pan_offset.y) / state.zoom;
                    state.pan_offset.x = mpos.x - canvas_rect.min.x - world_x * new_zoom;
                    state.pan_offset.y = mpos.y - canvas_rect.min.y - world_y * new_zoom;
                    state.zoom = new_zoom;
                } else {
                    state.zoom = new_zoom;
                }
            }
        }

        // Keyboard zoom & fit shortcuts
        if response.hovered() {
            if ui.input(|i| i.key_pressed(egui::Key::Plus) || i.key_pressed(egui::Key::Equals)) {
                state.zoom = (state.zoom * 1.15).clamp(0.15, 5.0);
            }
            if ui.input(|i| i.key_pressed(egui::Key::Minus)) {
                state.zoom = (state.zoom / 1.15).clamp(0.15, 5.0);
            }
            if ui.input(|i| i.key_pressed(egui::Key::F) || i.key_pressed(egui::Key::Home)) {
                state.zoom_to_fit(canvas_rect);
            }
            if ui.input(|i| i.key_pressed(egui::Key::Num0) || i.key_pressed(egui::Key::Num1)) {
                state.reset_zoom(canvas_rect);
            }
        }

        // Panning: middle-drag, right-drag, space+drag, or left-drag on background
        let is_space = ui.input(|i| i.key_down(egui::Key::Space));
        if response.dragged_by(egui::PointerButton::Middle)
            || response.dragged_by(egui::PointerButton::Secondary)
            || (is_space && response.dragged())
        {
            state.pan_offset += response.drag_delta();
        } else if response.dragged()
            && !response.drag_started()
            && state.active_tool == CanvasTool::Select
            && state.dragging_component_id.is_none()
            && state.dragging_label.is_none()
            && state.wiring_start_pin.is_none()
            && state.marquee_start.is_none()
        {
            state.pan_offset += response.drag_delta();
        }

        let painter = ui.painter_at(canvas_rect);
        let canvas_rect = canvas_rect.translate(Theme::delete_shake_offset(ui.ctx()));

        // Draw Canvas Background: dark backdrop outside A4 in A4 mode, clean gray canvas in Simulation
        let outer_bg = if state.show_print_frame {
            Theme::window_bg()
        } else {
            Theme::canvas_bg()
        };
        painter.rect_filled(
            canvas_rect,
            CornerRadius::same(Theme::CORNER_RADIUS),
            outer_bg,
        );
        painter.rect_stroke(
            canvas_rect,
            CornerRadius::same(Theme::CORNER_RADIUS),
            Stroke::new(1.0_f32, Theme::border()),
            egui::StrokeKind::Outside,
        );

        let pan = state.pan_offset;
        let zoom = state.zoom;
        let to_screen = |pos: Pos2| -> Pos2 {
            pos2(
                canvas_rect.min.x + pan.x + pos.x * zoom,
                canvas_rect.min.y + pan.y + pos.y * zoom,
            )
        };

        // Micro millimeter-level grid helper (fine 8px pitch, subtle gray)
        let draw_micro_grid = |grid_painter: &egui::Painter, bounds: Rect| {
            let grid_step = (8.0_f32 * zoom).clamp(6.0, 14.0);
            let stroke_micro = Stroke::new(0.45_f32, Theme::canvas_grid());
            let mut gx =
                bounds.min.x + (pan.x - (bounds.min.x - canvas_rect.min.x)).rem_euclid(grid_step);
            while gx < bounds.max.x {
                grid_painter.line_segment(
                    [pos2(gx, bounds.min.y), pos2(gx, bounds.max.y)],
                    stroke_micro,
                );
                gx += grid_step;
            }
            let start_y =
                bounds.min.y + (pan.y - (bounds.min.y - canvas_rect.min.y)).rem_euclid(grid_step);
            let mut gy = start_y;
            while gy < bounds.max.y {
                grid_painter.line_segment(
                    [pos2(bounds.min.x, gy), pos2(bounds.max.x, gy)],
                    stroke_micro,
                );
                gy += grid_step;
            }
        };

        if !state.show_print_frame {
            draw_micro_grid(&painter, canvas_rect);
        }

        // KiCad-style World-Space A4 Schematic Sheet (297:210 -> 1188x840) with 1..6, A..D & Editable Title Block
        if state.show_print_frame {
            let sheet_paper =
                Rect::from_min_max(to_screen(pos2(0.0, 0.0)), to_screen(pos2(1188.0, 840.0)));
            let sheet_rect = sheet_paper.shrink(18.0 * zoom);
            let inner_rect = sheet_rect.shrink(16.0 * zoom);

            // A4 paper sheet backdrop (clean contrast gray) & outer paper edge
            painter.rect_filled(sheet_paper, CornerRadius::ZERO, Theme::canvas_bg());
            // Micro millimeter grid strictly inside the A4 sheet (ZERO grid outside A4!)
            let sheet_clip = sheet_paper.intersect(canvas_rect);
            if sheet_clip.width() > 4.0 && sheet_clip.height() > 4.0 {
                let sheet_painter = ui.painter_at(sheet_clip);
                draw_micro_grid(&sheet_painter, sheet_clip);
            }
            painter.rect_stroke(
                sheet_paper,
                CornerRadius::ZERO,
                Stroke::new(1.0_f32, Theme::border_strong()),
                egui::StrokeKind::Outside,
            );

            if inner_rect.width() > 60.0 && inner_rect.height() > 40.0 {
                let border_red = Theme::err().gamma_multiply(0.85);
                let sheet_stroke = Stroke::new((1.1_f32 * zoom).clamp(0.7, 1.8), border_red);
                painter.rect_stroke(
                    sheet_rect,
                    CornerRadius::ZERO,
                    sheet_stroke,
                    egui::StrokeKind::Inside,
                );
                painter.rect_stroke(
                    inner_rect,
                    CornerRadius::ZERO,
                    sheet_stroke,
                    egui::StrokeKind::Inside,
                );

                // Column labels 1..6 along top & bottom margins
                let cols = 6;
                let margin_font = egui::FontId::proportional((10.5 * zoom).clamp(6.5, 13.0));
                for c in 0..cols {
                    let x0 = sheet_rect.min.x + sheet_rect.width() * (c as f32 / cols as f32);
                    let xc =
                        sheet_rect.min.x + sheet_rect.width() * ((c as f32 + 0.5) / cols as f32);
                    if c > 0 {
                        painter.line_segment(
                            [pos2(x0, sheet_rect.min.y), pos2(x0, inner_rect.min.y)],
                            sheet_stroke,
                        );
                        painter.line_segment(
                            [pos2(x0, inner_rect.max.y), pos2(x0, sheet_rect.max.y)],
                            sheet_stroke,
                        );
                    }
                    if zoom >= 0.25 {
                        let lbl = format!("{}", c + 1);
                        painter.text(
                            pos2(xc, (sheet_rect.min.y + inner_rect.min.y) * 0.5),
                            Align2::CENTER_CENTER,
                            &lbl,
                            margin_font.clone(),
                            border_red,
                        );
                        painter.text(
                            pos2(xc, (inner_rect.max.y + sheet_rect.max.y) * 0.5),
                            Align2::CENTER_CENTER,
                            &lbl,
                            margin_font.clone(),
                            border_red,
                        );
                    }
                }

                // Row labels A..D along left & right margins
                let rows = ["A", "B", "C", "D"];
                for (r, r_lbl) in rows.iter().enumerate() {
                    let y0 = sheet_rect.min.y + sheet_rect.height() * (r as f32 / 4.0);
                    let yc = sheet_rect.min.y + sheet_rect.height() * ((r as f32 + 0.5) / 4.0);
                    if r > 0 {
                        painter.line_segment(
                            [pos2(sheet_rect.min.x, y0), pos2(inner_rect.min.x, y0)],
                            sheet_stroke,
                        );
                        painter.line_segment(
                            [pos2(inner_rect.max.x, y0), pos2(sheet_rect.max.x, y0)],
                            sheet_stroke,
                        );
                    }
                    if zoom >= 0.25 {
                        painter.text(
                            pos2((sheet_rect.min.x + inner_rect.min.x) * 0.5, yc),
                            Align2::CENTER_CENTER,
                            *r_lbl,
                            margin_font.clone(),
                            border_red,
                        );
                        painter.text(
                            pos2((inner_rect.max.x + sheet_rect.max.x) * 0.5, yc),
                            Align2::CENTER_CENTER,
                            *r_lbl,
                            margin_font.clone(),
                            border_red,
                        );
                    }
                }

                // Populated bottom-right title block (4 rows, zero empty boxes)
                let tb_w = 410.0_f32 * zoom;
                let tb_h = 88.0_f32 * zoom;
                let tb_rect = Rect::from_min_size(
                    pos2(inner_rect.max.x - tb_w, inner_rect.max.y - tb_h),
                    vec2(tb_w, tb_h),
                );
                painter.rect_filled(tb_rect, CornerRadius::ZERO, Theme::panel_bg());
                painter.rect_stroke(
                    tb_rect,
                    CornerRadius::ZERO,
                    sheet_stroke,
                    egui::StrokeKind::Inside,
                );
                for row_i in 1..4 {
                    let ry = tb_rect.min.y + tb_h * (row_i as f32 / 4.0);
                    painter.line_segment(
                        [pos2(tb_rect.min.x, ry), pos2(tb_rect.max.x, ry)],
                        sheet_stroke,
                    );
                }
                if zoom >= 0.30 {
                    let f_sm = egui::FontId::proportional((8.8 * zoom).clamp(5.5, 10.5));
                    let f_title = egui::FontId::proportional((10.0 * zoom).clamp(6.0, 12.0));
                    let pad_x = 8.0 * zoom;
                    let header_text = if state.sheet_notes.trim().is_empty() {
                        format!(
                            "{}  |  Parts: {}  |  Wires: {}",
                            state.sheet_company,
                            state.schematic.components.len(),
                            state.schematic.wires.len()
                        )
                    } else {
                        format!("{}  |  {}", state.sheet_company, state.sheet_notes.trim())
                    };
                    painter.text(
                        pos2(tb_rect.min.x + pad_x, tb_rect.min.y + tb_h * 0.125),
                        Align2::LEFT_CENTER,
                        header_text,
                        f_sm.clone(),
                        Theme::text_secondary(),
                    );
                    painter.text(
                        pos2(tb_rect.min.x + pad_x, tb_rect.min.y + tb_h * 0.375),
                        Align2::LEFT_CENTER,
                        format!(
                            "Sheet: {}   |   File: {}",
                            state.sheet_id_label, state.sheet_file
                        ),
                        f_sm.clone(),
                        Theme::text_secondary(),
                    );
                    painter.text(
                        pos2(tb_rect.min.x + pad_x, tb_rect.min.y + tb_h * 0.625),
                        Align2::LEFT_CENTER,
                        format!("Title: {}", state.schematic.title),
                        f_title,
                        Theme::text_primary(),
                    );
                    painter.text(
                        pos2(tb_rect.min.x + pad_x, tb_rect.min.y + tb_h * 0.875),
                        Align2::LEFT_CENTER,
                        format!(
                            "Size: A4  |  Date: {}  |  Rev: {}  |  Click to Edit",
                            state.sheet_date, state.sheet_rev
                        ),
                        f_sm,
                        Theme::icon_amber(),
                    );
                }
                if response.clicked() {
                    if let Some(pointer_pos) = response.interact_pointer_pos() {
                        if tb_rect.contains(pointer_pos) {
                            state.show_sheet_setup = true;
                        }
                    }
                }
            }
        }

        if let Some(mpos) = ui.ctx().pointer_latest_pos() {
            if canvas_rect.contains(mpos) {
                state.cursor_world = (
                    (mpos.x - canvas_rect.min.x - pan.x) / zoom,
                    (mpos.y - canvas_rect.min.y - pan.y) / zoom,
                );
                if response.clicked() {
                    state.last_click_world = state.cursor_world;
                }
            }
        }

        // Compute Pin Screen Coordinates (compact scale inside A4 Schematic Editor)
        let sym_zoom = if state.show_print_frame {
            state.zoom * 0.45
        } else {
            state.zoom
        };
        let mut pin_screen_coords: HashMap<PinAddress, Pos2> = HashMap::new();
        for c in &state.schematic.components {
            let center_screen = to_screen(pos2(c.pos_x, c.pos_y));
            let stub_ext = if c.kind == ComponentKind::Microcontroller {
                14.0 * sym_zoom
            } else {
                0.0
            };
            for p in c.pins() {
                // Apply rotation
                let rad = (c.rotation_deg as f32).to_radians();
                let rx = p.offset_x * rad.cos() - p.offset_y * rad.sin();
                let ry = p.offset_x * rad.sin() + p.offset_y * rad.cos();
                let ext_x = if rx < 0.0 {
                    -stub_ext
                } else if rx > 0.0 {
                    stub_ext
                } else {
                    0.0
                };
                let pin_screen = pos2(
                    center_screen.x + rx * sym_zoom + ext_x,
                    center_screen.y + ry * sym_zoom,
                );
                pin_screen_coords.insert(
                    PinAddress {
                        component_id: c.id,
                        pin_id: p.pin_id,
                    },
                    pin_screen,
                );
            }
        }

        // Draw Wires with Selected Color & Current-Flow Particles
        let wire_color =
            if state.show_print_frame || state.wire_color_choice != WireColorChoice::Green {
                state.wire_color_choice.color()
            } else {
                MatteBlackTheme::ACCENT
            };
        let wire_stroke = Stroke::new(
            if state.show_print_frame {
                1.6_f32
            } else {
                2.0_f32
            },
            wire_color,
        );
        let mut pin_wire_counts: HashMap<PinAddress, usize> = HashMap::new();
        for w in &state.schematic.wires {
            *pin_wire_counts.entry(w.from.clone()).or_insert(0) += 1;
            *pin_wire_counts.entry(w.to.clone()).or_insert(0) += 1;
        }
        let should_animate = state.is_simulating || state.animate_current_flow;
        if should_animate {
            let dt = if let Some(last) = state.last_frame_instant {
                std::time::Instant::now()
                    .duration_since(last)
                    .as_secs_f32()
                    .min(0.05)
            } else {
                0.016
            };
            state.last_frame_instant = Some(std::time::Instant::now());
            state.animation_phase =
                (state.animation_phase + dt * state.animation_speed * 1.5) % 1.0;
        } else {
            state.last_frame_instant = None;
        }

        let has_sim = state.simulation_output.is_some();

        let mut clicked_wire_id: Option<usize> = None;
        let mouse_pos = ui.ctx().pointer_latest_pos();

        for w in &state.schematic.wires {
            if let (Some(&p1), Some(&p2)) =
                (pin_screen_coords.get(&w.from), pin_screen_coords.get(&w.to))
            {
                let wp_screen: Vec<Pos2> = w
                    .waypoints
                    .iter()
                    .map(|&(wx, wy)| to_screen(pos2(wx, wy)))
                    .collect();
                let pts = orthogonal_wire_points(p1, &wp_screen, p2);
                let mid = pts.get(1).copied().unwrap_or(pos2(p2.x, p1.y));
                let is_wire_sel =
                    state.selected_wire_id == Some(w.id) || state.selected_wire_ids.contains(&w.id);
                let is_net_hi = state.highlighted_net.as_ref().is_some_and(|hn| {
                    state
                        .schematic
                        .resolve_nets()
                        .get(&w.from)
                        .is_some_and(|wn| wn == hn)
                });

                let stroke = if is_wire_sel || is_net_hi {
                    Stroke::new(3.0_f32, MatteBlackTheme::WARN)
                } else {
                    wire_stroke
                };

                // Check hit testing for click selection on wire
                if let Some(mpos) = mouse_pos {
                    if response.clicked()
                        && pts
                            .windows(2)
                            .any(|seg| dist_to_segment(mpos, seg[0], seg[1]) <= 6.0)
                    {
                        clicked_wire_id = Some(w.id);
                    }
                }

                // Draw strictly horizontal/vertical wire segments
                for seg in pts.windows(2) {
                    painter.line_segment([seg[0], seg[1]], stroke);
                }

                if is_wire_sel {
                    // Selection halo
                    for seg in pts.windows(2) {
                        painter.line_segment(
                            [seg[0], seg[1]],
                            Stroke::new(6.0_f32, MatteBlackTheme::SELECTION_BG),
                        );
                    }

                    // Show inline readout badge on wire
                    if let Some(cur_info) = state.get_wire_current(w.id) {
                        let badge_text = format!("⚡ {:.3} mA ➔", cur_info.current_amps * 1000.0);
                        let badge_pos = pos2(mid.x, mid.y - 12.0);
                        painter.rect_filled(
                            Rect::from_center_size(badge_pos, vec2(80.0, 16.0)),
                            CornerRadius::same(2),
                            Theme::raised_bg(),
                        );
                        painter.rect_stroke(
                            Rect::from_center_size(badge_pos, vec2(80.0, 16.0)),
                            CornerRadius::same(2),
                            Stroke::new(1.0_f32, MatteBlackTheme::ACCENT),
                            egui::StrokeKind::Outside,
                        );
                        painter.text(
                            badge_pos,
                            Align2::CENTER_CENTER,
                            badge_text,
                            egui::FontId::proportional(10.0),
                            MatteBlackTheme::OK_TEXT,
                        );
                    }
                }

                // Animated current flow particles along wire (Simulation mode only — never in PCB Design)
                if has_sim && !state.show_print_frame {
                    let len1 = (mid - p1).length();
                    let len2 = (p2 - mid).length();
                    let total_len = len1 + len2;
                    if total_len > 10.0 {
                        let num_particles = ((total_len / 28.0).ceil() as usize).clamp(2, 6);
                        for i in 0..num_particles {
                            let frac =
                                (state.animation_phase + (i as f32 / num_particles as f32)) % 1.0;
                            let target_dist = frac * total_len;
                            let pt = if target_dist <= len1 {
                                let t = if len1 > 0.0 { target_dist / len1 } else { 0.0 };
                                p1 + (mid - p1) * t
                            } else {
                                let rem = target_dist - len1;
                                let t = if len2 > 0.0 { rem / len2 } else { 0.0 };
                                mid + (p2 - mid) * t
                            };
                            let dot_col = Theme::err().gamma_multiply(1.0 - frac * 0.85);
                            painter.circle_filled(pt, (1.6 * state.zoom).clamp(1.2, 2.6), dot_col);
                        }
                    }
                }
            }
        }

        if has_sim && should_animate {
            // Cap animation repaint rate to ~15 FPS instead of unthrottled 60-120Hz
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(66));
        }

        // Draw Net Labels (KiCad-style crisp label + underline flag) & compact 'X' for No-Connect
        for nl in &state.schematic.net_labels {
            let lp = to_screen(pos2(nl.pos_x, nl.pos_y));
            if nl.text.starts_with("NC_") {
                let sz = (4.5 * zoom).clamp(3.0, 6.0);
                let nc_stroke = Stroke::new(1.5_f32, MatteBlackTheme::ACCENT);
                painter.line_segment(
                    [pos2(lp.x - sz, lp.y - sz), pos2(lp.x + sz, lp.y + sz)],
                    nc_stroke,
                );
                painter.line_segment(
                    [pos2(lp.x - sz, lp.y + sz), pos2(lp.x + sz, lp.y - sz)],
                    nc_stroke,
                );
                continue;
            }
            let lbl_col = if state.show_print_frame {
                state.wire_color_choice.color()
            } else {
                Theme::accent_text()
            };
            let w_est = (nl.text.len() as f32 * 6.5 * zoom.clamp(0.6, 1.3)).max(22.0);
            painter.line_segment(
                [lp, pos2(lp.x + w_est, lp.y)],
                Stroke::new(1.4_f32, lbl_col),
            );
            painter.circle_filled(lp, 2.2 * zoom.clamp(0.6, 1.3), lbl_col);
            painter.text(
                pos2(lp.x + 3.0, lp.y - 3.0),
                Align2::LEFT_BOTTOM,
                &nl.text,
                egui::FontId::proportional((11.0 * zoom).clamp(7.5, 13.0)),
                lbl_col,
            );
        }

        // Draw Solid Junction Dots where 2+ wires meet at a pin
        for (p_addr, &cnt) in &pin_wire_counts {
            if cnt >= 2 {
                if let Some(&jpos) = pin_screen_coords.get(p_addr) {
                    painter.circle_filled(jpos, 3.2 * zoom.clamp(0.6, 1.4), wire_color);
                }
            }
        }

        // Live orthogonal H/V wire preview from start pin through placed corners to mouse
        if let Some(ref from_addr) = state.wiring_start_pin {
            if let Some(&p1) = pin_screen_coords.get(from_addr) {
                if let Some(hover_pos) = ui.ctx().pointer_latest_pos() {
                    let wp_screen: Vec<Pos2> = state
                        .wiring_waypoints
                        .iter()
                        .map(|&w| to_screen(w))
                        .collect();
                    let pts = orthogonal_wire_points(p1, &wp_screen, hover_pos);
                    for seg in pts.windows(2) {
                        painter.line_segment(
                            [seg[0], seg[1]],
                            Stroke::new(1.5_f32, MatteBlackTheme::WARN),
                        );
                    }
                    for &wp in &wp_screen {
                        painter.circle_filled(wp, 3.0, MatteBlackTheme::WARN);
                    }
                }
            }
        }

        // Draw Components
        let mut clicked_pin: Option<PinAddress> = None;
        let mut clicked_component_id: Option<usize> = None;

        for c in &mut state.schematic.components {
            let center_screen = to_screen(pos2(c.pos_x, c.pos_y));
            let is_selected = state.selected_component_id == Some(c.id)
                || state.selected_component_ids.contains(&c.id);

            // Bounding box computed with collision-free sizing (matches sym_zoom!)
            let (comp_w, comp_h) = if c.kind == ComponentKind::Microcontroller {
                let pins = c.pins();
                let mid = pins.len().div_ceil(2);
                let left_pins: Vec<(usize, &str)> = pins[..mid]
                    .iter()
                    .map(|p| (p.pin_id, p.name.as_str()))
                    .collect();
                let right_pins: Vec<(usize, &str)> = pins[mid..]
                    .iter()
                    .map(|p| (p.pin_id, p.name.as_str()))
                    .collect();
                let sysclk = c
                    .props
                    .mcu_config
                    .as_ref()
                    .map(|m| m.sysclk_mhz())
                    .unwrap_or(84.0);
                let layout = core_simulation::layout::SymbolLayoutEngine::layout_mcu(
                    &c.props.value_str,
                    sysclk,
                    "Protocol Output Active",
                    &left_pins,
                    &right_pins,
                );
                (layout.symbol_width, layout.symbol_height)
            } else {
                (60.0, 50.0)
            };
            let comp_size = vec2(comp_w * sym_zoom, comp_h * sym_zoom);
            let comp_rect = Rect::from_center_size(center_screen, comp_size);
            let hit_rect = comp_rect.expand(14.0);
            let drag_origin = ui.input(|i| i.pointer.press_origin()).or(mouse_pos);

            if let Some(mpos) = mouse_pos {
                if hit_rect.contains(mpos) && response.clicked() {
                    clicked_component_id = Some(c.id);
                }
            }
            if let Some(origin) = drag_origin {
                if hit_rect.contains(origin)
                    && response.drag_started_by(egui::PointerButton::Primary)
                    && state.active_tool == CanvasTool::Select
                    && state.wiring_start_pin.is_none()
                {
                    state.dragging_component_id = Some(c.id);
                    state.selected_component_id = Some(c.id);
                    if !state.selected_component_ids.contains(&c.id) {
                        state.selected_component_ids.clear();
                        state.selected_component_ids.insert(c.id);
                    }
                    state.marquee_start = None;
                    state.marquee_current = None;
                }
            }

            // Easy 1-click Drag component (or whole marquee-selected group), clamped inside A4 sheet when active
            if state.dragging_component_id == Some(c.id)
                && response.dragged_by(egui::PointerButton::Primary)
            {
                let dx = response.drag_delta().x / state.zoom;
                let dy = response.drag_delta().y / state.zoom;
                c.pos_x += dx;
                c.pos_y += dy;
                if state.show_print_frame {
                    c.pos_x = c.pos_x.clamp(24.0, 1164.0);
                    c.pos_y = c.pos_y.clamp(24.0, 816.0);
                }
            } else if let Some(drag_id) = state.dragging_component_id {
                if drag_id != c.id
                    && state.selected_component_ids.contains(&drag_id)
                    && state.selected_component_ids.contains(&c.id)
                    && response.dragged_by(egui::PointerButton::Primary)
                {
                    c.pos_x += response.drag_delta().x / state.zoom;
                    c.pos_y += response.drag_delta().y / state.zoom;
                    if state.show_print_frame {
                        c.pos_x = c.pos_x.clamp(24.0, 1164.0);
                        c.pos_y = c.pos_y.clamp(24.0, 816.0);
                    }
                }
            }
            if response.drag_stopped() && state.dragging_component_id == Some(c.id) {
                state.dragging_component_id = None;
                Theme::trigger_delete_shake(ui.ctx());
            }

            // Draw component symbol with classic warm yellow/gold schematic contrast
            let body_stroke = Stroke::new(
                if is_selected { 2.2_f32 } else { 1.6_f32 },
                if is_selected {
                    Theme::icon_cyan()
                } else {
                    Theme::warn_text()
                },
            );

            // Symbol representation
            match c.kind {
                ComponentKind::Resistor => {
                    // Classic IEEE / NI Multisim zigzag resistor symbol
                    let half_len = 15.0 * sym_zoom;
                    let amp = 5.5 * sym_zoom;
                    let horizontal = c.rotation_deg % 180 == 0;
                    let mut pts = Vec::with_capacity(9);
                    if horizontal {
                        let cx = center_screen.x;
                        let cy = center_screen.y;
                        pts.push(pos2(cx - half_len, cy));
                        pts.push(pos2(cx - half_len * 0.75, cy));
                        for i in 0..5 {
                            let x = cx - half_len * 0.55 + (i as f32) * (half_len * 1.1 / 4.0);
                            let y = cy + if i % 2 == 0 { -amp } else { amp };
                            pts.push(pos2(x, y));
                        }
                        pts.push(pos2(cx + half_len * 0.75, cy));
                        pts.push(pos2(cx + half_len, cy));
                    } else {
                        let cx = center_screen.x;
                        let cy = center_screen.y;
                        pts.push(pos2(cx, cy - half_len));
                        pts.push(pos2(cx, cy - half_len * 0.75));
                        for i in 0..5 {
                            let y = cy - half_len * 0.55 + (i as f32) * (half_len * 1.1 / 4.0);
                            let x = cx + if i % 2 == 0 { -amp } else { amp };
                            pts.push(pos2(x, y));
                        }
                        pts.push(pos2(cx, cy + half_len * 0.75));
                        pts.push(pos2(cx, cy + half_len));
                    }
                    painter.add(egui::Shape::line(pts, body_stroke));
                }
                ComponentKind::Capacitor => {
                    let h = 13.0 * sym_zoom;
                    let gap = 3.8 * sym_zoom;
                    if c.rotation_deg % 180 == 0 {
                        let x1 = center_screen.x - gap;
                        let x2 = center_screen.x + gap;
                        painter.line_segment(
                            [pos2(x1, center_screen.y - h), pos2(x1, center_screen.y + h)],
                            body_stroke,
                        );
                        painter.line_segment(
                            [pos2(x2, center_screen.y - h), pos2(x2, center_screen.y + h)],
                            body_stroke,
                        );
                    } else {
                        let y1 = center_screen.y - gap;
                        let y2 = center_screen.y + gap;
                        painter.line_segment(
                            [pos2(center_screen.x - h, y1), pos2(center_screen.x + h, y1)],
                            body_stroke,
                        );
                        painter.line_segment(
                            [pos2(center_screen.x - h, y2), pos2(center_screen.x + h, y2)],
                            body_stroke,
                        );
                    }
                }
                ComponentKind::Inductor => {
                    // Classic 4-loop coiled inductor symbol
                    let total_w = 24.0 * sym_zoom;
                    let r = total_w / 8.0;
                    let start_x = center_screen.x - total_w * 0.5;
                    let cy = center_screen.y;
                    let mut pts = Vec::with_capacity(25);
                    for loop_i in 0..4 {
                        let lx = start_x + (loop_i as f32 * 2.0 + 1.0) * r;
                        for step in 0..=6 {
                            let angle = std::f32::consts::PI * (1.0 - (step as f32 / 6.0));
                            pts.push(pos2(lx - r * angle.cos(), cy - r * 1.35 * angle.sin()));
                        }
                    }
                    painter.add(egui::Shape::line(pts, body_stroke));
                }
                ComponentKind::Diode => {
                    let is_led = matches!(
                        c.props.diode_model,
                        Some(DiodeModel::LedRed)
                            | Some(DiodeModel::LedGreen)
                            | Some(DiodeModel::LedBlue)
                            | Some(DiodeModel::LedWhite)
                            | Some(DiodeModel::LedIr)
                    );
                    let pa5_on = state
                        .virtual_hw_pa5_high
                        .load(std::sync::atomic::Ordering::SeqCst);
                    let renode_active = state
                        .renode_running
                        .load(std::sync::atomic::Ordering::SeqCst);
                    if renode_active {
                        ui.ctx().request_repaint();
                    }
                    if is_led && pa5_on {
                        painter.circle_filled(
                            center_screen,
                            18.0 * state.zoom,
                            MatteBlackTheme::OK,
                        );
                    }
                    let p1 = pos2(
                        center_screen.x - 10.0 * state.zoom,
                        center_screen.y - 10.0 * state.zoom,
                    );
                    let p2 = pos2(
                        center_screen.x - 10.0 * state.zoom,
                        center_screen.y + 10.0 * state.zoom,
                    );
                    let p3 = pos2(center_screen.x + 10.0 * state.zoom, center_screen.y);
                    painter.line_segment([p1, p2], body_stroke);
                    painter.line_segment([p2, p3], body_stroke);
                    painter.line_segment([p3, p1], body_stroke);
                    painter.line_segment([pos2(p3.x, p1.y), pos2(p3.x, p2.y)], body_stroke);
                    if is_led && renode_active {
                        let state_lbl = if pa5_on { "PA5: ON" } else { "PA5: OFF" };
                        painter.text(
                            pos2(center_screen.x, center_screen.y + 20.0 * state.zoom),
                            Align2::CENTER_TOP,
                            state_lbl,
                            egui::FontId::proportional(9.5),
                            if pa5_on {
                                MatteBlackTheme::OK_TEXT
                            } else {
                                Theme::text_disabled()
                            },
                        );
                    }
                }
                ComponentKind::VoltageSource | ComponentKind::CurrentSource => {
                    let radius = 15.0 * state.zoom;
                    painter.circle_filled(center_screen, radius, Theme::panel_bg());
                    painter.circle_stroke(center_screen, radius, body_stroke);
                    painter.text(
                        center_screen,
                        Align2::CENTER_CENTER,
                        if c.kind == ComponentKind::VoltageSource {
                            "V"
                        } else {
                            "I"
                        },
                        egui::FontId::proportional(12.0),
                        Theme::text_primary(),
                    );
                }
                ComponentKind::CurrentProbe => {
                    let radius = 16.0 * state.zoom;
                    painter.circle_filled(center_screen, radius, Theme::panel_bg());
                    painter.circle_stroke(center_screen, radius, body_stroke);
                    painter.text(
                        center_screen,
                        Align2::CENTER_CENTER,
                        "A",
                        egui::FontId::proportional(12.0),
                        MatteBlackTheme::ACCENT,
                    );

                    if let Some(readout) = c.props.current_probe_readout {
                        let text = format!("{:.3} mA", readout * 1000.0);
                        let badge_pos = pos2(center_screen.x, center_screen.y + 24.0 * state.zoom);
                        painter.text(
                            badge_pos,
                            Align2::CENTER_CENTER,
                            text,
                            egui::FontId::proportional(10.0),
                            MatteBlackTheme::OK_TEXT,
                        );
                    }
                }
                ComponentKind::Ground => {
                    let y = center_screen.y;
                    let x = center_screen.x;
                    painter.line_segment([pos2(x - 12.0, y), pos2(x + 12.0, y)], body_stroke);
                    painter.line_segment(
                        [pos2(x - 8.0, y + 4.0), pos2(x + 8.0, y + 4.0)],
                        body_stroke,
                    );
                    painter.line_segment(
                        [pos2(x - 4.0, y + 8.0), pos2(x + 4.0, y + 8.0)],
                        body_stroke,
                    );
                }
                ComponentKind::Microcontroller => {
                    let pins = c.pins();
                    let mid = pins.len().div_ceil(2);
                    let left_pins: Vec<(usize, &str)> = pins[..mid]
                        .iter()
                        .map(|p| (p.pin_id, p.name.as_str()))
                        .collect();
                    let right_pins: Vec<(usize, &str)> = pins[mid..]
                        .iter()
                        .map(|p| (p.pin_id, p.name.as_str()))
                        .collect();
                    let sysclk = c
                        .props
                        .mcu_config
                        .as_ref()
                        .map(|m| m.sysclk_mhz())
                        .unwrap_or(84.0);
                    let layout = core_simulation::layout::SymbolLayoutEngine::layout_mcu(
                        &c.props.value_str,
                        sysclk,
                        "Protocol Output Active",
                        &left_pins,
                        &right_pins,
                    );

                    let w = layout.symbol_width * sym_zoom;
                    let h = layout.symbol_height * sym_zoom;
                    let mcu_rect = Rect::from_center_size(center_screen, vec2(w, h));
                    painter.rect_filled(
                        mcu_rect,
                        CornerRadius::same(4),
                        Theme::glass_component_fill(),
                    );
                    Theme::draw_glass_rim(&painter, mcu_rect);
                    painter.line_segment(
                        [
                            pos2(mcu_rect.min.x + 2.0, mcu_rect.min.y + 1.5),
                            pos2(mcu_rect.max.x - 2.0, mcu_rect.min.y + 1.5),
                        ],
                        Stroke::new(1.0_f32, Theme::glass_highlight()),
                    );
                    painter.rect_stroke(
                        mcu_rect,
                        CornerRadius::same(4),
                        body_stroke,
                        egui::StrokeKind::Outside,
                    );
                    let dot_pos = pos2(
                        mcu_rect.min.x + 8.0 * sym_zoom,
                        mcu_rect.min.y + 8.0 * sym_zoom,
                    );
                    painter.circle_filled(dot_pos, 2.5 * sym_zoom, Theme::icon_amber());

                    // Central annotations with guaranteed zero label overlap
                    for label in &layout.center_labels {
                        let lp = pos2(
                            center_screen.x + label.pos_x * sym_zoom,
                            center_screen.y + label.pos_y * sym_zoom,
                        );
                        if label.id == "part_number" {
                            painter.text(
                                lp,
                                Align2::CENTER_CENTER,
                                &label.text,
                                egui::FontId::proportional(11.5),
                                Theme::icon_ivory(),
                            );
                        } else if label.id == "clock" {
                            let clock_rect = Rect::from_center_size(
                                lp,
                                vec2(
                                    label.bounds.width() * state.zoom,
                                    label.bounds.height() * state.zoom,
                                ),
                            );
                            if let Some(mpos) = mouse_pos {
                                if clock_rect.contains(mpos) {
                                    painter.rect_filled(
                                        clock_rect,
                                        CornerRadius::same(2),
                                        MatteBlackTheme::SELECTION_BG,
                                    );
                                    if response.clicked() {
                                        state.show_clock_popover = true;
                                        state.clock_popover_comp_id = Some(c.id);
                                    }
                                }
                            }
                            painter.text(
                                lp,
                                Align2::CENTER_CENTER,
                                &label.text,
                                egui::FontId::proportional(9.5),
                                MatteBlackTheme::ACCENT_TEXT,
                            );
                        } else {
                            painter.text(
                                lp,
                                Align2::CENTER_CENTER,
                                &label.text,
                                egui::FontId::proportional(8.5),
                                Theme::text_disabled(),
                            );
                        }
                    }
                }
                _ => {
                    let r = Rect::from_center_size(
                        center_screen,
                        vec2(36.0 * state.zoom, 28.0 * state.zoom),
                    );
                    painter.rect_filled(r, CornerRadius::same(3), Theme::panel_bg());
                    painter.rect_stroke(
                        r,
                        CornerRadius::same(3),
                        body_stroke,
                        egui::StrokeKind::Outside,
                    );
                    painter.text(
                        center_screen,
                        Align2::CENTER_CENTER,
                        c.kind.prefix(),
                        egui::FontId::proportional(11.0),
                        Theme::text_primary(),
                    );
                }
            }

            // Labels: RefDes & Value with independent KiCad-style drag + tether line
            if c.kind != ComponentKind::Microcontroller && c.kind != ComponentKind::CurrentProbe {
                let (ref_label, val_label) =
                    core_simulation::layout::SymbolLayoutEngine::layout_passive_labels(
                        &c.ref_des,
                        &c.props.value_str,
                        c.rotation_deg,
                        (comp_size.x * 0.5, comp_size.y * 0.5),
                    );
                let mut ref_pos = pos2(
                    center_screen.x + (ref_label.pos_x + c.ref_offset.0) * state.zoom,
                    center_screen.y + (ref_label.pos_y + c.ref_offset.1) * state.zoom,
                );
                let mut val_pos = pos2(
                    center_screen.x + (val_label.pos_x + c.val_offset.0) * state.zoom,
                    center_screen.y + (val_label.pos_y + c.val_offset.1) * state.zoom,
                );
                let ref_hit = Rect::from_center_size(ref_pos, vec2(44.0, 18.0));
                let val_hit = Rect::from_center_size(val_pos, vec2(44.0, 18.0));

                if let Some(origin) = drag_origin {
                    if state.active_tool == CanvasTool::Select
                        && response.drag_started_by(egui::PointerButton::Primary)
                        && state.dragging_component_id.is_none()
                    {
                        if ref_hit.contains(origin) {
                            state.dragging_label = Some((c.id, true));
                            state.selected_component_id = Some(c.id);
                        } else if val_hit.contains(origin) {
                            state.dragging_label = Some((c.id, false));
                            state.selected_component_id = Some(c.id);
                        }
                    }
                }
                if let Some((lbl_cid, is_ref)) = state.dragging_label {
                    if lbl_cid == c.id && response.dragged_by(egui::PointerButton::Primary) {
                        let dx = response.drag_delta().x / state.zoom;
                        let dy = response.drag_delta().y / state.zoom;
                        if is_ref {
                            c.ref_offset.0 += dx;
                            c.ref_offset.1 += dy;
                            ref_pos = pos2(
                                center_screen.x + (ref_label.pos_x + c.ref_offset.0) * state.zoom,
                                center_screen.y + (ref_label.pos_y + c.ref_offset.1) * state.zoom,
                            );
                        } else {
                            c.val_offset.0 += dx;
                            c.val_offset.1 += dy;
                            val_pos = pos2(
                                center_screen.x + (val_label.pos_x + c.val_offset.0) * state.zoom,
                                center_screen.y + (val_label.pos_y + c.val_offset.1) * state.zoom,
                            );
                        }
                    }
                    if response.drag_stopped() && lbl_cid == c.id {
                        state.dragging_label = None;
                    }
                }

                // KiCad-style tether line while dragging or component selected
                if state.dragging_label == Some((c.id, true))
                    || (is_selected && (c.ref_offset.0.abs() > 0.1 || c.ref_offset.1.abs() > 0.1))
                {
                    painter.line_segment(
                        [center_screen, ref_pos],
                        Stroke::new(1.0_f32, Theme::icon_cyan()),
                    );
                }
                if state.dragging_label == Some((c.id, false))
                    || (is_selected && (c.val_offset.0.abs() > 0.1 || c.val_offset.1.abs() > 0.1))
                {
                    painter.line_segment(
                        [center_screen, val_pos],
                        Stroke::new(1.0_f32, Theme::icon_cyan()),
                    );
                }

                painter.text(
                    ref_pos,
                    Align2::CENTER_CENTER,
                    &ref_label.text,
                    egui::FontId::proportional(11.0),
                    MatteBlackTheme::ACCENT,
                );
                painter.text(
                    val_pos,
                    Align2::CENTER_CENTER,
                    &val_label.text,
                    egui::FontId::proportional(10.5),
                    Theme::text_disabled(),
                );
            } else {
                let label_pos = pos2(
                    center_screen.x,
                    center_screen.y - (comp_size.y * 0.5 + 10.0 * state.zoom),
                );
                painter.text(
                    label_pos,
                    Align2::CENTER_BOTTOM,
                    &c.ref_des,
                    egui::FontId::proportional(11.0),
                    MatteBlackTheme::ACCENT,
                );
            }

            // Pins & pin labels (KiCad-style external pin stub, pin number, open circle on unconnected pins)
            for p in c.pins() {
                let pin_addr = PinAddress {
                    component_id: c.id,
                    pin_id: p.pin_id,
                };
                if let Some(&pspos) = pin_screen_coords.get(&pin_addr) {
                    let wire_cnt = pin_wire_counts.get(&pin_addr).copied().unwrap_or(0);
                    let pin_radius = (3.4 * sym_zoom).clamp(2.2, 5.0);
                    let is_hovered =
                        mouse_pos.map_or(false, |m| (m - pspos).length() <= pin_radius + 4.0);
                    let pin_red = Theme::err().gamma_multiply(0.85);

                    if c.kind == ComponentKind::Microcontroller {
                        let stub_dir = if p.offset_x < 0.0 { 1.0 } else { -1.0 };
                        let body_edge_x = pspos.x + stub_dir * 14.0 * sym_zoom;
                        painter.line_segment(
                            [pspos, pos2(body_edge_x, pspos.y)],
                            Stroke::new(1.4_f32, pin_red),
                        );
                        let num_font = (8.5 * sym_zoom).clamp(5.0, 10.0);
                        painter.text(
                            pos2((pspos.x + body_edge_x) * 0.5, pspos.y - 2.0 * sym_zoom),
                            Align2::CENTER_BOTTOM,
                            format!("{}", p.pin_id),
                            egui::FontId::proportional(num_font),
                            pin_red,
                        );
                        let (align, offset_x, arrow_lbl) = if p.offset_x < 0.0 {
                            (Align2::LEFT_CENTER, 4.0 * sym_zoom, format!("{} ⇄", p.name))
                        } else {
                            (
                                Align2::RIGHT_CENTER,
                                -4.0 * sym_zoom,
                                format!("⇄ {}", p.name),
                            )
                        };
                        let pin_font = (9.0 * sym_zoom).clamp(5.5, 10.0);
                        painter.text(
                            pos2(body_edge_x + offset_x, pspos.y),
                            align,
                            arrow_lbl,
                            egui::FontId::proportional(pin_font),
                            Theme::text_primary(),
                        );
                    }

                    if wire_cnt == 0 || is_hovered {
                        let ring_col = if is_hovered {
                            MatteBlackTheme::WARN
                        } else {
                            pin_red
                        };
                        painter.circle_stroke(pspos, pin_radius, Stroke::new(1.1_f32, ring_col));
                    }

                    if is_hovered && response.clicked() {
                        clicked_pin = Some(pin_addr);
                    }
                }
            }
        }

        // Draw placed KiCad-style Hierarchical Sheet boxes
        for hbox in &state.hierarchical_sheets {
            let sx = canvas_rect.min.x + pan.x + hbox.rect_x * zoom;
            let sy = canvas_rect.min.y + pan.y + hbox.rect_y * zoom;
            let sw = (hbox.rect_w * zoom).max(24.0);
            let sh = (hbox.rect_h * zoom).max(16.0);
            let box_rect = Rect::from_min_size(pos2(sx, sy), vec2(sw, sh));
            painter.rect_filled(
                box_rect,
                CornerRadius::ZERO,
                Theme::panel_bg().gamma_multiply(0.35),
            );
            painter.rect_stroke(
                box_rect,
                CornerRadius::ZERO,
                Stroke::new(1.5_f32, Theme::warn_text()),
                egui::StrokeKind::Outside,
            );
            painter.text(
                pos2(box_rect.min.x + 2.0, box_rect.min.y - 14.0),
                egui::Align2::LEFT_BOTTOM,
                format!("Sheet: {}", hbox.title),
                egui::FontId::proportional(11.0),
                Theme::warn_text(),
            );
            painter.text(
                pos2(box_rect.min.x + 2.0, box_rect.max.y + 2.0),
                egui::Align2::LEFT_TOP,
                &hbox.file_name,
                egui::FontId::proportional(10.0),
                Theme::text_secondary(),
            );
            if response.double_clicked() {
                if let Some(mp) = mouse_pos {
                    if box_rect.contains(mp) {
                        state.open_hier_sheet_requested = Some(hbox.title.clone());
                    }
                }
            }
        }

        // Draw Hierarchical Sheet drag-to-create box interaction
        if state.active_tool == CanvasTool::DrawHierarchicalSheet {
            if response.drag_started() {
                state.hier_sheet_drag_start = mouse_pos;
                state.hier_sheet_drag_current = mouse_pos;
            } else if response.dragged() && state.hier_sheet_drag_start.is_some() {
                state.hier_sheet_drag_current = mouse_pos;
            } else if response.drag_stopped() {
                if let (Some(start), Some(curr)) = (
                    state.hier_sheet_drag_start.take(),
                    state.hier_sheet_drag_current.take(),
                ) {
                    let wx1 = (start.x.min(curr.x) - canvas_rect.min.x - pan.x) / zoom;
                    let wy1 = (start.y.min(curr.y) - canvas_rect.min.y - pan.y) / zoom;
                    let wx2 = (start.x.max(curr.x) - canvas_rect.min.x - pan.x) / zoom;
                    let wy2 = (start.y.max(curr.y) - canvas_rect.min.y - pan.y) / zoom;
                    let w = (wx2 - wx1).max(80.0);
                    let h = (wy2 - wy1).max(50.0);
                    state.pending_hier_sheet_rect =
                        Some(Rect::from_min_size(pos2(wx1, wy1), vec2(w, h)));
                    state.pending_hier_sheet_name =
                        format!("Subsheet_{}", state.hierarchical_sheets.len() + 1);
                    state.show_hier_sheet_modal = true;
                }
            }
            if let (Some(start), Some(curr)) =
                (state.hier_sheet_drag_start, state.hier_sheet_drag_current)
            {
                let preview = Rect::from_two_pos(start, curr);
                painter.rect_stroke(
                    preview,
                    CornerRadius::ZERO,
                    Stroke::new(1.5_f32, Theme::warn_text()),
                    egui::StrokeKind::Outside,
                );
            }
        }

        if state.show_hier_sheet_modal {
            let mut open = state.show_hier_sheet_modal;
            egui::Window::new("Create New Hierarchical Sheet")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .show(ui.ctx(), |ui| {
                    ui.label("Sheet Name (creates a linked sub-schematic):");
                    ui.text_edit_singleline(&mut state.pending_hier_sheet_name);
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.button("Create Schematic Sheet").clicked() {
                            let title = if state.pending_hier_sheet_name.trim().is_empty() {
                                format!("Subsheet_{}", state.hierarchical_sheets.len() + 1)
                            } else {
                                state.pending_hier_sheet_name.trim().to_string()
                            };
                            let file_name = format!("{}.kicad_sch", title.replace(' ', "_"));
                            if let Some(rect) = state.pending_hier_sheet_rect.take() {
                                state.hierarchical_sheets.push(HierarchicalSheetBox {
                                    id: state.hierarchical_sheets.len() + 1,
                                    title: title.clone(),
                                    file_name,
                                    rect_x: rect.min.x,
                                    rect_y: rect.min.y,
                                    rect_w: rect.width(),
                                    rect_h: rect.height(),
                                });
                            }
                            state.newly_created_hier_sheet = Some(title);
                            state.active_tool = CanvasTool::Select;
                            state.show_hier_sheet_modal = false;
                        }
                        if ui.button("Cancel").clicked() {
                            state.pending_hier_sheet_rect = None;
                            state.active_tool = CanvasTool::Select;
                            state.show_hier_sheet_modal = false;
                        }
                    });
                });
            if !open {
                state.show_hier_sheet_modal = false;
            }
        }

        // Marquee multi-selection interaction
        if state.active_tool == CanvasTool::Select
            && state.wiring_start_pin.is_none()
            && state.dragging_component_id.is_none()
        {
            if response.drag_started()
                && clicked_component_id.is_none()
                && clicked_wire_id.is_none()
            {
                state.marquee_start = mouse_pos;
                state.marquee_current = mouse_pos;
            } else if response.dragged() && state.marquee_start.is_some() {
                state.marquee_current = mouse_pos;
            } else if response.drag_stopped() {
                if let (Some(start), Some(curr)) =
                    (state.marquee_start.take(), state.marquee_current.take())
                {
                    let min_x = (start.x.min(curr.x) - canvas_rect.min.x - pan.x) / zoom;
                    let max_x = (start.x.max(curr.x) - canvas_rect.min.x - pan.x) / zoom;
                    let min_y = (start.y.min(curr.y) - canvas_rect.min.y - pan.y) / zoom;
                    let max_y = (start.y.max(curr.y) - canvas_rect.min.y - pan.y) / zoom;

                    if (max_x - min_x) > 6.0 || (max_y - min_y) > 6.0 {
                        let m_bbox =
                            core_simulation::layout::BoundingBox::new(min_x, min_y, max_x, max_y);
                        let (comps, wires) = state
                            .schematic
                            .select_intersecting_filtered(&m_bbox, &state.selection_filter);
                        state.selected_component_ids = comps.into_iter().collect();
                        state.selected_wire_ids = wires.into_iter().collect();
                        state.selected_component_id =
                            state.selected_component_ids.iter().next().copied();
                        state.selected_wire_id = state.selected_wire_ids.iter().next().copied();
                    }
                }
            }
        }

        // Render translucent black marquee rectangle while dragging
        if let (Some(start), Some(curr)) = (state.marquee_start, state.marquee_current) {
            let m_rect = Rect::from_two_pos(start, curr);
            painter.rect_filled(m_rect, CornerRadius::ZERO, Theme::marquee_fill());
            painter.rect_stroke(
                m_rect,
                CornerRadius::ZERO,
                Stroke::new(1.0_f32, Theme::icon_ivory()),
                egui::StrokeKind::Outside,
            );
        }

        // Ghost preview for cursor-attached placement
        if let (Some(pending), Some(mpos)) = (&state.pending_placement, mouse_pos) {
            if canvas_rect.contains(mpos) {
                let ghost_lbl = match pending {
                    PendingSchematicPlacement::Symbol(item) => format!("+ {}", item.name),
                    PendingSchematicPlacement::NetLabel(name) => format!("🏷 {}", name),
                    PendingSchematicPlacement::Power(net) => format!("⏚ {}", net),
                    PendingSchematicPlacement::NoConnect => "✕ NC".into(),
                };
                painter.rect_stroke(
                    Rect::from_center_size(mpos, vec2(42.0, 24.0)),
                    CornerRadius::same(2),
                    Stroke::new(1.2_f32, MatteBlackTheme::WARN),
                    egui::StrokeKind::Outside,
                );
                painter.text(
                    pos2(mpos.x, mpos.y - 16.0),
                    Align2::CENTER_BOTTOM,
                    ghost_lbl,
                    egui::FontId::proportional(10.5),
                    MatteBlackTheme::WARN,
                );
            }
        }

        // Handle cursor-attached placement click or Esc/Right-click cancel
        if state.pending_placement.is_some() {
            if ui.input(|i| i.key_pressed(egui::Key::Escape))
                || response.clicked_by(egui::PointerButton::Secondary)
            {
                state.pending_placement = None;
                state.status_message = Some("Placement cancelled".into());
            } else if response.clicked() {
                if let Some(pending) = state.pending_placement.clone() {
                    let (wx, wy) = state.cursor_world;
                    match pending {
                        PendingSchematicPlacement::Symbol(item) => {
                            let kind = if let Some(pid) = item.sim_kind_tag.strip_prefix("Custom:")
                            {
                                ComponentKind::Custom(pid.to_string())
                            } else {
                                match item.sim_kind_tag.as_str() {
                                    "Resistor" => ComponentKind::Resistor,
                                    "Capacitor" => ComponentKind::Capacitor,
                                    "Inductor" => ComponentKind::Inductor,
                                    "Diode" => ComponentKind::Diode,
                                    "VoltageSource" => ComponentKind::VoltageSource,
                                    "CurrentSource" => ComponentKind::CurrentSource,
                                    "CurrentProbe" => ComponentKind::CurrentProbe,
                                    "OpAmp" => ComponentKind::OpAmp,
                                    "VoltageRegulator" => ComponentKind::VoltageRegulator,
                                    "Bjt" => ComponentKind::Bjt,
                                    "Mosfet" => ComponentKind::Mosfet,
                                    "DcMotor" => ComponentKind::DcMotor,
                                    "Ground" => ComponentKind::Ground,
                                    "Microcontroller" => ComponentKind::Microcontroller,
                                    "Custom" => ComponentKind::Custom(item.name.clone()),
                                    _ => ComponentKind::Resistor,
                                }
                            };
                            let new_id = state.schematic.add_component(kind, wx, wy);
                            if let Some(comp) = state
                                .schematic
                                .components
                                .iter_mut()
                                .find(|c| c.id == new_id)
                            {
                                comp.props.value_str = item.default_value.clone();
                                let chosen_fp = state
                                    .quick_add_footprint_override
                                    .clone()
                                    .unwrap_or_else(|| item.default_footprint.clone());
                                comp.props.footprint_name = Some(chosen_fp);
                                comp.props.unified_id = Some(item.id.clone());
                            }
                            state.selected_component_id = Some(new_id);
                            state.status_message =
                                Some(format!("Placed {} at ({:.0}, {:.0})", item.name, wx, wy));
                            if !state.place_repeated_copies {
                                state.pending_placement = None;
                            }
                        }
                        PendingSchematicPlacement::NetLabel(name) => {
                            state.schematic.add_net_label(&name, wx, wy, None);
                            state.status_message = Some(format!("Placed Net Label {}", name));
                            state.pending_placement = None;
                        }
                        PendingSchematicPlacement::Power(net) => {
                            let id = state.schematic.add_component(ComponentKind::Ground, wx, wy);
                            if let Some(c) =
                                state.schematic.components.iter_mut().find(|c| c.id == id)
                            {
                                c.props.value_str = net.clone();
                            }
                            state.selected_component_id = Some(id);
                            state.status_message = Some(format!("Placed Power {}", net));
                            state.pending_placement = None;
                        }
                        PendingSchematicPlacement::NoConnect => {
                            let idx = state.schematic.net_labels.len() + 1;
                            state
                                .schematic
                                .add_net_label(&format!("NC_{}", idx), wx, wy, None);
                            state.status_message = Some("Placed No-Connect flag".into());
                            state.pending_placement = None;
                        }
                    }
                    return;
                }
            }
        }

        // Handle Pin Wiring Click & Selection updates
        if let Some(pin) = clicked_pin {
            state.selected_component_id = None;
            state.selected_wire_id = None;
            state.selected_component_ids.clear();
            state.selected_wire_ids.clear();
            if let Some(start_pin) = state.wiring_start_pin.take() {
                if start_pin != pin {
                    let wps: Vec<(f32, f32)> = state
                        .wiring_waypoints
                        .drain(..)
                        .map(|p| (p.x, p.y))
                        .collect();
                    state.schematic.add_wire_with_waypoints(start_pin, pin, wps);
                    state.status_message = Some("Orthogonal wire connected.".into());
                } else {
                    state.wiring_waypoints.clear();
                }
            } else {
                state.wiring_waypoints.clear();
                state.wiring_start_pin = Some(pin);
                state.status_message =
                    Some("Click empty canvas to place H/V corner, or click target pin.".into());
            }
        } else if let Some(comp_id) = clicked_component_id {
            if state.selection_filter.symbols_footprints {
                state.selected_component_id = Some(comp_id);
                state.selected_component_ids.clear();
                state.selected_component_ids.insert(comp_id);
                state.selected_wire_id = None;
                state.selected_wire_ids.clear();
            }
            state.wiring_start_pin = None;
            state.wiring_waypoints.clear();
        } else if let Some(wire_id) = clicked_wire_id {
            if state.selection_filter.wires_traces {
                state.selected_wire_id = Some(wire_id);
                state.selected_wire_ids.clear();
                state.selected_wire_ids.insert(wire_id);
                state.selected_component_id = None;
                state.selected_component_ids.clear();
            }
            state.wiring_start_pin = None;
            state.wiring_waypoints.clear();
        } else if response.clicked() {
            if state.wiring_start_pin.is_some() {
                if let Some(mpos) = ui.ctx().pointer_latest_pos() {
                    let world_click = pos2(
                        (mpos.x - canvas_rect.min.x - state.pan_offset.x) / state.zoom,
                        (mpos.y - canvas_rect.min.y - state.pan_offset.y) / state.zoom,
                    );
                    let prev_world = state.wiring_waypoints.last().copied().or_else(|| {
                        state.wiring_start_pin.as_ref().and_then(|addr| {
                            pin_screen_coords.get(addr).map(|&sp| {
                                pos2(
                                    (sp.x - canvas_rect.min.x - state.pan_offset.x) / state.zoom,
                                    (sp.y - canvas_rect.min.y - state.pan_offset.y) / state.zoom,
                                )
                            })
                        })
                    });
                    if let Some(prev) = prev_world {
                        let dx = (world_click.x - prev.x).abs();
                        let dy = (world_click.y - prev.y).abs();
                        let corner = if dx >= dy {
                            pos2(world_click.x, prev.y)
                        } else {
                            pos2(prev.x, world_click.y)
                        };
                        state.wiring_waypoints.push(corner);
                        state.status_message = Some(format!(
                            "Placed H/V wire corner ({} corners) — click target pin or Esc to cancel.",
                            state.wiring_waypoints.len()
                        ));
                    }
                }
            } else {
                state.selected_component_id = None;
                state.selected_wire_id = None;
                state.selected_component_ids.clear();
                state.selected_wire_ids.clear();
            }
        }

        // Right-click Context Menu target detection & popup
        if response.secondary_clicked() {
            if let Some(mpos) = ui.ctx().pointer_latest_pos() {
                let world_pt = pos2(
                    (mpos.x - canvas_rect.min.x - state.pan_offset.x) / state.zoom,
                    (mpos.y - canvas_rect.min.y - state.pan_offset.y) / state.zoom,
                );
                let hit_comp = state
                    .schematic
                    .components
                    .iter()
                    .find(|c| {
                        let dx = (c.pos_x - world_pt.x).abs();
                        let dy = (c.pos_y - world_pt.y).abs();
                        dx <= 35.0 && dy <= 30.0
                    })
                    .map(|c| c.id);
                if let Some(cid) = hit_comp {
                    state.context_target = Some(SimContextTarget::Component(cid));
                } else {
                    let hit_wire = state
                        .schematic
                        .wires
                        .iter()
                        .find(|w| {
                            if let (Some(&p1), Some(&p2)) =
                                (pin_screen_coords.get(&w.from), pin_screen_coords.get(&w.to))
                            {
                                let wp_screen: Vec<Pos2> = w
                                    .waypoints
                                    .iter()
                                    .map(|&(wx, wy)| to_screen(pos2(wx, wy)))
                                    .collect();
                                let pts = orthogonal_wire_points(p1, &wp_screen, p2);
                                pts.windows(2)
                                    .any(|seg| dist_to_segment(mpos, seg[0], seg[1]) <= 8.0)
                            } else {
                                false
                            }
                        })
                        .map(|w| w.id);
                    if let Some(wid) = hit_wire {
                        state.context_target = Some(SimContextTarget::Wire(wid));
                    } else {
                        state.context_target = Some(SimContextTarget::Empty(world_pt));
                    }
                }
            }
        }

        if let Some(ctx_target) = state.context_target.clone() {
            response.context_menu(|ui| match ctx_target {
                SimContextTarget::Component(cid) => {
                    if icon_menu_item(ui, IconKind::Select, "Edit Properties").clicked() {
                        state.selected_component_id = Some(cid);
                        state.selected_component_ids.clear();
                        state.selected_component_ids.insert(cid);
                    }
                    if icon_menu_item(ui, IconKind::Rotate, "Rotate 90° (R)").clicked() {
                        if let Some(c) = state.schematic.components.iter_mut().find(|c| c.id == cid)
                        {
                            c.rotation_deg = (c.rotation_deg + 90) % 360;
                        }
                    }
                    if icon_menu_item(ui, IconKind::MirrorH, "Mirror Horizontal").clicked() {
                        if let Some(c) = state.schematic.components.iter_mut().find(|c| c.id == cid)
                        {
                            c.flipped_h = !c.flipped_h;
                        }
                    }
                    if icon_menu_item(ui, IconKind::MirrorV, "Mirror Vertical").clicked() {
                        if let Some(c) = state.schematic.components.iter_mut().find(|c| c.id == cid)
                        {
                            c.flipped_v = !c.flipped_v;
                        }
                    }
                    if icon_menu_item(ui, IconKind::Select, "Move").clicked() {
                        state.active_tool = CanvasTool::Select;
                        state.selected_component_id = Some(cid);
                        state.selected_component_ids.clear();
                        state.selected_component_ids.insert(cid);
                        if let Some(c) = state.schematic.components.iter().find(|c| c.id == cid) {
                            state.clipboard_component = Some(c.clone());
                        }
                    }
                    if icon_menu_item(ui, IconKind::HighlightNet, "Highlight Net").clicked() {
                        let nets = state.schematic.resolve_nets();
                        let net = nets
                            .get(&PinAddress {
                                component_id: cid,
                                pin_id: 0,
                            })
                            .cloned();
                        state.highlighted_net = net.clone();
                        state.status_message = Some(format!(
                            "Highlighted net: {}",
                            net.as_deref().unwrap_or("None")
                        ));
                    }
                    ui.separator();
                    if icon_menu_item(ui, IconKind::Delete, "Delete (Del)").clicked() {
                        state.schematic.remove_selection(&[cid], &[]);
                        if state.selected_component_id == Some(cid) {
                            state.selected_component_id = None;
                        }
                        state.selected_component_ids.remove(&cid);
                    }
                }
                SimContextTarget::Wire(wid) => {
                    if icon_menu_item(ui, IconKind::Junction, "Add Junction").clicked() {
                        if let Some(w) = state.schematic.wires.iter().find(|w| w.id == wid).cloned()
                        {
                            let nets = state.schematic.resolve_nets();
                            let net_name = nets
                                .get(&w.from)
                                .cloned()
                                .unwrap_or_else(|| format!("NET_{}", wid));
                            let pos = pin_screen_coords
                                .get(&w.from)
                                .map(|&p| {
                                    (
                                        (p.x - canvas_rect.min.x - state.pan_offset.x) / state.zoom,
                                        (p.y - canvas_rect.min.y - state.pan_offset.y) / state.zoom,
                                    )
                                })
                                .unwrap_or((100.0, 100.0));
                            state
                                .schematic
                                .add_net_label(&net_name, pos.0, pos.1, Some(w.from));
                            state.status_message =
                                Some(format!("Added junction/label '{}' on wire", net_name));
                        }
                    }
                    if icon_menu_item(ui, IconKind::HighlightNet, "Highlight Net").clicked() {
                        if let Some(w) = state.schematic.wires.iter().find(|w| w.id == wid) {
                            let net = state.schematic.resolve_nets().get(&w.from).cloned();
                            state.highlighted_net = net.clone();
                            state.status_message = Some(format!(
                                "Highlighted net: {}",
                                net.as_deref().unwrap_or("None")
                            ));
                        }
                    }
                    ui.separator();
                    if icon_menu_item(ui, IconKind::Delete, "Delete Segment").clicked() {
                        state.schematic.remove_selection(&[], &[wid]);
                        if state.selected_wire_id == Some(wid) {
                            state.selected_wire_id = None;
                        }
                        state.selected_wire_ids.remove(&wid);
                    }
                }
                SimContextTarget::Empty(world_pt) => {
                    if icon_menu_item(ui, IconKind::Sync, "Place Component (A)").clicked() {
                        state.unified_catalog =
                            core_pcb::unified_component::UnifiedComponentCatalog::build();
                        state.show_quick_add = true;
                        state.quick_add_query.clear();
                        state.quick_add_selected_idx = 0;
                        state.quick_add_just_opened = true;
                        state.quick_add_pos = to_screen(world_pt);
                    }
                    let paste_src = state.clipboard_component.clone().or_else(|| {
                        state.selected_component_id.and_then(|id| {
                            state
                                .schematic
                                .components
                                .iter()
                                .find(|c| c.id == id)
                                .cloned()
                        })
                    });
                    if ui
                        .add_enabled(paste_src.is_some(), |ui: &mut Ui| {
                            icon_menu_item(ui, IconKind::Save, "Paste")
                        })
                        .clicked()
                    {
                        if let Some(src) = paste_src {
                            let new_id = state
                                .schematic
                                .add_component(src.kind, world_pt.x, world_pt.y);
                            if let Some(c) = state
                                .schematic
                                .components
                                .iter_mut()
                                .find(|c| c.id == new_id)
                            {
                                c.props = src.props;
                                c.rotation_deg = src.rotation_deg;
                            }
                            state.selected_component_id = Some(new_id);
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
                    state.zoom = (state.zoom / 1.15).clamp(0.15, 5.0);
                }
                let pct_text = format!("{:.0}%", state.zoom * 100.0);
                if ui
                    .small_button(RichText::new(pct_text).strong())
                    .on_hover_text("Reset Zoom to 100% (0)")
                    .clicked()
                {
                    state.reset_zoom(canvas_rect);
                }
                if ui.small_button("➕").on_hover_text("Zoom In (+)").clicked() {
                    state.zoom = (state.zoom * 1.15).clamp(0.15, 5.0);
                }
                ui.separator();
                if ui
                    .small_button("⛶ Fit")
                    .on_hover_text("Zoom to Fit All Components (F)")
                    .clicked()
                {
                    state.zoom_to_fit(canvas_rect);
                }
                let has_sel = state.selected_component_id.is_some()
                    || !state.selected_component_ids.is_empty();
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
                    .on_hover_text("Toggle Minimap Thumbnail")
                    .clicked()
                {
                    state.show_minimap = !state.show_minimap;
                }
            });
        });

        // --- 2. Corner-docked Minimap Thumbnail ---
        if state.show_minimap {
            let map_w = 160.0_f32;
            let map_h = 105.0_f32;
            let map_y = if state.show_print_frame {
                canvas_rect.min.y + 46.0
            } else {
                canvas_rect.max.y - map_h - 12.0
            };
            let map_rect = Rect::from_min_size(
                pos2(canvas_rect.max.x - map_w - 12.0, map_y),
                vec2(map_w, map_h),
            );
            painter.rect_filled(map_rect, CornerRadius::same(8), Theme::canvas_bg());
            painter.rect_stroke(
                map_rect,
                CornerRadius::same(8),
                Stroke::new(1.0_f32, Theme::glass_border()),
                egui::StrokeKind::Outside,
            );
            Theme::draw_glass_rim(&painter, map_rect);
            painter.text(
                pos2(map_rect.min.x + 8.0, map_rect.min.y + 6.0),
                Align2::LEFT_TOP,
                "OVERVIEW",
                egui::FontId::proportional(8.5),
                Theme::text_primary(),
            );

            if let Some((min_x, min_y, max_x, max_y)) = state.compute_bounding_box() {
                let margin = 50.0_f32;
                let dw = (max_x - min_x + margin * 2.0).max(100.0);
                let dh = (max_y - min_y + margin * 2.0).max(80.0);
                let inner = map_rect.shrink(10.0);
                let map_scale = (inner.width() / dw).min(inner.height() / dh);

                let map_to_screen = |wx: f32, wy: f32| -> Pos2 {
                    pos2(
                        inner.center().x + (wx - (min_x + max_x) * 0.5) * map_scale,
                        inner.center().y + (wy - (min_y + max_y) * 0.5) * map_scale,
                    )
                };

                for w in &state.schematic.wires {
                    if let (Some(c1), Some(c2)) = (
                        state
                            .schematic
                            .components
                            .iter()
                            .find(|c| c.id == w.from.component_id),
                        state
                            .schematic
                            .components
                            .iter()
                            .find(|c| c.id == w.to.component_id),
                    ) {
                        painter.line_segment(
                            [
                                map_to_screen(c1.pos_x, c1.pos_y),
                                map_to_screen(c2.pos_x, c2.pos_y),
                            ],
                            Stroke::new(1.0_f32, Theme::icon_green()),
                        );
                    }
                }

                for c in &state.schematic.components {
                    let cp = map_to_screen(c.pos_x, c.pos_y);
                    let is_mcu = c.kind == ComponentKind::Microcontroller;
                    let sz = if is_mcu {
                        vec2(16.0 * map_scale, 16.0 * map_scale)
                            .clamp(vec2(7.0, 7.0), vec2(22.0, 22.0))
                    } else {
                        vec2(10.0 * map_scale, 8.0 * map_scale)
                            .clamp(vec2(5.0, 5.0), vec2(14.0, 10.0))
                    };
                    let col = if is_mcu {
                        Theme::icon_amber()
                    } else {
                        Theme::icon_ivory()
                    };
                    painter.rect_filled(Rect::from_center_size(cp, sz), CornerRadius::same(1), col);
                }

                let vw_min_x = (-state.pan_offset.x) / state.zoom;
                let vw_min_y = (-state.pan_offset.y) / state.zoom;
                let vw_max_x = (canvas_rect.width() - state.pan_offset.x) / state.zoom;
                let vw_max_y = (canvas_rect.height() - state.pan_offset.y) / state.zoom;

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
    }
}
