//! KiCad `.kicad_sym` S-Expression Symbol Parser and Serializer.
//!
//! Conforms to KiCad's published symbol library format specification:
//! <https://dev-docs.kicad.org/en/file-formats/>
//! Licensed under Creative Commons Attribution-ShareAlike 4.0 International (CC-BY-SA 4.0).

use crate::kicad_parser::{parse_sexpr, tokenize_sexpr, SExpr};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Electrical pin in a KiCad schematic symbol
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KiCadSymbolPin {
    pub number: String,
    pub name: String,
    pub electrical_type: String, // "passive", "input", "output", "bidirectional", "power_in", etc.
    pub pos_x: f64,
    pub pos_y: f64,
    pub rotation_deg: i32,
    pub length: f64,
}

/// A parsed KiCad schematic symbol
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KiCadSymbol {
    pub name: String,
    pub reference_prefix: String,
    pub default_value: String,
    pub default_footprint: String,
    pub datasheet: String,
    pub description: String,
    /// Name of the parent symbol when this symbol uses `(extends "Parent")`.
    #[serde(default)]
    pub extends: Option<String>,
    pub pins: Vec<KiCadSymbolPin>,
    pub rectangles: Vec<((f64, f64), (f64, f64))>,
    pub lines: Vec<((f64, f64), (f64, f64))>,
    pub circles: Vec<((f64, f64), f64)>,
}

impl Default for KiCadSymbol {
    fn default() -> Self {
        Self {
            name: String::new(),
            reference_prefix: "U".into(),
            default_value: String::new(),
            default_footprint: String::new(),
            datasheet: "~".into(),
            description: String::new(),
            extends: None,
            pins: Vec::new(),
            rectangles: Vec::new(),
            lines: Vec::new(),
            circles: Vec::new(),
        }
    }
}

/// Parse a `.kicad_sym` library file into a list of `KiCadSymbol`s
pub fn parse_kicad_sym(input: &str) -> Result<Vec<KiCadSymbol>, String> {
    let tokens = tokenize_sexpr(input);
    let (sexpr, _) = parse_sexpr(&tokens)?;

    match sexpr {
        SExpr::List(root_items) => {
            if root_items.is_empty() {
                return Err("Empty S-expression".into());
            }
            match &root_items[0] {
                SExpr::Atom(tag) if tag == "kicad_symbol_lib" => {}
                _ => return Err("Root expression is not kicad_symbol_lib".into()),
            }

            let mut symbols = Vec::new();
            for item in &root_items[1..] {
                if let SExpr::List(sub) = item {
                    if !sub.is_empty() {
                        if let SExpr::Atom(tag) = &sub[0] {
                            if tag == "symbol" && sub.len() > 1 {
                                if let Some(sym) = parse_single_symbol(sub) {
                                    symbols.push(sym);
                                }
                            }
                        }
                    }
                }
            }

            resolve_symbol_inheritance(&mut symbols);

            Ok(symbols)
        }
        _ => Err("Expected root S-expression list".into()),
    }
}

/// Resolve `(extends "Parent")` inheritance chains.
///
/// KiCad exports many catalogue parts as derived symbols that only override
/// properties while inheriting pins and graphics from a base symbol (for
/// example `STM32F401RETx` extends `STM32F401R_D-E_Tx`). Without this pass a
/// derived symbol would appear to have zero pins.
fn resolve_symbol_inheritance(symbols: &mut [KiCadSymbol]) {
    let index: HashMap<String, usize> = symbols
        .iter()
        .enumerate()
        .map(|(i, s)| (s.name.clone(), i))
        .collect();

    fn resolve(
        idx: usize,
        symbols: &mut [KiCadSymbol],
        index: &HashMap<String, usize>,
        depth: usize,
    ) {
        if depth > 32 {
            return;
        }
        let Some(parent_name) = symbols[idx].extends.clone() else {
            return;
        };
        let Some(&parent_idx) = index.get(&parent_name) else {
            return;
        };
        if parent_idx == idx {
            return;
        }

        // Resolve the parent first so multi-level chains work.
        resolve(parent_idx, symbols, index, depth + 1);

        let parent = symbols[parent_idx].clone();
        let child = &mut symbols[idx];

        if child.pins.is_empty() {
            child.pins = parent.pins;
        }
        if child.rectangles.is_empty() {
            child.rectangles = parent.rectangles;
        }
        if child.lines.is_empty() {
            child.lines = parent.lines;
        }
        if child.circles.is_empty() {
            child.circles = parent.circles;
        }
        if child.default_footprint.is_empty() {
            child.default_footprint = parent.default_footprint;
        }
        if child.datasheet.is_empty() || child.datasheet == "~" {
            child.datasheet = parent.datasheet;
        }
        if child.description.is_empty() {
            child.description = parent.description;
        }
    }

    for i in 0..symbols.len() {
        resolve(i, symbols, &index, 0);
    }
}

