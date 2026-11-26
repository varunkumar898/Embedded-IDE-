//! KiCad `.kicad_mod` S-Expression Parser and Footprint Importer.

use crate::footprint::{PadShape, PadType, PcbFootprint, PcbPad};
use crate::layer::PcbLayer;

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
                                if let Some(pad) = parse_pad(sub) {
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

fn parse_pad(items: &[SExpr]) -> Option<PcbPad> {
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
        layer: PcbLayer::TopCopper,
        net: None,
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
}
