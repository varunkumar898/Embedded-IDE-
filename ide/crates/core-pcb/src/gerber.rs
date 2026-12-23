//! RS-274X Gerber Exporter and Round-Trip Parser.
//!
//! Generates industry-standard RS-274X Gerber files for all layers, and provides
//! a round-trip parser that parses aperture declarations and draw/flash commands
//! back into vector geometry to verify 1:1 mathematical accuracy against the board.

use crate::board::PcbBoard;
use crate::footprint::PadShape;
use crate::geometry::Point2D;
use crate::layer::PcbLayer;
use std::collections::HashMap;

/// Parsed geometry primitive extracted from RS-274X stream
#[derive(Debug, Clone, PartialEq)]
pub enum ParsedGerberPrimitive {
    Line {
        start: Point2D,
        end: Point2D,
        width: f64,
    },
    FlashedPad {
        position: Point2D,
        shape: PadShape,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum ApertureDef {
    Circle { diameter: f64 },
    Rect { width: f64, height: f64 },
}

pub struct GerberExporter;

impl GerberExporter {
    /// Export layer to RS-274X string
    pub fn export_layer(board: &PcbBoard, layer: PcbLayer) -> String {
        let mut out = String::new();

        // 1. Headers
        out.push_str("%FSLAX46Y46*%\n"); // Absolute coordinates, 4 integer digits, 6 decimal digits
        out.push_str("%MOMM*%\n"); // Unit: Millimeters
        out.push_str("%LPD*%\n"); // Layer polarity dark
        out.push_str(&format!("%TF.FileFunction,{}*%\n", layer.short_name()));

        let mut apertures: HashMap<String, (usize, ApertureDef)> = HashMap::new();
        let mut next_aperture_id = 10;

        // Collect apertures needed for this layer
        match layer {
            PcbLayer::TopCopper
            | PcbLayer::InnerCopper1
            | PcbLayer::InnerCopper2
            | PcbLayer::InnerCopper3
            | PcbLayer::InnerCopper4
            | PcbLayer::BottomCopper => {
                // Traces
                for trace in &board.traces {
                    if trace.layer == layer {
                        let key = format!("C_{:.4}", trace.width);
                        if !apertures.contains_key(&key) {
                            apertures.insert(
                                key,
                                (
                                    next_aperture_id,
                                    ApertureDef::Circle {
                                        diameter: trace.width,
                                    },
                                ),
                            );
                            next_aperture_id += 1;
                        }
                    }
                }
                // Vias
                if !board.vias.is_empty() {
                    for via in &board.vias {
                        if via.spans_layer(layer) {
                            let key = format!("C_{:.4}", via.pad_diameter);
                            if !apertures.contains_key(&key) {
                                apertures.insert(
                                    key,
                                    (
                                        next_aperture_id,
                                        ApertureDef::Circle {
                                            diameter: via.pad_diameter,
                                        },
                                    ),
                                );
                                next_aperture_id += 1;
                            }
                        }
                    }
                }
                // Footprint Pads
                for fp in &board.footprints {
                    for pad in &fp.pads {
                        if pad.layer == layer || pad.pad_type != crate::footprint::PadType::Smd {
                            match pad.shape {
                                PadShape::Rect { width, height } => {
                                    let key = format!("R_{:.4}_{:.4}", width, height);
                                    if !apertures.contains_key(&key) {
                                        apertures.insert(
                                            key,
                                            (next_aperture_id, ApertureDef::Rect { width, height }),
                                        );
                                        next_aperture_id += 1;
                                    }
                                }
                                PadShape::Circle { diameter } => {
                                    let key = format!("C_{:.4}", diameter);
                                    if !apertures.contains_key(&key) {
                                        apertures.insert(
                                            key,
                                            (next_aperture_id, ApertureDef::Circle { diameter }),
                                        );
                                        next_aperture_id += 1;
                                    }
                                }
                                PadShape::Oval { width, height } => {
                                    let key = format!("O_{:.4}_{:.4}", width, height);
                                    if !apertures.contains_key(&key) {
                                        apertures.insert(
                                            key,
                                            (next_aperture_id, ApertureDef::Rect { width, height }),
                                        );
                                        next_aperture_id += 1;
                                    }
                                }
                            }
                        }
                    }
                }
            }
            PcbLayer::TopSilkscreen | PcbLayer::BottomSilkscreen => {
                let silk_w = 0.15; // 0.15 mm silkscreen stroke
                let key = format!("C_{:.4}", silk_w);
                apertures.insert(
                    key,
                    (next_aperture_id, ApertureDef::Circle { diameter: silk_w }),
                );
            }
            PcbLayer::TopSoldermask | PcbLayer::BottomSoldermask => {
                // Soldermask openings (pads with +0.05 mm expansion)
                for fp in &board.footprints {
                    for pad in &fp.pads {
                        let exp = 0.05;
                        match pad.shape {
                            PadShape::Rect { width, height } => {
                                let key = format!("R_{:.4}_{:.4}", width + exp, height + exp);
                                if !apertures.contains_key(&key) {
                                    apertures.insert(
                                        key,
                                        (
                                            next_aperture_id,
                                            ApertureDef::Rect {
                                                width: width + exp,
                                                height: height + exp,
                                            },
                                        ),
                                    );
                                    next_aperture_id += 1;
                                }
                            }
                            PadShape::Circle { diameter } => {
                                let key = format!("C_{:.4}", diameter + exp);
                                if !apertures.contains_key(&key) {
                                    apertures.insert(
                                        key,
                                        (
                                            next_aperture_id,
                                            ApertureDef::Circle {
                                                diameter: diameter + exp,
                                            },
                                        ),
                                    );
                                    next_aperture_id += 1;
                                }
                            }
                            PadShape::Oval { width, height } => {
                                let key = format!("O_{:.4}_{:.4}", width + exp, height + exp);
                                if !apertures.contains_key(&key) {
                                    apertures.insert(
                                        key,
                                        (
                                            next_aperture_id,
                                            ApertureDef::Rect {
                                                width: width + exp,
                                                height: height + exp,
                                            },
                                        ),
                                    );
                                    next_aperture_id += 1;
                                }
                            }
                        }
                    }
                }
            }
            PcbLayer::TopPaste | PcbLayer::BottomPaste => {
                let target_cu = if layer == PcbLayer::TopPaste {
                    PcbLayer::TopCopper
                } else {
                    PcbLayer::BottomCopper
                };
                for fp in &board.footprints {
                    for pad in &fp.pads {
                        if !matches!(pad.pad_type, crate::footprint::PadType::Smd)
                            || pad.layer != target_cu
                        {
                            continue;
                        }
                        match pad.shape {
                            PadShape::Rect { width, height } => {
                                let key = format!("R_{:.4}_{:.4}", width, height);
                                if !apertures.contains_key(&key) {
                                    apertures.insert(
                                        key,
                                        (next_aperture_id, ApertureDef::Rect { width, height }),
                                    );
                                    next_aperture_id += 1;
                                }
                            }
                            PadShape::Circle { diameter } => {
                                let key = format!("C_{:.4}", diameter);
                                if !apertures.contains_key(&key) {
                                    apertures.insert(
                                        key,
                                        (next_aperture_id, ApertureDef::Circle { diameter }),
                                    );
                                    next_aperture_id += 1;
                                }
                            }
                            PadShape::Oval { width, height } => {
                                let key = format!("O_{:.4}_{:.4}", width, height);
                                if !apertures.contains_key(&key) {
                                    apertures.insert(
                                        key,
                                        (next_aperture_id, ApertureDef::Rect { width, height }),
                                    );
                                    next_aperture_id += 1;
                                }
                            }
                        }
                    }
                }
            }
            PcbLayer::TopCourtyard
            | PcbLayer::BottomCourtyard
            | PcbLayer::TopFab
            | PcbLayer::BottomFab => {
                let line_w = 0.05;
                let key = format!("C_{:.4}", line_w);
                apertures.insert(
                    key,
                    (next_aperture_id, ApertureDef::Circle { diameter: line_w }),
                );
            }
            PcbLayer::EdgeCuts => {
                let outline_w = 0.10;
                let key = format!("C_{:.4}", outline_w);
                apertures.insert(
                    key,
                    (
                        next_aperture_id,
                        ApertureDef::Circle {
                            diameter: outline_w,
                        },
                    ),
                );
            }
        }

        // 2. Output Aperture Definitions sorted by D-code
        let mut sorted_apertures: Vec<(&(usize, ApertureDef), &String)> =
            apertures.values().zip(apertures.keys()).collect();
        sorted_apertures.sort_by_key(|(ap, _)| ap.0);

        for ((id, def), _) in &sorted_apertures {
            match def {
                ApertureDef::Circle { diameter } => {
                    out.push_str(&format!("%ADD{}C,{:.6}*%\n", id, diameter));
                }
                ApertureDef::Rect { width, height } => {
                    out.push_str(&format!("%ADD{}R,{:.6}X{:.6}*%\n", id, width, height));
                }
            }
        }

        out.push_str("G01*\n"); // Linear interpolation mode

        // 3. Output Drawing & Flash Commands
        match layer {
            PcbLayer::TopCopper
            | PcbLayer::InnerCopper1
            | PcbLayer::InnerCopper2
            | PcbLayer::InnerCopper3
            | PcbLayer::InnerCopper4
            | PcbLayer::BottomCopper => {
                // Traces
                for trace in &board.traces {
                    if trace.layer == layer {
                        let key = format!("C_{:.4}", trace.width);
                        if let Some(&(ap_id, _)) = apertures.get(&key) {
                            out.push_str(&format!("D{}*\n", ap_id));
                            out.push_str(&format!(
                                "X{:010}Y{:010}D02*\n",
                                format_coord(trace.start.x),
                                format_coord(trace.start.y)
                            ));
                            out.push_str(&format!(
                                "X{:010}Y{:010}D01*\n",
                                format_coord(trace.end.x),
                                format_coord(trace.end.y)
                            ));
                        }
                    }
                }
                // Vias
                for via in &board.vias {
                    if via.spans_layer(layer) {
                        let key = format!("C_{:.4}", via.pad_diameter);
                        if let Some(&(ap_id, _)) = apertures.get(&key) {
                            out.push_str(&format!("D{}*\n", ap_id));
                            out.push_str(&format!(
                                "X{:010}Y{:010}D03*\n",
                                format_coord(via.pos.x),
                                format_coord(via.pos.y)
                            ));
                        }
                    }
                }
                // Pads
                for fp in &board.footprints {
                    for pad in &fp.pads {
                        if pad.layer == layer || pad.pad_type != crate::footprint::PadType::Smd {
                            let pos = fp.pad_absolute_position(pad);
                            let key = match pad.shape {
                                PadShape::Rect { width, height } => {
                                    format!("R_{:.4}_{:.4}", width, height)
                                }
                                PadShape::Circle { diameter } => format!("C_{:.4}", diameter),
                                PadShape::Oval { width, height } => {
                                    format!("O_{:.4}_{:.4}", width, height)
                                }
                            };
                            if let Some(&(ap_id, _)) = apertures.get(&key) {
                                out.push_str(&format!("D{}*\n", ap_id));
                                out.push_str(&format!(
                                    "X{:010}Y{:010}D03*\n",
                                    format_coord(pos.x),
                                    format_coord(pos.y)
                                ));
                            }
                        }
                    }
                }
            }
            PcbLayer::TopSilkscreen | PcbLayer::BottomSilkscreen => {
                let silk_w = 0.15;
                let key = format!("C_{:.4}", silk_w);
                if let Some(&(ap_id, _)) = apertures.get(&key) {
                    out.push_str(&format!("D{}*\n", ap_id));
                    for fp in &board.footprints {
                        for ((x1, y1), (x2, y2)) in &fp.silkscreen_lines {
                            let abs1 = Point2D::new(fp.pos_x + x1, fp.pos_y + y1);
                            let abs2 = Point2D::new(fp.pos_x + x2, fp.pos_y + y2);
                            out.push_str(&format!(
                                "X{:010}Y{:010}D02*\n",
                                format_coord(abs1.x),
                                format_coord(abs1.y)
                            ));
                            out.push_str(&format!(
                                "X{:010}Y{:010}D01*\n",
                                format_coord(abs2.x),
                                format_coord(abs2.y)
                            ));
                        }
                    }
                }
            }
            PcbLayer::TopSoldermask | PcbLayer::BottomSoldermask => {
                let exp = 0.05;
                for fp in &board.footprints {
                    for pad in &fp.pads {
                        let pos = fp.pad_absolute_position(pad);
                        let key = match pad.shape {
                            PadShape::Rect { width, height } => {
                                format!("R_{:.4}_{:.4}", width + exp, height + exp)
                            }
                            PadShape::Circle { diameter } => format!("C_{:.4}", diameter + exp),
                            PadShape::Oval { width, height } => {
                                format!("O_{:.4}_{:.4}", width + exp, height + exp)
                            }
                        };
                        if let Some(&(ap_id, _)) = apertures.get(&key) {
                            out.push_str(&format!("D{}*\n", ap_id));
                            out.push_str(&format!(
                                "X{:010}Y{:010}D03*\n",
                                format_coord(pos.x),
                                format_coord(pos.y)
                            ));
                        }
                    }
                }
            }
            PcbLayer::TopPaste | PcbLayer::BottomPaste => {
                let target_cu = if layer == PcbLayer::TopPaste {
                    PcbLayer::TopCopper
                } else {
                    PcbLayer::BottomCopper
                };
                for fp in &board.footprints {
                    for pad in &fp.pads {
                        if !matches!(pad.pad_type, crate::footprint::PadType::Smd)
                            || pad.layer != target_cu
                        {
                            continue;
                        }
                        let pos = fp.pad_absolute_position(pad);
                        let key = match pad.shape {
                            PadShape::Rect { width, height } => {
                                format!("R_{:.4}_{:.4}", width, height)
                            }
                            PadShape::Circle { diameter } => format!("C_{:.4}", diameter),
                            PadShape::Oval { width, height } => {
                                format!("O_{:.4}_{:.4}", width, height)
                            }
                        };
                        if let Some(&(ap_id, _)) = apertures.get(&key) {
                            out.push_str(&format!("D{}*\n", ap_id));
                            out.push_str(&format!(
                                "X{:010}Y{:010}D03*\n",
                                format_coord(pos.x),
                                format_coord(pos.y)
                            ));
                        }
                    }
                }
            }
            PcbLayer::TopCourtyard
            | PcbLayer::BottomCourtyard
            | PcbLayer::TopFab
            | PcbLayer::BottomFab => {
                let line_w = 0.05;
                let key = format!("C_{:.4}", line_w);
                if let Some(&(ap_id, _)) = apertures.get(&key) {
                    out.push_str(&format!("D{}*\n", ap_id));
                    let is_bottom_layer =
                        matches!(layer, PcbLayer::BottomCourtyard | PcbLayer::BottomFab);
                    for fp in &board.footprints {
                        if fp.is_bottom != is_bottom_layer || fp.courtyard.len() < 2 {
                            continue;
                        }
                        let center = Point2D::new(fp.pos_x, fp.pos_y);
                        let rot = |lx: f64, ly: f64| -> (f64, f64) {
                            let p = Point2D::new(fp.pos_x + lx, fp.pos_y + ly)
                                .rotate_around_kicad(center, fp.rotation_deg);
                            (p.x, p.y)
                        };
                        for i in 0..fp.courtyard.len() {
                            let (x1, y1) = rot(fp.courtyard[i].0, fp.courtyard[i].1);
                            let next = fp.courtyard[(i + 1) % fp.courtyard.len()];
                            let (x2, y2) = rot(next.0, next.1);
                            out.push_str(&format!(
                                "X{:010}Y{:010}D02*\n",
                                format_coord(x1),
                                format_coord(y1)
                            ));
                            out.push_str(&format!(
                                "X{:010}Y{:010}D01*\n",
                                format_coord(x2),
                                format_coord(y2)
                            ));
                        }
                    }
                }
            }
            PcbLayer::EdgeCuts => {
                let outline_w = 0.10;
                let key = format!("C_{:.4}", outline_w);
                if let Some(&(ap_id, _)) = apertures.get(&key) {
                    out.push_str(&format!("D{}*\n", ap_id));
                    let w = board.outline.width;
                    let h = board.outline.height;
                    let pts = [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h), (0.0, 0.0)];
                    for i in 0..pts.len() - 1 {
                        out.push_str(&format!(
                            "X{:010}Y{:010}D02*\n",
                            format_coord(pts[i].0),
                            format_coord(pts[i].1)
                        ));
                        out.push_str(&format!(
                            "X{:010}Y{:010}D01*\n",
                            format_coord(pts[i + 1].0),
                            format_coord(pts[i + 1].1)
                        ));
                    }
                }
            }
        }

        out.push_str("M02*\n"); // End of file
        out
    }
}

fn format_coord(val: f64) -> i64 {
    (val * 1_000_000.0).round() as i64
}

fn parse_coord(s: &str) -> f64 {
    let int_val = s.parse::<i64>().unwrap_or(0);
    int_val as f64 / 1_000_000.0
}

/// Round-Trip RS-274X Gerber Parser
pub struct GerberParser;

impl GerberParser {
    pub fn parse(input: &str) -> Result<Vec<ParsedGerberPrimitive>, String> {
        let mut apertures: HashMap<usize, ApertureDef> = HashMap::new();
        let mut primitives = Vec::new();

        let mut current_aperture: Option<usize> = None;
        let mut current_point = Point2D::ZERO;

        for line in input.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }

