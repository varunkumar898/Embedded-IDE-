use super::*;

impl PcbView {
    /// Render 2D EDA Canvas
    pub(super) fn render_canvas(ui: &mut Ui, state: &mut PcbViewState) {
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

        // Keyboard via (V): same position rule as the mouse PlaceVia tool — the
        // grid-snapped cursor — and the pending previewed segment is committed
        // first so the via lands on connected copper instead of the last route
        // point. Handled here, not in the global shortcut block, so the position
        // is this frame's cursor rather than the previous frame's.
        if state.routing_active && ui.input(|i| i.key_pressed(egui::Key::V)) {
            if let Some(mouse_screen) = response.hover_pos() {
                let mouse_mm = from_screen(mouse_screen);
                let snapped_mm = state.board.snap(mouse_mm);
                let (route_end, _, _) = resolve_route_end(&state.board, mouse_mm, snapped_mm);
                match state.place_route_via(route_end, snapped_mm) {
                    Ok(msg) | Err(msg) => state.status_message = msg,
                }
            } else {
                state.status_message = "Move the cursor over the canvas to place a via".into();
            }
        }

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
                        let pt = Point2D::new(fp.pos_x + cx, fp.pos_y + cy)
                            .rotate_around_kicad(Point2D::new(fp.pos_x, fp.pos_y), fp.rotation_deg);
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
                    let pt1 = Point2D::new(fp.pos_x + x1, fp.pos_y + y1)
                        .rotate_around_kicad(Point2D::new(fp.pos_x, fp.pos_y), fp.rotation_deg);
                    let pt2 = Point2D::new(fp.pos_x + x2, fp.pos_y + y2)
                        .rotate_around_kicad(Point2D::new(fp.pos_x, fp.pos_y), fp.rotation_deg);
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

        // Draw Active Route preview using the exact same planner as the commit
        // click, so the previewed elbow is the geometry that will be committed.
        if state.routing_active {
            if let Some(start_pt) = state.route_start_point {
                if let Some(mouse_screen) = response.hover_pos() {
                    let mouse_mm = from_screen(mouse_screen);
                    let snapped_mm = state.board.snap(mouse_mm);
                    let (end_mm, _, _) = resolve_route_end(&state.board, mouse_mm, snapped_mm);
                    let net = state
                        .route_current_net
                        .clone()
                        .unwrap_or_else(|| "Net_Signal".into());
                    let walkaround = state.router_mode == core_pcb::board::RouterMode::Walkaround;
                    let plan = plan_route(
                        &state.board,
                        &net,
                        state.board.active_layer,
                        start_pt,
                        end_mm,
                        state.route_angle_mode,
                        state.route_flip_posture,
                        walkaround,
                    );
                    let route_color = match state.board.active_layer {
                        PcbLayer::TopCopper => MatteBlackTheme::PCB_TOP_COPPER,
                        PcbLayer::InnerCopper1 => MatteBlackTheme::PCB_INNER_COPPER_1,
                        PcbLayer::InnerCopper2 => MatteBlackTheme::PCB_INNER_COPPER_2,
                        _ => MatteBlackTheme::PCB_BOTTOM_COPPER,
                    };
                    let color = if plan.collision.is_some() {
                        MatteBlackTheme::STATUS_ERROR_TEXT
                    } else {
                        route_color
                    };
                    for (seg_a, seg_b) in &plan.segments {
                        painter.line_segment(
                            [to_screen(*seg_a), to_screen(*seg_b)],
                            Stroke::new(2.5_f32, color),
                        );
                    }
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
                        let (route_end, clicked_pad_pos, clicked_net) =
                            resolve_route_end(&state.board, mouse_mm, snapped_mm);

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
                            let net = state
                                .route_current_net
                                .clone()
                                .unwrap_or_else(|| "Net_Signal".into());
                            let trace_width = state.board.get_net_class_for_net(&net).trace_width;
                            let walkaround =
                                state.router_mode == core_pcb::board::RouterMode::Walkaround;
                            let plan = plan_route(
                                &state.board,
                                &net,
                                state.board.active_layer,
                                start,
                                route_end,
                                state.route_angle_mode,
                                state.route_flip_posture,
                                walkaround,
                            );

                            if let Some((ref other_net, _)) = plan.collision {
                                state.status_message = format!(
                                    "Clearance collision with '{}' — move cursor or press V for via",
                                    other_net
                                );
                            } else {
                                for (seg_a, seg_b) in &plan.segments {
                                    state.board.add_trace(
                                        &net,
                                        state.board.active_layer,
                                        *seg_a,
                                        *seg_b,
                                        trace_width,
                                    );
                                }
                                let last_pt =
                                    plan.segments.last().map(|s| s.1).unwrap_or(route_end);
                                if clicked_pad_pos.is_some() {
                                    state.routing_active = false;
                                    state.route_start_point = None;
                                    state.status_message = format!(
                                        "Route completed on '{}' ({})",
                                        net,
                                        state.route_angle_mode.label()
                                    );
                                } else {
                                    state.route_start_point = Some(last_pt);
                                    state.status_message = format!(
                                        "Routing '{}' ({}) — / flip posture, V via, Backspace undo",
                                        net,
                                        state.board.active_layer.short_name()
                                    );
                                }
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
                    if icon_menu_item(ui, IconKind::MirrorH, "Flip Top / Bottom (F)").clicked() {
                        if let Some(fp) = state.board.footprints.iter_mut().find(|f| f.id == fp_id)
                        {
                            fp.flip_board_side();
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
    pub(super) fn render_3d_canvas(ui: &mut Ui, state: &mut PcbViewState) {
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
    pub(super) fn present_files(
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
}
