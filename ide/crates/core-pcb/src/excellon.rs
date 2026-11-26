//! Excellon NC Drill File Exporter.
//!
//! Generates standard metric Excellon drill files with tool table definition (T01C...),
//! absolute coordinate commands, and end of program terminator (M30).

use crate::board::PcbBoard;
use crate::footprint::PadType;
use std::collections::HashMap;

pub struct ExcellonExporter;

impl ExcellonExporter {
    pub fn export_drill(board: &PcbBoard) -> String {
        let mut out = String::new();
        out.push_str("M48\n");
        out.push_str("; DRILL file {Embedded Studio PCB Engine} date 2026\n");
        out.push_str("; FORMAT={-:-/ absolute / metric / decimal}\n");
        out.push_str("METRIC,TZ\n");
        out.push_str("FMAT,2\n");

        // Collect all distinct drill diameters
        let mut tools: HashMap<String, (usize, f64, Vec<(f64, f64)>)> = HashMap::new();
        let mut next_tool = 1;

        // Vias
        for via in &board.vias {
            let key = format!("{:.3}", via.drill_diameter);
            let entry = tools.entry(key).or_insert_with(|| {
                let id = next_tool;
                next_tool += 1;
                (id, via.drill_diameter, Vec::new())
            });
            entry.2.push((via.pos.x, via.pos.y));
        }

        // Footprint Through-Hole pads
        for fp in &board.footprints {
            for pad in &fp.pads {
                if let PadType::ThroughHole { drill_diameter } = pad.pad_type {
                    let key = format!("{:.3}", drill_diameter);
                    let entry = tools.entry(key).or_insert_with(|| {
                        let id = next_tool;
                        next_tool += 1;
                        (id, drill_diameter, Vec::new())
                    });
                    let pos = fp.pad_absolute_position(pad);
                    entry.2.push((pos.x, pos.y));
                }
            }
        }

        let mut sorted_tools: Vec<_> = tools.values().collect();
        sorted_tools.sort_by_key(|t| t.0);

        // Header tool table
        for (id, drill, _) in &sorted_tools {
            out.push_str(&format!("T{:02}C{:.3}\n", id, drill));
        }

        out.push_str("%\n");
        out.push_str("G90\n");
        out.push_str("G05\n");

        // Coordinates per tool
        for (id, _, holes) in &sorted_tools {
            out.push_str(&format!("T{:02}\n", id));
            for (x, y) in holes {
                out.push_str(&format!("X{:.3}Y{:.3}\n", x, y));
            }
        }

        out.push_str("M30\n");
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::PcbBoard;
    use crate::geometry::Point2D;

    #[test]
    pub fn test_excellon_export_structure() {
        let mut board = PcbBoard::new(100.0, 80.0);
        board.add_via("Net_1", Point2D::new(25.0, 30.0), 0.30, 0.60);
        board.add_via("Net_2", Point2D::new(45.0, 50.0), 0.40, 0.80);

        let drill_file = ExcellonExporter::export_drill(&board);
        assert!(drill_file.contains("M48"));
        assert!(drill_file.contains("METRIC,TZ"));
        assert!(drill_file.contains("T01C0.300"));
        assert!(drill_file.contains("T02C0.400"));
        assert!(drill_file.contains("X25.000Y30.000"));
        assert!(drill_file.contains("X45.000Y50.000"));
        assert!(drill_file.contains("M30"));
    }
}