            // Aperture Definition: %ADD10C,0.250000*% or %ADD11R,0.900000X0.950000*%
            if line.starts_with("%ADD") && line.ends_with("*%") {
                let inner = &line[4..line.len() - 2];
                if let Some((code_str, param_str)) = inner.split_once(',') {
                    if let Some(type_char) = code_str.chars().last() {
                        let ap_id_str = &code_str[..code_str.len() - 1];
                        let ap_id = ap_id_str.parse::<usize>().map_err(|e| e.to_string())?;

                        match type_char {
                            'C' => {
                                let dia = param_str.parse::<f64>().map_err(|e| e.to_string())?;
                                apertures.insert(ap_id, ApertureDef::Circle { diameter: dia });
                            }
                            'R' | 'O' => {
                                if let Some((w_str, h_str)) = param_str.split_once('X') {
                                    let w = w_str.parse::<f64>().map_err(|e| e.to_string())?;
                                    let h = h_str.parse::<f64>().map_err(|e| e.to_string())?;
                                    apertures.insert(
                                        ap_id,
                                        ApertureDef::Rect {
                                            width: w,
                                            height: h,
                                        },
                                    );
                                }
                            }
                            _ => {}
                        }
                    }
                }
                continue;
            }

            // Aperture Selection: D10*
            if line.starts_with('D')
                && line.ends_with('*')
                && !line.contains('X')
                && !line.contains('Y')
            {
                let id_str = &line[1..line.len() - 1];
                if let Ok(id) = id_str.parse::<usize>() {
                    current_aperture = Some(id);
                }
                continue;
            }

