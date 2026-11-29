//! KiCad `.kicad_mod` S-Expression Parser and Footprint Importer.

use crate::board::{PcbBoard, PcbTrace, PcbVia};
use crate::footprint::{PadShape, PadType, PcbFootprint, PcbPad};
use crate::geometry::Point2D;
use crate::layer::PcbLayer;
use std::collections::HashMap;

/// Convert a KiCad S-expression layer name to `PcbLayer`
pub fn layer_from_kicad_name(name: &str) -> Option<PcbLayer> {
    match name {
        "F.Cu" => Some(PcbLayer::TopCopper),
        "B.Cu" => Some(PcbLayer::BottomCopper),
        "In1.Cu" => Some(PcbLayer::InnerCopper1),
        "In2.Cu" => Some(PcbLayer::InnerCopper2),
        "F.SilkS" | "F.Silkscreen" => Some(PcbLayer::TopSilkscreen),
        "B.SilkS" | "B.Silkscreen" => Some(PcbLayer::BottomSilkscreen),
        "F.Mask" => Some(PcbLayer::TopSoldermask),
        "B.Mask" => Some(PcbLayer::BottomSoldermask),
        "Edge.Cuts" => Some(PcbLayer::EdgeCuts),
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum SExpr {
    Atom(String),
    List(Vec<SExpr>),
}

pub fn tokenize_sexpr(input: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut chars = input.chars().peekable();

    while let Some(&ch) = chars.peek() {
        if ch.is_whitespace() {
            chars.next();
        } else if ch == '(' {
            tokens.push("(".to_string());
            chars.next();
        } else if ch == ')' {
            tokens.push(")".to_string());
            chars.next();
        } else if ch == '"' {
            chars.next();
            let mut s = String::new();
            while let Some(&c) = chars.peek() {
                chars.next();
                if c == '"' {
                    break;
                } else if c == '\\' {
                    if let Some(escaped) = chars.next() {
                        s.push(escaped);
                    }
                } else {
                    s.push(c);
                }
            }
            tokens.push(format!("\"{}\"", s));
        } else {
            let mut atom = String::new();
            while let Some(&c) = chars.peek() {
                if c.is_whitespace() || c == '(' || c == ')' || c == '"' {
                    break;
                }
                atom.push(c);
                chars.next();
            }
            if !atom.is_empty() {
                tokens.push(atom);
            }
        }
    }
    tokens
}

pub fn parse_sexpr(tokens: &[String]) -> Result<(SExpr, usize), String> {
    if tokens.is_empty() {
        return Err("Unexpected EOF".into());
    }

    if tokens[0] == "(" {
        let mut list = Vec::new();
        let mut idx = 1;
        while idx < tokens.len() {
            if tokens[idx] == ")" {
                return Ok((SExpr::List(list), idx + 1));
            }
            let (child, consumed) = parse_sexpr(&tokens[idx..])?;
            list.push(child);
            idx += consumed;
        }
        Err("Unmatched opening parenthesis".into())
    } else if tokens[0] == ")" {
        Err("Unexpected closing parenthesis".into())
    } else {
        let val = if tokens[0].starts_with('"') && tokens[0].ends_with('"') && tokens[0].len() >= 2
        {
            tokens[0][1..tokens[0].len() - 1].to_string()
        } else {
            tokens[0].clone()
        };
        Ok((SExpr::Atom(val), 1))
    }
}

pub fn parse_kicad_mod(input: &str) -> Result<PcbFootprint, String> {
    let tokens = tokenize_sexpr(input);
    let (sexpr, _) = parse_sexpr(&tokens)?;

    match sexpr {
        SExpr::List(items) => {
            if items.is_empty() {
                return Err("Empty footprint S-expression".into());
            }
            match &items[0] {
                SExpr::Atom(tag) if tag == "footprint" || tag == "module" => {}
                _ => return Err("Root expression is not a footprint or module".into()),
            }

            let name = if items.len() > 1 {
                match &items[1] {
                    SExpr::Atom(n) => n.clone(),
                    _ => "Imported_Footprint".into(),
                }
            } else {
                "Imported_Footprint".into()
            };

            let mut footprint = PcbFootprint::new(0, "", "", &name, 0.0, 0.0);

            for item in &items[2..] {
                if let SExpr::List(sub) = item {
                    if sub.is_empty() {
                        continue;
                    }
                    if let SExpr::Atom(sub_tag) = &sub[0] {
                        match sub_tag.as_str() {
                            "pad" => {
                                if let Some(pad) = parse_pad(sub, None) {
                                    footprint.pads.push(pad);
                                }
                            }
                            "fp_line" => {
                                if let Some(line) = parse_fp_line(sub) {
                                    footprint.silkscreen_lines.push(line);
                                }
                            }
                            "fp_rect" => {
                                if let Some(rect) = parse_fp_rect(sub) {
                                    footprint.courtyard = rect;
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }

            Ok(footprint)
        }
        _ => Err("Expected S-expression list".into()),
    }
}

fn parse_pad(items: &[SExpr], net_map: Option<&HashMap<u32, String>>) -> Option<PcbPad> {
    // Expected: (pad "1" smd rect (at X Y) (size W H) (layers ...))
    if items.len() < 4 {
        return None;
    }
    let number = match &items[1] {
        SExpr::Atom(n) => n.clone(),
        _ => return None,
    };
    let pad_type_str = match &items[2] {
        SExpr::Atom(t) => t.as_str(),
        _ => return None,
    };
    let shape_str = match &items[3] {
        SExpr::Atom(s) => s.as_str(),
        _ => return None,
    };

    let mut pos_x = 0.0;
    let mut pos_y = 0.0;
    let mut size_w = 1.0;
    let mut size_h = 1.0;
    let mut drill = 0.8;
    let mut is_th = pad_type_str == "thru_hole";
    let mut pad_layer = PcbLayer::TopCopper;
    let mut pad_net = None;

    for item in &items[4..] {
        if let SExpr::List(sub) = item {
            if sub.is_empty() {
                continue;
            }
            if let SExpr::Atom(tag) = &sub[0] {
                match tag.as_str() {
                    "at" => {
                        if sub.len() >= 2 {
                            if let SExpr::Atom(x_str) = &sub[1] {
                                pos_x = x_str.parse::<f64>().unwrap_or(0.0);
                            }
                        }
                        if sub.len() >= 3 {
                            if let SExpr::Atom(y_str) = &sub[2] {
                                pos_y = y_str.parse::<f64>().unwrap_or(0.0);
                            }
                        }
                    }
                    "size" => {
                        if sub.len() >= 2 {
                            if let SExpr::Atom(w_str) = &sub[1] {
                                size_w = w_str.parse::<f64>().unwrap_or(1.0);
                            }
                        }
                        if sub.len() >= 3 {
                            if let SExpr::Atom(h_str) = &sub[2] {
                                size_h = h_str.parse::<f64>().unwrap_or(1.0);
                            }
                        }
                    }
                    "drill" => {
                        is_th = true;
                        if sub.len() >= 2 {
                            if let SExpr::Atom(d_str) = &sub[1] {
                                drill = d_str.parse::<f64>().unwrap_or(0.8);
                            }
                        }
                    }
                    "layers" => {
                        for l_item in &sub[1..] {
                            if let SExpr::Atom(l_str) = l_item {
                                if l_str == "B.Cu" {
                                    pad_layer = PcbLayer::BottomCopper;
                                }
                            }
                        }
                    }
                    "net" => {
                        if sub.len() >= 3 {
                            if let SExpr::Atom(n) = &sub[2] {
                                pad_net = Some(n.clone());
                            }
                        } else if sub.len() >= 2 {
                            if let SExpr::Atom(n) = &sub[1] {
                                if let Ok(id) = n.parse::<u32>() {
                                    if let Some(map) = net_map {
                                        if let Some(name) = map.get(&id) {
                                            pad_net = Some(name.clone());
                                        }
                                    }
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    let shape = match shape_str {
        "circle" => PadShape::Circle { diameter: size_w },
        "oval" => PadShape::Oval {
            width: size_w,
            height: size_h,
        },
        _ => PadShape::Rect {
            width: size_w,
            height: size_h,
        },
    };

    let pad_type = if is_th {
        PadType::ThroughHole {
            drill_diameter: drill,
        }
    } else {
        PadType::Smd
    };

    Some(PcbPad {
        number: number.clone(),
        name: number,
        offset_x: pos_x,
        offset_y: pos_y,
        shape,
        pad_type,
        layer: pad_layer,
        net: pad_net,
        pin_role: None,
    })
}

fn parse_fp_line(items: &[SExpr]) -> Option<((f64, f64), (f64, f64))> {
    let mut start = (0.0, 0.0);
    let mut end = (0.0, 0.0);

    for item in &items[1..] {
        if let SExpr::List(sub) = item {
            if sub.is_empty() {
                continue;
            }
            if let SExpr::Atom(tag) = &sub[0] {
                match tag.as_str() {
                    "start" => {
                        if sub.len() >= 3 {
                            if let (SExpr::Atom(x), SExpr::Atom(y)) = (&sub[1], &sub[2]) {
                                start = (
                                    x.parse::<f64>().unwrap_or(0.0),
                                    y.parse::<f64>().unwrap_or(0.0),
                                );
                            }
                        }
                    }
                    "end" => {
                        if sub.len() >= 3 {
                            if let (SExpr::Atom(x), SExpr::Atom(y)) = (&sub[1], &sub[2]) {
                                end = (
                                    x.parse::<f64>().unwrap_or(0.0),
                                    y.parse::<f64>().unwrap_or(0.0),
                                );
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    Some((start, end))
}

fn parse_fp_rect(items: &[SExpr]) -> Option<Vec<(f64, f64)>> {
    let mut start = (0.0, 0.0);
    let mut end = (0.0, 0.0);

    for item in &items[1..] {
        if let SExpr::List(sub) = item {
            if sub.is_empty() {
                continue;
            }
            if let SExpr::Atom(tag) = &sub[0] {
                match tag.as_str() {
                    "start" => {
                        if sub.len() >= 3 {
                            if let (SExpr::Atom(x), SExpr::Atom(y)) = (&sub[1], &sub[2]) {
                                start = (
                                    x.parse::<f64>().unwrap_or(0.0),
                                    y.parse::<f64>().unwrap_or(0.0),
                                );
                            }
                        }
                    }
                    "end" => {
                        if sub.len() >= 3 {
                            if let (SExpr::Atom(x), SExpr::Atom(y)) = (&sub[1], &sub[2]) {
                                end = (
                                    x.parse::<f64>().unwrap_or(0.0),
                                    y.parse::<f64>().unwrap_or(0.0),
                                );
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    Some(vec![
        (start.0, start.1),
        (end.0, start.1),
        (end.0, end.1),
        (start.0, end.1),
    ])
}

/// Serialize a `PcbFootprint` back into a valid `.kicad_mod` S-expression string
pub fn serialize_kicad_mod(fp: &PcbFootprint) -> String {
    let mut out = String::with_capacity(2048);
    out.push_str(&format!("(footprint \"{}\"\n", fp.package_name));
    out.push_str("  (version 20240108)\n");
    out.push_str("  (generator \"Embedded_Studio\")\n");
    out.push_str("  (layer \"F.Cu\")\n");
    out.push_str(&format!("  (descr \"{}\")\n", fp.package_name));
    out.push_str(&format!(
        "  (property \"Reference\" \"{}\" (at 0 -1.5 0) (layer \"F.SilkS\"))\n",
        fp.ref_des
    ));
    out.push_str(&format!(
        "  (property \"Value\" \"{}\" (at 0 1.5 0) (layer \"F.Fab\"))\n",
        fp.value
    ));

    for ((x1, y1), (x2, y2)) in &fp.silkscreen_lines {
        out.push_str(&format!(
            "  (fp_line (start {:.4} {:.4}) (end {:.4} {:.4}) (layer \"F.SilkS\"))\n",
            x1, y1, x2, y2
        ));
    }

    if fp.courtyard.len() >= 4 {
        let p0 = fp.courtyard[0];
        let p2 = fp.courtyard[2];
        out.push_str(&format!(
            "  (fp_rect (start {:.4} {:.4}) (end {:.4} {:.4}) (layer \"F.CrtYd\"))\n",
            p0.0, p0.1, p2.0, p2.1
        ));
    }

    for pad in &fp.pads {
        let (shape_str, w, h) = match pad.shape {
            PadShape::Circle { diameter } => ("circle", diameter, diameter),
            PadShape::Oval { width, height } => ("oval", width, height),
            PadShape::Rect { width, height } => ("roundrect", width, height),
        };
        let type_str = match pad.pad_type {
            PadType::Smd => "smd",
            PadType::ThroughHole { .. } => "thru_hole",
        };
        let drill_clause = match pad.pad_type {
            PadType::ThroughHole { drill_diameter } => format!(" (drill {:.4})", drill_diameter),
            PadType::Smd => String::new(),
        };
        out.push_str(&format!(
            "  (pad \"{}\" {} {} (at {:.4} {:.4}) (size {:.4} {:.4}) (layers \"F.Cu\" \"F.Paste\" \"F.Mask\"){})\n",
            pad.number, type_str, shape_str, pad.offset_x, pad.offset_y, w, h, drill_clause
        ));
    }

    out.push_str(")\n");
    out
}

fn parse_footprint_in_pcb(
    items: &[SExpr],
    net_map: &HashMap<u32, String>,
    id: usize,
) -> Option<PcbFootprint> {
    if items.len() < 2 {
        return None;
    }
    let package_name = match &items[1] {
        SExpr::Atom(name) => name.clone(),
        _ => "Unknown_Footprint".into(),
    };

    let mut fp = PcbFootprint::new(id, "", "", &package_name, 0.0, 0.0);

    for item in &items[2..] {
        if let SExpr::List(sub) = item {
            if sub.is_empty() {
                continue;
            }
            if let SExpr::Atom(tag) = &sub[0] {
                match tag.as_str() {
                    "at" => {
                        if sub.len() >= 2 {
                            if let SExpr::Atom(x) = &sub[1] {
                                fp.pos_x = x.parse().unwrap_or(0.0);
                            }
                        }
                        if sub.len() >= 3 {
                            if let SExpr::Atom(y) = &sub[2] {
                                fp.pos_y = y.parse().unwrap_or(0.0);
                            }
                        }
                        if sub.len() >= 4 {
                            if let SExpr::Atom(rot) = &sub[3] {
                                fp.rotation_deg = rot.parse().unwrap_or(0.0);
                            }
                        }
                    }
                    "property" => {
                        if sub.len() >= 3 {
                            if let (SExpr::Atom(key), SExpr::Atom(val)) = (&sub[1], &sub[2]) {
                                if key == "Reference" {
                                    fp.ref_des = val.clone();
                                } else if key == "Value" {
                                    fp.value = val.clone();
                                }
                            }
                        }
                    }
                    "pad" => {
                        if let Some(pad) = parse_pad(sub, Some(net_map)) {
                            fp.pads.push(pad);
                        }
                    }
                    "fp_line" => {
                        if let Some(line) = parse_fp_line(sub) {
                            fp.silkscreen_lines.push(line);
                        }
                    }
                    "fp_rect" => {
                        if let Some(rect) = parse_fp_rect(sub) {
                            fp.courtyard = rect;
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    Some(fp)
}

fn parse_segment(items: &[SExpr], net_map: &HashMap<u32, String>, id: usize) -> Option<PcbTrace> {
    let mut start = Point2D::new(0.0, 0.0);
    let mut end = Point2D::new(0.0, 0.0);
    let mut width = 0.25;
    let mut layer = PcbLayer::TopCopper;
    let mut net = String::new();

    for item in &items[1..] {
        if let SExpr::List(sub) = item {
            if sub.is_empty() {
                continue;
            }
            if let SExpr::Atom(tag) = &sub[0] {
                match tag.as_str() {
                    "start" => {
                        if sub.len() >= 3 {
                            if let (SExpr::Atom(x), SExpr::Atom(y)) = (&sub[1], &sub[2]) {
                                start = Point2D::new(
                                    x.parse().unwrap_or(0.0),
                                    y.parse().unwrap_or(0.0),
                                );
                            }
                        }
                    }
                    "end" => {
                        if sub.len() >= 3 {
                            if let (SExpr::Atom(x), SExpr::Atom(y)) = (&sub[1], &sub[2]) {
                                end = Point2D::new(
                                    x.parse().unwrap_or(0.0),
                                    y.parse().unwrap_or(0.0),
                                );
                            }
                        }
                    }
                    "width" => {
                        if sub.len() >= 2 {
                            if let SExpr::Atom(w) = &sub[1] {
                                width = w.parse().unwrap_or(0.25);
                            }
                        }
                    }
                    "layer" => {
                        if sub.len() >= 2 {
                            if let SExpr::Atom(l) = &sub[1] {
                                if let Some(pl) = layer_from_kicad_name(l) {
                                    layer = pl;
                                }
                            }
                        }
                    }
                    "net" => {
                        if sub.len() >= 2 {
                            if let SExpr::Atom(n) = &sub[1] {
                                if let Ok(id) = n.parse::<u32>() {
                                    if let Some(name) = net_map.get(&id) {
                                        net = name.clone();
                                    }
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    Some(PcbTrace {
        id,
        net,
        layer,
        start,
        end,
        width,
    })
}

fn parse_via(items: &[SExpr], net_map: &HashMap<u32, String>, id: usize) -> Option<PcbVia> {
    let mut pos = Point2D::new(0.0, 0.0);
    let mut pad_dia = 0.60;
    let mut drill_dia = 0.30;
    let mut start_layer = PcbLayer::TopCopper;
    let mut end_layer = PcbLayer::BottomCopper;
    let mut net = String::new();

    for item in &items[1..] {
        if let SExpr::List(sub) = item {
            if sub.is_empty() {
                continue;
            }
            if let SExpr::Atom(tag) = &sub[0] {
                match tag.as_str() {
                    "at" => {
                        if sub.len() >= 3 {
                            if let (SExpr::Atom(x), SExpr::Atom(y)) = (&sub[1], &sub[2]) {
                                pos = Point2D::new(
                                    x.parse().unwrap_or(0.0),
                                    y.parse().unwrap_or(0.0),
                                );
                            }
                        }
                    }
                    "size" => {
                        if sub.len() >= 2 {
                            if let SExpr::Atom(s) = &sub[1] {
                                pad_dia = s.parse().unwrap_or(0.60);
                            }
                        }
                    }
                    "drill" => {
                        if sub.len() >= 2 {
                            if let SExpr::Atom(d) = &sub[1] {
                                drill_dia = d.parse().unwrap_or(0.30);
                            }
                        }
                    }
                    "layers" => {
                        if sub.len() >= 3 {
                            if let (SExpr::Atom(l1), SExpr::Atom(l2)) = (&sub[1], &sub[2]) {
                                if let Some(pl1) = layer_from_kicad_name(l1) {
                                    start_layer = pl1;
                                }
                                if let Some(pl2) = layer_from_kicad_name(l2) {
                                    end_layer = pl2;
                                }
                            }
                        }
                    }
                    "net" => {
                        if sub.len() >= 2 {
                            if let SExpr::Atom(n) = &sub[1] {
                                if let Ok(id) = n.parse::<u32>() {
                                    if let Some(name) = net_map.get(&id) {
                                        net = name.clone();
                                    }
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    Some(PcbVia {
        id,
        net,
        pos,
        drill_diameter: drill_dia,
        pad_diameter: pad_dia,
        start_layer,
        end_layer,
    })
}

/// Parse a full KiCad `.kicad_pcb` board file into a `PcbBoard`.
pub fn parse_kicad_pcb(input: &str) -> Result<PcbBoard, String> {
    let tokens = tokenize_sexpr(input);
    let (sexpr, _) = parse_sexpr(&tokens)?;

    match sexpr {
        SExpr::List(items) => {
            if items.is_empty() {
                return Err("Empty .kicad_pcb S-expression".into());
            }
            match &items[0] {
                SExpr::Atom(tag) if tag == "kicad_pcb" => {}
                _ => return Err("Root expression is not kicad_pcb".into()),
            }

            let mut board = PcbBoard::new(100.0, 80.0);
            let mut net_map: HashMap<u32, String> = HashMap::new();
            let mut next_fp_id = 1;
            let mut next_trace_id = 1;
            let mut next_via_id = 1;

            for item in &items[1..] {
                if let SExpr::List(sub) = item {
                    if sub.is_empty() {
                        continue;
                    }
                    if let SExpr::Atom(tag) = &sub[0] {
                        match tag.as_str() {
                            "net" => {
                                // (net 1 "VCC_3V3")
                                if sub.len() >= 3 {
                                    if let (SExpr::Atom(id_str), SExpr::Atom(name)) =
                                        (&sub[1], &sub[2])
                                    {
                                        if let Ok(id) = id_str.parse::<u32>() {
                                            net_map.insert(id, name.clone());
                                        }
                                    }
                                }
                            }
                            "layers" => {
                                for layer_sub in &sub[1..] {
                                    if let SExpr::List(layer_items) = layer_sub {
                                        if layer_items.len() >= 2 {
                                            if let SExpr::Atom(lname) = &layer_items[1] {
                                                if lname == "In1.Cu" || lname == "In2.Cu" {
                                                    board.stackup.copper_layers = 4;
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                            "gr_rect" => {
                                // (gr_rect (start 0 0) (end 100 80) ... (layer "Edge.Cuts"))
                                let mut start = (0.0, 0.0);
                                let mut end = (0.0, 0.0);
                                let mut is_edge_cuts = false;
                                for p in &sub[1..] {
                                    if let SExpr::List(psub) = p {
                                        if !psub.is_empty() {
                                            if let SExpr::Atom(ptag) = &psub[0] {
                                                match ptag.as_str() {
                                                    "start" => {
                                                        if psub.len() >= 3 {
                                                            if let (
                                                                SExpr::Atom(x),
                                                                SExpr::Atom(y),
                                                            ) = (&psub[1], &psub[2])
                                                            {
                                                                start = (
                                                                    x.parse::<f64>().unwrap_or(0.0),
                                                                    y.parse::<f64>().unwrap_or(0.0),
                                                                );
                                                            }
                                                        }
                                                    }
                                                    "end" => {
                                                        if psub.len() >= 3 {
                                                            if let (
                                                                SExpr::Atom(x),
                                                                SExpr::Atom(y),
                                                            ) = (&psub[1], &psub[2])
                                                            {
                                                                end = (
                                                                    x.parse::<f64>().unwrap_or(0.0),
                                                                    y.parse::<f64>().unwrap_or(0.0),
                                                                );
                                                            }
                                                        }
                                                    }
                                                    "layer" => {
                                                        if psub.len() >= 2 {
                                                            if let SExpr::Atom(l) = &psub[1] {
                                                                if l == "Edge.Cuts" {
                                                                    is_edge_cuts = true;
                                                                }
                                                            }
                                                        }
                                                    }
                                                    _ => {}
                                                }
                                            }
                                        }
                                    }
                                }
                                if is_edge_cuts {
                                    let w = (end.0 - start.0).abs();
                                    let h = (end.1 - start.1).abs();
                                    if w > 0.0 && h > 0.0 {
                                        board.outline.width = w;
                                        board.outline.height = h;
                                    }
                                }
                            }
                            "gr_line" => {
                                let mut start = (0.0, 0.0);
                                let mut end = (0.0, 0.0);
                                let mut is_edge_cuts = false;
                                for p in &sub[1..] {
                                    if let SExpr::List(psub) = p {
                                        if !psub.is_empty() {
                                            if let SExpr::Atom(ptag) = &psub[0] {
                                                match ptag.as_str() {
                                                    "start" => {
                                                        if psub.len() >= 3 {
                                                            if let (
                                                                SExpr::Atom(x),
                                                                SExpr::Atom(y),
                                                            ) = (&psub[1], &psub[2])
                                                            {
                                                                start = (
                                                                    x.parse::<f64>().unwrap_or(0.0),
                                                                    y.parse::<f64>().unwrap_or(0.0),
                                                                );
                                                            }
                                                        }
                                                    }
                                                    "end" => {
                                                        if psub.len() >= 3 {
                                                            if let (
                                                                SExpr::Atom(x),
                                                                SExpr::Atom(y),
                                                            ) = (&psub[1], &psub[2])
                                                            {
                                                                end = (
                                                                    x.parse::<f64>().unwrap_or(0.0),
                                                                    y.parse::<f64>().unwrap_or(0.0),
                                                                );
                                                            }
                                                        }
                                                    }
                                                    "layer" => {
                                                        if psub.len() >= 2 {
                                                            if let SExpr::Atom(l) = &psub[1] {
                                                                if l == "Edge.Cuts" {
                                                                    is_edge_cuts = true;
                                                                }
                                                            }
                                                        }
                                                    }
                                                    _ => {}
                                                }
                                            }
                                        }
                                    }
                                }
                                if is_edge_cuts {
                                    board.outline.width =
                                        board.outline.width.max(start.0.max(end.0));
                                    board.outline.height =
                                        board.outline.height.max(start.1.max(end.1));
                                }
                            }
                            "footprint" => {
                                if let Some(fp) = parse_footprint_in_pcb(sub, &net_map, next_fp_id)
                                {
                                    next_fp_id += 1;
                                    board.footprints.push(fp);
                                }
                            }
                            "segment" => {
                                if let Some(trace) = parse_segment(sub, &net_map, next_trace_id) {
                                    next_trace_id += 1;
                                    board.traces.push(trace);
                                }
                            }
                            "via" => {
                                if let Some(via) = parse_via(sub, &net_map, next_via_id) {
                                    next_via_id += 1;
                                    board.vias.push(via);
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }

            board.update_ratsnest_connectivity();
            Ok(board)
        }
        _ => Err("Expected S-expression list for kicad_pcb".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    pub fn test_kicad_mod_s_expression_parser() {
        let sample = r#"
        (footprint "Resistor_SMD:R_0603_1608Metric"
          (version 20240108)
          (generator "kicad_pcbnew")
          (layer "F.Cu")
          (descr "Resistor SMD 0603 (1608 Metric)")
          (fp_line (start -0.8 -0.4) (end 0.8 -0.4) (layer "F.SilkS"))
          (fp_line (start -0.8 0.4) (end 0.8 0.4) (layer "F.SilkS"))
          (fp_rect (start -1.45 -0.75) (end 1.45 0.75) (layer "F.CrtYd"))
          (pad "1" smd rect (at -0.825 0) (size 0.9 0.95) (layers "F.Cu" "F.Paste" "F.Mask"))
          (pad "2" smd rect (at 0.825 0) (size 0.9 0.95) (layers "F.Cu" "F.Paste" "F.Mask"))
        )
        "#;

        let fp = parse_kicad_mod(sample).expect("Should successfully parse KiCad footprint");
        assert_eq!(fp.package_name, "Resistor_SMD:R_0603_1608Metric");
        assert_eq!(fp.pads.len(), 2);
        assert_eq!(fp.pads[0].number, "1");
        assert_eq!(fp.pads[0].offset_x, -0.825);
        assert_eq!(fp.pads[1].number, "2");
        assert_eq!(fp.pads[1].offset_x, 0.825);
        assert_eq!(fp.silkscreen_lines.len(), 2);
        assert_eq!(fp.courtyard.len(), 4);

        // Test roundtrip serialization
        let serialized = serialize_kicad_mod(&fp);
        assert!(serialized.contains("(footprint \"Resistor_SMD:R_0603_1608Metric\""));
        assert!(serialized.contains("(pad \"1\" smd roundrect (at -0.8250 0.0000)"));

        let fp2 = parse_kicad_mod(&serialized).expect("Should re-parse serialized footprint");
        assert_eq!(fp2.package_name, fp.package_name);
        assert_eq!(fp2.pads.len(), fp.pads.len());
        assert_eq!(fp2.pads[0].offset_x, fp.pads[0].offset_x);
        assert_eq!(fp2.silkscreen_lines.len(), fp.silkscreen_lines.len());
    }

    #[test]
    pub fn test_official_kicad_resistor_0603_dimensions() {
        // Literal snippet from KiCad's official Resistor_SMD.pretty/R_0603_1608Metric.kicad_mod
        let official_mod = r#"(footprint "R_0603_1608Metric"
	(version 20260206)
	(generator "kicad-footprint-generator")
	(layer "F.Cu")
	(descr "Resistor SMD 0603 (1608 Metric), square (rectangular) end terminal, IPC-7351 nominal")
	(tags "resistor")
	(property "Reference" "REF**"
		(at 0 -1.43 0)
		(layer "F.SilkS")
	)
	(property "Value" "R_0603_1608Metric"
		(at 0 1.43 0)
		(layer "F.Fab")
	)
	(fp_line
		(start -0.237258 -0.5225)
		(end 0.237258 -0.5225)
		(stroke (width 0.12) (type solid))
		(layer "F.SilkS")
	)
	(fp_line
		(start -0.237258 0.5225)
		(end 0.237258 0.5225)
		(stroke (width 0.12) (type solid))
		(layer "F.SilkS")
	)
	(fp_rect
		(start -1.48 -0.73)
		(end 1.48 0.73)
		(stroke (width 0.05) (type solid))
		(layer "F.CrtYd")
	)
	(pad "1" smd roundrect
		(at -0.825 0)
		(size 0.8 0.95)
		(layers "F.Cu" "F.Mask" "F.Paste")
		(roundrect_rratio 0.25)
	)
	(pad "2" smd roundrect
		(at 0.825 0)
		(size 0.8 0.95)
		(layers "F.Cu" "F.Mask" "F.Paste")
		(roundrect_rratio 0.25)
	)
)"#;

        let fp = parse_kicad_mod(official_mod).expect("Parse official KiCad 0603 resistor");
        assert_eq!(fp.package_name, "R_0603_1608Metric");
        assert_eq!(fp.pads.len(), 2);

        // Pad 1 exact KiCad dimensions
        assert_eq!(fp.pads[0].number, "1");
        assert!((fp.pads[0].offset_x - (-0.825)).abs() < 1e-4);
        assert!((fp.pads[0].offset_y - 0.0).abs() < 1e-4);
        if let PadShape::Rect { width, height } = fp.pads[0].shape {
            assert!((width - 0.8).abs() < 1e-4, "Width must match 0.80 mm");
            assert!((height - 0.95).abs() < 1e-4, "Height must match 0.95 mm");
        } else {
            panic!("Expected rectangular/roundrect pad");
        }

        // Pad 2 exact KiCad dimensions
        assert_eq!(fp.pads[1].number, "2");
        assert!((fp.pads[1].offset_x - 0.825).abs() < 1e-4);
        if let PadShape::Rect { width, height } = fp.pads[1].shape {
            assert!((width - 0.8).abs() < 1e-4, "Width must match 0.80 mm");
            assert!((height - 0.95).abs() < 1e-4, "Height must match 0.95 mm");
        } else {
            panic!("Expected rectangular/roundrect pad");
        }
    }

    #[test]
    pub fn test_parse_kicad_pcb_roundtrip() {
        use crate::kicad_pcb_export::export_kicad_pcb;

        let mut board = PcbBoard::new(120.0, 90.0);
        board.add_trace(
            "Net_Power",
            PcbLayer::TopCopper,
            Point2D::new(15.0, 25.0),
            Point2D::new(45.0, 25.0),
            0.50,
        );
        board.add_trace(
            "Net_Signal",
            PcbLayer::BottomCopper,
            Point2D::new(20.0, 35.0),
            Point2D::new(60.0, 35.0),
            0.25,
        );
        board.add_multilayer_via(
            "Net_Power",
            Point2D::new(45.0, 25.0),
            0.40,
            0.80,
            PcbLayer::TopCopper,
            PcbLayer::BottomCopper,
        );

        let mut fp = PcbFootprint::new(1, "R1", "10k", "R_0603_1608Metric", 30.0, 40.0);
        fp.pads.push(PcbPad::new_smd_rect(
            "1",
            -0.825,
            0.0,
            0.8,
            0.95,
            PcbLayer::TopCopper,
        ));
        fp.pads[0].net = Some("Net_Power".into());
        fp.pads.push(PcbPad::new_smd_rect(
            "2",
            0.825,
            0.0,
            0.8,
            0.95,
            PcbLayer::TopCopper,
        ));
        fp.pads[1].net = Some("Net_Signal".into());
        board.footprints.push(fp);

        let exported = export_kicad_pcb(&board);
        let parsed = parse_kicad_pcb(&exported).expect("Parse exported kicad_pcb");

        assert_eq!(parsed.outline.width, 120.0);
        assert_eq!(parsed.outline.height, 90.0);
        assert_eq!(parsed.traces.len(), 2);
        assert_eq!(parsed.traces[0].net, "Net_Power");
        assert_eq!(parsed.traces[0].layer, PcbLayer::TopCopper);
        assert!((parsed.traces[0].start.x - 15.0).abs() < 1e-4);
        assert!((parsed.traces[0].start.y - 25.0).abs() < 1e-4);
        assert!((parsed.traces[0].end.x - 45.0).abs() < 1e-4);
        assert!((parsed.traces[0].end.y - 25.0).abs() < 1e-4);
        assert!((parsed.traces[0].width - 0.50).abs() < 1e-4);

        assert_eq!(parsed.vias.len(), 1);
        assert_eq!(parsed.vias[0].net, "Net_Power");
        assert!((parsed.vias[0].pos.x - 45.0).abs() < 1e-4);
        assert!((parsed.vias[0].pos.y - 25.0).abs() < 1e-4);

        assert_eq!(parsed.footprints.len(), 1);
        assert_eq!(parsed.footprints[0].ref_des, "R1");
        assert!((parsed.footprints[0].pos_x - 30.0).abs() < 1e-4);
        assert!((parsed.footprints[0].pos_y - 40.0).abs() < 1e-4);
        assert_eq!(parsed.footprints[0].pads.len(), 2);
        assert_eq!(parsed.footprints[0].pads[0].net, Some("Net_Power".into()));
        assert_eq!(parsed.footprints[0].pads[1].net, Some("Net_Signal".into()));
    }

    #[test]
    pub fn test_kicad_pcb_coordinate_accuracy_known_answer() {
        use crate::kicad_pcb_export::export_kicad_pcb;

        // Known-answer layout: two traces separated by exactly 0.300 mm
        let mut board = PcbBoard::new(100.0, 80.0);
        board.add_trace(
            "Net_A",
            PcbLayer::TopCopper,
            Point2D::new(10.000, 20.000),
            Point2D::new(30.000, 20.000),
            0.250,
        );
        board.add_trace(
            "Net_B",
            PcbLayer::TopCopper,
            Point2D::new(10.000, 20.300),
            Point2D::new(30.000, 20.300),
            0.250,
        );

        let exported = export_kicad_pcb(&board);
        let parsed = parse_kicad_pcb(&exported).expect("Parse board with known traces");

        // Verify parsed positions match with sub-micrometer precision
        let t_a = parsed
            .traces
            .iter()
            .find(|t| t.net == "Net_A")
            .expect("Net_A trace");
        let t_b = parsed
            .traces
            .iter()
            .find(|t| t.net == "Net_B")
            .expect("Net_B trace");

        assert!((t_a.start.x - 10.0).abs() < 1e-4);
        assert!((t_a.start.y - 20.0).abs() < 1e-4);
        assert!((t_b.start.x - 10.0).abs() < 1e-4);
        assert!((t_b.start.y - 20.300).abs() < 1e-4);

        // Verify canvas coordinate transform math:
        // Screen Y distance = scale * (20.300 - 20.000)
        let scale = 15.0_f32; // 15 px/mm
        let origin_y = 50.0_f32;
        let screen_y_a = origin_y + (t_a.start.y as f32) * scale;
        let screen_y_b = origin_y + (t_b.start.y as f32) * scale;
        let screen_dist = screen_y_b - screen_y_a;
        assert!(
            (screen_dist - 4.5).abs() < 1e-3,
            "Screen distance must equal exactly 4.5 px for 0.300 mm at 15 px/mm"
        );
    }
}