fn parse_single_symbol(items: &[SExpr]) -> Option<KiCadSymbol> {
    let name = match &items[1] {
        SExpr::Atom(n) => n.clone(),
        _ => return None,
    };

    let mut sym = KiCadSymbol {
        name,
        ..Default::default()
    };

    for item in &items[2..] {
        if let SExpr::List(sub) = item {
            if sub.is_empty() {
                continue;
            }
            if let SExpr::Atom(tag) = &sub[0] {
                match tag.as_str() {
                    "property" => parse_property(sub, &mut sym),
                    "extends" => {
                        if sub.len() >= 2 {
                            if let SExpr::Atom(parent) = &sub[1] {
                                sym.extends = Some(parent.clone());
                            }
                        }
                    }
                    "symbol" => {
                        // Sub-units or graphical symbols
                        parse_symbol_body(sub, &mut sym);
                    }
                    _ => {}
                }
            }
        }
    }

    Some(sym)
}

fn parse_property(items: &[SExpr], sym: &mut KiCadSymbol) {
    if items.len() < 3 {
        return;
    }
    let key = match &items[1] {
        SExpr::Atom(k) => k.as_str(),
        _ => return,
    };
    let val = match &items[2] {
        SExpr::Atom(v) => v.clone(),
        _ => return,
    };

    match key {
        "Reference" => sym.reference_prefix = val,
        "Value" => sym.default_value = val,
        "Footprint" => sym.default_footprint = val,
        "Datasheet" => sym.datasheet = val,
        "Description" => sym.description = val,
        _ => {}
    }
}

fn parse_symbol_body(items: &[SExpr], sym: &mut KiCadSymbol) {
    for item in &items[2..] {
        if let SExpr::List(sub) = item {
            if sub.is_empty() {
                continue;
            }
            if let SExpr::Atom(tag) = &sub[0] {
                match tag.as_str() {
                    "pin" => {
                        if let Some(pin) = parse_pin(sub) {
                            sym.pins.push(pin);
                        }
                    }
                    "rectangle" => {
                        if let Some(rect) = parse_rect(sub) {
                            sym.rectangles.push(rect);
                        }
                    }
                    "polyline" => {
                        if let Some(line) = parse_line(sub) {
                            sym.lines.push(line);
                        }
                    }
                    "circle" => {
                        if let Some(circ) = parse_circle(sub) {
                            sym.circles.push(circ);
                        }
                    }
                    _ => {}
                }
            }
        }
    }
}