            // Motion Commands: X0100000000Y0200000000D01* / D02* / D03*
            if line.contains('X') && line.contains('Y') && line.ends_with('*') {
                let command_body = &line[..line.len() - 1];
                let (x, y, op) = parse_xy_op(command_body)?;
                let pt = Point2D::new(x, y);

                match op {
                    "D02" => {
                        // Move without exposure
                        current_point = pt;
                    }
                    "D01" => {
                        // Draw line with exposure
                        let width = if let Some(ap_id) = current_aperture {
                            match apertures.get(&ap_id) {
                                Some(ApertureDef::Circle { diameter }) => *diameter,
                                _ => 0.25,
                            }
                        } else {
                            0.25
                        };
                        primitives.push(ParsedGerberPrimitive::Line {
                            start: current_point,
                            end: pt,
                            width,
                        });
                        current_point = pt;
                    }
                    "D03" => {
                        // Flash pad
                        if let Some(ap_id) = current_aperture {
                            if let Some(ap) = apertures.get(&ap_id) {
                                let shape = match ap {
                                    ApertureDef::Circle { diameter } => PadShape::Circle {
                                        diameter: *diameter,
                                    },
                                    ApertureDef::Rect { width, height } => PadShape::Rect {
                                        width: *width,
                                        height: *height,
                                    },
                                };
                                primitives.push(ParsedGerberPrimitive::FlashedPad {
                                    position: pt,
                                    shape,
                                });
                            }
                        }
                        current_point = pt;
                    }
                    _ => {}
                }
            }
        }

        Ok(primitives)
    }
}

fn parse_xy_op(s: &str) -> Result<(f64, f64, &str), String> {
    let x_idx = s.find('X').ok_or("Missing X")?;
    let y_idx = s.find('Y').ok_or("Missing Y")?;
    let d_idx = s.find('D').ok_or("Missing D")?;

    let x_str = &s[x_idx + 1..y_idx];
    let y_str = &s[y_idx + 1..d_idx];
    let op = &s[d_idx..];

    Ok((parse_coord(x_str), parse_coord(y_str), op))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::PcbBoard;
    use crate::geometry::Point2D;
    use crate::layer::PcbLayer;

    #[test]
    pub fn test_gerber_rs274x_round_trip_parse_geometry_match() {
        let mut board = PcbBoard::new(100.0, 80.0);
        // Add a trace from (10.0, 20.0) to (40.0, 20.0) with width 0.25 mm
        board.add_trace(
            "Net_SIG",
            PcbLayer::TopCopper,
            Point2D::new(10.0, 20.0),
            Point2D::new(40.0, 20.0),
            0.25,
        );

        // Add a via at (40.0, 20.0) with pad diameter 0.60 mm
        board.add_via("Net_SIG", Point2D::new(40.0, 20.0), 0.30, 0.60);

        // Add a resistor footprint at (60.0, 20.0)
        let fp = crate::ipc7351::generate_resistor_0603(1, "R1", "10k", 60.0, 20.0);
        board.add_footprint(fp);

        let gerber_text = GerberExporter::export_layer(&board, PcbLayer::TopCopper);
        assert!(gerber_text.contains("%FSLAX46Y46*%"));
        assert!(gerber_text.contains("%MOMM*%"));
        assert!(gerber_text.contains("M02*"));

        let parsed = GerberParser::parse(&gerber_text).expect("Gerber parsing must succeed");

        // Verify that the line was parsed with identical coordinates and width
        let line = parsed
            .iter()
            .find_map(|p| match p {
                ParsedGerberPrimitive::Line { start, end, width } => Some((start, end, width)),
                _ => None,
            })
            .expect("Should have parsed at least one line");

        assert!((line.0.x - 10.0).abs() < 1e-4);
        assert!((line.0.y - 20.0).abs() < 1e-4);
        assert!((line.1.x - 40.0).abs() < 1e-4);
        assert!((line.1.y - 20.0).abs() < 1e-4);
        assert!((*line.2 - 0.25).abs() < 1e-4);

        // Verify that flashed pads (via and resistor pads) were parsed back
        let pads: Vec<_> = parsed
            .iter()
            .filter_map(|p| match p {
                ParsedGerberPrimitive::FlashedPad { position, shape } => Some((position, shape)),
                _ => None,
            })
            .collect();

        // 1 via pad + 2 resistor pads = 3 pads
        assert_eq!(pads.len(), 3);
    }

    /// Known-answer Gerber regression from the Step 0 audit: J5 at (20,10) with
    /// rotation 90 and pad offset (4,0) must flash at board (20,6), matching the
    /// real KiCad Gerber flash at `X20 Y-6` (Gerber Y-up).
    #[test]
    fn test_rotated_pad_gerber_flash_matches_kicad_board_position() {
        use crate::footprint::{PcbFootprint, PcbPad};

        let mut board = PcbBoard::new(80.0, 60.0);
        let mut fp = PcbFootprint::new(1, "J5", "AUDIT", "AUDIT_PAD", 20.0, 10.0);
        fp.rotation_deg = 90.0;
        fp.pads.push(PcbPad::new_smd_rect(
            "1",
            4.0,
            0.0,
            2.0,
            2.0,
            PcbLayer::TopCopper,
        ));
        board.footprints.push(fp);

        let gerber_text = GerberExporter::export_layer(&board, PcbLayer::TopCopper);
        let parsed = GerberParser::parse(&gerber_text).expect("Gerber parsing must succeed");
        let flash = parsed
            .iter()
            .find_map(|p| match p {
                ParsedGerberPrimitive::FlashedPad { position, .. } => Some(*position),
                _ => None,
            })
            .expect("rotated pad must be flashed");
        assert!((flash.x - 20.0).abs() < 1e-6, "x={}", flash.x);
        assert!((flash.y - 6.0).abs() < 1e-6, "y={}", flash.y);
    }
}