fn parse_pin(items: &[SExpr]) -> Option<KiCadSymbolPin> {
    // (pin <type> <shape> (at X Y R) (length L) (name "...") (number "..."))
    if items.len() < 4 {
        return None;
    }
    let electrical_type = match &items[1] {
        SExpr::Atom(t) => t.clone(),
        _ => "passive".into(),
    };

    let mut pos_x = 0.0;
    let mut pos_y = 0.0;
    let mut rotation_deg = 0;
    let mut length = 2.54;
    let mut name = String::new();
    let mut number = String::new();

    for item in &items[3..] {
        if let SExpr::List(sub) = item {
            if sub.is_empty() {
                continue;
            }
            if let SExpr::Atom(tag) = &sub[0] {
                match tag.as_str() {
                    "at" => {
                        if sub.len() >= 3 {
                            if let (SExpr::Atom(x), SExpr::Atom(y)) = (&sub[1], &sub[2]) {
                                pos_x = x.parse::<f64>().unwrap_or(0.0);
                                pos_y = y.parse::<f64>().unwrap_or(0.0);
                            }
                        }
                        if sub.len() >= 4 {
                            if let SExpr::Atom(r) = &sub[3] {
                                rotation_deg = r.parse::<i32>().unwrap_or(0);
                            }
                        }
                    }
                    "length" => {
                        if sub.len() >= 2 {
                            if let SExpr::Atom(l) = &sub[1] {
                                length = l.parse::<f64>().unwrap_or(2.54);
                            }
                        }
                    }
                    "name" => {
                        if sub.len() >= 2 {
                            if let SExpr::Atom(n) = &sub[1] {
                                name = n.clone();
                            }
                        }
                    }
                    "number" => {
                        if sub.len() >= 2 {
                            if let SExpr::Atom(n) = &sub[1] {
                                number = n.clone();
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    Some(KiCadSymbolPin {
        number,
        name,
        electrical_type,
        pos_x,
        pos_y,
        rotation_deg,
        length,
    })
}

fn parse_rect(items: &[SExpr]) -> Option<((f64, f64), (f64, f64))> {
    let mut start = (0.0, 0.0);
    let mut end = (0.0, 0.0);
    for item in &items[1..] {
        if let SExpr::List(sub) = item {
            if sub.is_empty() {
                continue;
            }
            if let SExpr::Atom(tag) = &sub[0] {
                match tag.as_str() {
                    "start" if sub.len() >= 3 => {
                        if let (SExpr::Atom(x), SExpr::Atom(y)) = (&sub[1], &sub[2]) {
                            start = (
                                x.parse::<f64>().unwrap_or(0.0),
                                y.parse::<f64>().unwrap_or(0.0),
                            );
                        }
                    }
                    "end" if sub.len() >= 3 => {
                        if let (SExpr::Atom(x), SExpr::Atom(y)) = (&sub[1], &sub[2]) {
                            end = (
                                x.parse::<f64>().unwrap_or(0.0),
                                y.parse::<f64>().unwrap_or(0.0),
                            );
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    Some((start, end))
}

fn parse_line(items: &[SExpr]) -> Option<((f64, f64), (f64, f64))> {
    for item in &items[1..] {
        if let SExpr::List(sub) = item {
            if !sub.is_empty() {
                if let SExpr::Atom(tag) = &sub[0] {
                    if tag == "pts" && sub.len() >= 3 {
                        let p1 = extract_xy(&sub[1]);
                        let p2 = extract_xy(&sub[2]);
                        if let (Some(start), Some(end)) = (p1, p2) {
                            return Some((start, end));
                        }
                    }
                }
            }
        }
    }
    None
}

fn extract_xy(expr: &SExpr) -> Option<(f64, f64)> {
    if let SExpr::List(items) = expr {
        if items.len() >= 3 {
            if let SExpr::Atom(tag) = &items[0] {
                if tag == "xy" {
                    if let (SExpr::Atom(x), SExpr::Atom(y)) = (&items[1], &items[2]) {
                        return Some((
                            x.parse::<f64>().unwrap_or(0.0),
                            y.parse::<f64>().unwrap_or(0.0),
                        ));
                    }
                }
            }
        }
    }
    None
}

fn parse_circle(items: &[SExpr]) -> Option<((f64, f64), f64)> {
    let mut center = (0.0, 0.0);
    let mut radius = 1.0;
    for item in &items[1..] {
        if let SExpr::List(sub) = item {
            if sub.is_empty() {
                continue;
            }
            if let SExpr::Atom(tag) = &sub[0] {
                match tag.as_str() {
                    "center" if sub.len() >= 3 => {
                        if let (SExpr::Atom(x), SExpr::Atom(y)) = (&sub[1], &sub[2]) {
                            center = (
                                x.parse::<f64>().unwrap_or(0.0),
                                y.parse::<f64>().unwrap_or(0.0),
                            );
                        }
                    }
                    "radius" if sub.len() >= 2 => {
                        if let SExpr::Atom(r) = &sub[1] {
                            radius = r.parse::<f64>().unwrap_or(1.0);
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    Some((center, radius))
}

/// Serialize a list of `KiCadSymbol`s back into a valid `.kicad_sym` S-expression string
pub fn serialize_kicad_sym(symbols: &[KiCadSymbol]) -> String {
    let mut out = String::with_capacity(8 * 1024);
    out.push_str("(kicad_symbol_lib\n");
    out.push_str("  (version 20231120)\n");
    out.push_str("  (generator \"Embedded_Studio\")\n");
    out.push_str("  (generator_version \"0.1.0\")\n");

    for sym in symbols {
        out.push_str(&format!("  (symbol \"{}\"\n", sym.name));
        out.push_str("    (pin_numbers hide)\n");
        out.push_str("    (pin_names (offset 0))\n");
        out.push_str("    (in_bom yes)\n");
        out.push_str("    (on_board yes)\n");
        out.push_str(&format!(
            "    (property \"Reference\" \"{}\" (at 0 2 0) (effects (font (size 1.27 1.27))))\n",
            sym.reference_prefix
        ));
        out.push_str(&format!(
            "    (property \"Value\" \"{}\" (at 0 -2 0) (effects (font (size 1.27 1.27))))\n",
            sym.default_value
        ));
        out.push_str(&format!(
            "    (property \"Footprint\" \"{}\" (at 0 -4 0) (effects (font (size 1.27 1.27)) hide))\n",
            sym.default_footprint
        ));
        out.push_str(&format!(
            "    (property \"Datasheet\" \"{}\" (at 0 0 0) (effects (font (size 1.27 1.27)) hide))\n",
            sym.datasheet
        ));
        out.push_str(&format!(
            "    (property \"Description\" \"{}\" (at 0 0 0) (effects (font (size 1.27 1.27)) hide))\n",
            sym.description
        ));

        // Sub-symbol 1: Graphics
        out.push_str(&format!("    (symbol \"{}_0_1\"\n", sym.name));
        for (start, end) in &sym.rectangles {
            out.push_str(&format!(
                "      (rectangle (start {:.4} {:.4}) (end {:.4} {:.4}) (stroke (width 0.254) (type default)) (fill (type none)))\n",
                start.0, start.1, end.0, end.1
            ));
        }
        for (start, end) in &sym.lines {
            out.push_str(&format!(
                "      (polyline (pts (xy {:.4} {:.4}) (xy {:.4} {:.4})) (stroke (width 0.254) (type default)))\n",
                start.0, start.1, end.0, end.1
            ));
        }
        for (center, radius) in &sym.circles {
            out.push_str(&format!(
                "      (circle (center {:.4} {:.4}) (radius {:.4}) (stroke (width 0.254) (type default)) (fill (type none)))\n",
                center.0, center.1, radius
            ));
        }
        out.push_str("    )\n");

        // Sub-symbol 2: Pins
        out.push_str(&format!("    (symbol \"{}_1_1\"\n", sym.name));
        for pin in &sym.pins {
            out.push_str(&format!(
                "      (pin {} line (at {:.4} {:.4} {}) (length {:.4})\n",
                pin.electrical_type, pin.pos_x, pin.pos_y, pin.rotation_deg, pin.length
            ));
            out.push_str(&format!(
                "        (name \"{}\" (effects (font (size 1.27 1.27))))\n",
                pin.name
            ));
            out.push_str(&format!(
                "        (number \"{}\" (effects (font (size 1.27 1.27))))\n",
                pin.number
            ));
            out.push_str("      )\n");
        }
        out.push_str("    )\n");

        out.push_str("  )\n");
    }

    out.push_str(")\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    pub fn test_parse_and_reserialize_kicad_sym_roundtrip() {
        let sample = r#"(kicad_symbol_lib
  (version 20231120)
  (generator "kicad_symbol_editor")
  (symbol "Device:R"
    (pin_numbers hide)
    (pin_names (offset 0))
    (in_bom yes)
    (on_board yes)
    (property "Reference" "R" (at 2.032 0 90) (effects (font (size 1.27 1.27))))
    (property "Value" "R" (at 0 0 90) (effects (font (size 1.27 1.27))))
    (property "Footprint" "Resistor_SMD:R_0603_1608Metric" (at -1.778 0 90) (effects (font (size 1.27 1.27)) hide))
    (property "Datasheet" "~" (at 0 0 0) (effects (font (size 1.27 1.27)) hide))
    (property "Description" "Resistor" (at 0 0 0) (effects (font (size 1.27 1.27)) hide))
    (symbol "Device:R_0_1"
      (rectangle (start -1.016 -2.54) (end 1.016 2.54) (stroke (width 0.254) (type default)) (fill (type none)))
    )
    (symbol "Device:R_1_1"
      (pin passive line (at 0 3.81 270) (length 1.27)
        (name "~" (effects (font (size 1.27 1.27))))
        (number "1" (effects (font (size 1.27 1.27))))
      )
      (pin passive line (at 0 -3.81 90) (length 1.27)
        (name "~" (effects (font (size 1.27 1.27))))
        (number "2" (effects (font (size 1.27 1.27))))
      )
    )
  )
)"#;

        let symbols = parse_kicad_sym(sample).expect("Should parse symbol lib");
        assert_eq!(symbols.len(), 1);
        let r = &symbols[0];
        assert_eq!(r.name, "Device:R");
        assert_eq!(r.reference_prefix, "R");
        assert_eq!(r.default_value, "R");
        assert_eq!(r.default_footprint, "Resistor_SMD:R_0603_1608Metric");
        assert_eq!(r.description, "Resistor");
        assert_eq!(r.pins.len(), 2);
        assert_eq!(r.pins[0].number, "1");
        assert_eq!(r.pins[0].electrical_type, "passive");
        assert_eq!(r.pins[1].number, "2");
        assert_eq!(r.rectangles.len(), 1);

        // Re-serialize
        let serialized = serialize_kicad_sym(&symbols);
        assert!(serialized.contains("(symbol \"Device:R\""));
        assert!(serialized.contains("(property \"Reference\" \"R\""));
        assert!(serialized.contains("(pin passive line"));

        // Parse re-serialized output and confirm structural equivalence
        let symbols2 = parse_kicad_sym(&serialized).expect("Should re-parse serialized symbol");
        assert_eq!(symbols2.len(), 1);
        let r2 = &symbols2[0];
        assert_eq!(r2.name, r.name);
        assert_eq!(r2.reference_prefix, r.reference_prefix);
        assert_eq!(r2.pins.len(), r.pins.len());
        assert_eq!(r2.pins[0].number, r.pins[0].number);
        assert_eq!(r2.rectangles.len(), r.rectangles.len());
    }

    #[test]
    pub fn test_parse_resolves_extends_inheritance() {
        let sample = r#"(kicad_symbol_lib
  (version 20231120)
  (generator "kicad_symbol_editor")
  (symbol "Base_Part"
    (property "Reference" "U" (at 0 0 0) (effects (font (size 1.27 1.27))))
    (property "Value" "Base_Part" (at 0 0 0) (effects (font (size 1.27 1.27))))
    (property "Footprint" "Package_QFP:LQFP-64_10x10mm_P0.5mm" (at 0 0 0) (effects (font (size 1.27 1.27)) hide))
    (property "Datasheet" "https://example.invalid/ds.pdf" (at 0 0 0) (effects (font (size 1.27 1.27)) hide))
    (symbol "Base_Part_1_1"
      (pin bidirectional line (at 0 0 0) (length 2.54)
        (name "PA0" (effects (font (size 1.27 1.27))))
        (number "1" (effects (font (size 1.27 1.27))))
      )
      (pin power_in line (at 0 0 0) (length 2.54)
        (name "VDD" (effects (font (size 1.27 1.27))))
        (number "2" (effects (font (size 1.27 1.27))))
      )
    )
  )
  (symbol "Derived_Part"
    (extends "Base_Part")
    (property "Reference" "U" (at 0 0 0) (effects (font (size 1.27 1.27))))
    (property "Value" "Derived_Part" (at 0 0 0) (effects (font (size 1.27 1.27))))
  )
)"#;

        let symbols = parse_kicad_sym(sample).expect("parse inheritance sample");
        assert_eq!(symbols.len(), 2);

        let derived = symbols
            .iter()
            .find(|s| s.name == "Derived_Part")
            .expect("derived symbol present");
        assert_eq!(derived.extends.as_deref(), Some("Base_Part"));
        assert_eq!(derived.default_value, "Derived_Part");
        assert_eq!(derived.pins.len(), 2, "pins must be inherited from parent");
        assert_eq!(derived.pins[0].name, "PA0");
        assert_eq!(
            derived.default_footprint,
            "Package_QFP:LQFP-64_10x10mm_P0.5mm"
        );
        assert_eq!(derived.datasheet, "https://example.invalid/ds.pdf");
    }
}
