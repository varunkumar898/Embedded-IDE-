//! Design Rule Check (DRC) Data Model & Legacy Checker.
//!
//! **Authoritative DRC:** `crate::kicad_cli::KiCadCli::run_drc` (`kicad-cli pcb drc`).
//! `DrcEngine::check` below is **legacy / disabled** for UI use and retained only
//! for backwards-compatible unit tests.

use crate::board::PcbBoard;
use crate::footprint::PadShape;
use crate::geometry::Rect2D;
use crate::layer::PcbLayer;
use serde::{Deserialize, Serialize};

fn default_severity() -> String {
    "error".into()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DrcViolation {
    pub rule_name: String,
    #[serde(default = "default_severity")]
    pub severity: String, // "error" or "warning"
    pub net_name: String,
    pub location: (f64, f64), // mm
    pub actual_value: f64,    // mm (measured)
    pub required_value: f64,  // mm (rule threshold)
    pub description: String,
}

/// LEGACY / DISABLED: Do not use in production UI; use `KiCadCli::run_drc` instead.
pub struct DrcEngine;

impl DrcEngine {
    #[deprecated(
        note = "LEGACY / DISABLED: Use KiCadCli::run_drc as the authoritative DRC source of truth"
    )]
    pub fn check(board: &PcbBoard) -> Vec<DrcViolation> {
        let mut violations = Vec::new();

        // 1. Unrouted Net Checks
        for r in &board.ratsnest {
            if !r.is_routed {
                violations.push(DrcViolation {
                    rule_name: "Unrouted Net".into(),
                    severity: "error".into(),
                    net_name: r.net.clone(),
                    location: (r.from_pos.x, r.from_pos.y),
                    actual_value: 0.0,
                    required_value: 1.0,
                    description: format!(
                        "Unrouted connection on net '{}' between {}:{} and {}:{}",
                        r.net, r.from_comp, r.from_pad, r.to_comp, r.to_pad
                    ),
                });
            }
        }

        // 2. Minimum Trace Width Checks
        for trace in &board.traces {
            let class = board.get_net_class_for_net(&trace.net);
            let min_width = class.trace_width * 0.80; // 80% tolerance or class limit
            if trace.width < min_width - 1e-4 {
                let mid_x = (trace.start.x + trace.end.x) / 2.0;
                let mid_y = (trace.start.y + trace.end.y) / 2.0;
                violations.push(DrcViolation {
                    rule_name: "Minimum Trace Width".into(),
                    severity: "error".into(),
                    net_name: trace.net.clone(),
                    location: (mid_x, mid_y),
                    actual_value: trace.width,
                    required_value: class.trace_width,
                    description: format!(
                        "Trace width ({:.3} mm) is less than required minimum ({:.3} mm) on net '{}'",
                        trace.width, class.trace_width, trace.net
                    ),
                });
            }
        }

        // 3. Minimum Drill / Annular Ring Checks
        for via in &board.vias {
            let min_drill = 0.20; // 0.20 mm standard minimum drill
            if via.drill_diameter < min_drill {
                violations.push(DrcViolation {
                    rule_name: "Minimum Drill Size".into(),
                    severity: "error".into(),
                    net_name: via.net.clone(),
                    location: (via.pos.x, via.pos.y),
                    actual_value: via.drill_diameter,
                    required_value: min_drill,
                    description: format!(
                        "Via drill ({:.3} mm) is below minimum allowed ({:.3} mm)",
                        via.drill_diameter, min_drill
                    ),
                });
            }
            let annular_ring = (via.pad_diameter - via.drill_diameter) / 2.0;
            let min_annular = 0.125;
            if annular_ring < min_annular {
                violations.push(DrcViolation {
                    rule_name: "Minimum Annular Ring".into(),
                    severity: "error".into(),
                    net_name: via.net.clone(),
                    location: (via.pos.x, via.pos.y),
                    actual_value: annular_ring,
                    required_value: min_annular,
                    description: format!(
                        "Via annular ring ({:.3} mm) is below minimum ({:.3} mm)",
                        annular_ring, min_annular
                    ),
                });
            }
        }

        // 4. Trace-to-Trace Clearance Checks (same layer, different nets)
        let n_traces = board.traces.len();
        for i in 0..n_traces {
            let t1 = &board.traces[i];
            let class1 = board.get_net_class_for_net(&t1.net);
            for j in (i + 1)..n_traces {
                let t2 = &board.traces[j];
                if t1.layer != t2.layer || t1.net == t2.net {
                    continue;
                }
                let class2 = board.get_net_class_for_net(&t2.net);
                let required_clearance = class1.clearance.max(class2.clearance);

                let seg1 = t1.as_segment();
                let seg2 = t2.as_segment();
                let center_dist = seg1.distance_to_segment(&seg2);
                let edge_dist = center_dist - (t1.width / 2.0 + t2.width / 2.0);

                if edge_dist < required_clearance - 1e-4 {
                    let loc_x = (t1.start.x + t2.start.x) / 2.0;
                    let loc_y = (t1.start.y + t2.start.y) / 2.0;
                    violations.push(DrcViolation {
                        rule_name: "Trace to Trace Clearance".into(),
                        severity: "error".into(),
                        net_name: format!("{} / {}", t1.net, t2.net),
                        location: (loc_x, loc_y),
                        actual_value: edge_dist.max(0.0),
                        required_value: required_clearance,
                        description: format!(
                            "Clearance between trace net '{}' and net '{}' is {:.3} mm (required: {:.3} mm)",
                            t1.net, t2.net, edge_dist.max(0.0), required_clearance
                        ),
                    });
                }
            }
        }

        // 5. Trace-to-Pad Clearance Checks (same layer, different nets)
        for trace in &board.traces {
            let class = board.get_net_class_for_net(&trace.net);
            let trace_seg = trace.as_segment();

            for fp in &board.footprints {
                for pad in &fp.pads {
                    if pad.layer != trace.layer {
                        continue;
                    }
                    if let Some(pad_net) = &pad.net {
                        if *pad_net == trace.net {
                            continue;
                        }
                    }
                    let pad_pos = fp.pad_absolute_position(pad);
                    let edge_dist = match pad.shape {
                        PadShape::Rect { width, height } => {
                            let rect = Rect2D::from_center_size(pad_pos, width, height);
                            let d = rect.distance_to_segment(&trace_seg);
                            d - trace.width / 2.0
                        }
                        PadShape::Circle { diameter } => {
                            let d = trace_seg.distance_to_point(pad_pos);
                            d - (diameter / 2.0 + trace.width / 2.0)
                        }
                        PadShape::Oval { width, height } => {
                            let r = width.max(height) / 2.0;
                            let d = trace_seg.distance_to_point(pad_pos);
                            d - (r + trace.width / 2.0)
                        }
                    };

                    if edge_dist < class.clearance - 1e-4 {
                        let pad_net_name = pad.net.as_deref().unwrap_or("NoNet");
                        violations.push(DrcViolation {
                            rule_name: "Trace to Pad Clearance".into(),
                            severity: "error".into(),
                            net_name: format!("{} / {}", trace.net, pad_net_name),
                            location: (pad_pos.x, pad_pos.y),
                            actual_value: edge_dist.max(0.0),
                            required_value: class.clearance,
                            description: format!(
                                "Clearance between trace '{}' and pad '{}:{}' (net '{}') is {:.3} mm (required: {:.3} mm)",
                                trace.net, fp.ref_des, pad.number, pad_net_name, edge_dist.max(0.0), class.clearance
                            ),
                        });
                    }
                }
            }
        }

        // 6. Trace-to-Via Clearance Checks (only if via spans the trace's layer)
        for trace in &board.traces {
            let class_t = board.get_net_class_for_net(&trace.net);
            let trace_seg = trace.as_segment();

            for via in &board.vias {
                if !via.spans_layer(trace.layer) || via.net == trace.net {
                    continue;
                }
                let class_v = board.get_net_class_for_net(&via.net);
                let required_clearance = class_t.clearance.max(class_v.clearance);

                let center_dist = trace_seg.distance_to_point(via.pos);
                let edge_dist = center_dist - (trace.width / 2.0 + via.pad_diameter / 2.0);

                if edge_dist < required_clearance - 1e-4 {
                    violations.push(DrcViolation {
                        rule_name: "Trace to Via Clearance".into(),
                        severity: "error".into(),
                        net_name: format!("{} / {}", trace.net, via.net),
                        location: (via.pos.x, via.pos.y),
                        actual_value: edge_dist.max(0.0),
                        required_value: required_clearance,
                        description: format!(
                            "Clearance between trace '{}' on layer '{}' and via '{}' is {:.3} mm (required: {:.3} mm)",
                            trace.net, trace.layer.short_name(), via.net, edge_dist.max(0.0), required_clearance
                        ),
                    });
                }
            }
        }

        // 7. Via-to-Via Clearance Checks (only if via layer spans overlap)
        let n_vias = board.vias.len();
        for i in 0..n_vias {
            let v1 = &board.vias[i];
            let class1 = board.get_net_class_for_net(&v1.net);
            for j in (i + 1)..n_vias {
                let v2 = &board.vias[j];
                if v1.net == v2.net {
                    continue;
                }
                // Check if they share any active layer
                let shares_layer = PcbLayer::ALL
                    .iter()
                    .any(|&l| v1.spans_layer(l) && v2.spans_layer(l));
                if !shares_layer {
                    continue;
                }

                let class2 = board.get_net_class_for_net(&v2.net);
                let required_clearance = class1.clearance.max(class2.clearance);

                let center_dist = v1.pos.distance_to(v2.pos);
                let edge_dist = center_dist - (v1.pad_diameter / 2.0 + v2.pad_diameter / 2.0);

                if edge_dist < required_clearance - 1e-4 {
                    let loc_x = (v1.pos.x + v2.pos.x) / 2.0;
                    let loc_y = (v1.pos.y + v2.pos.y) / 2.0;
                    violations.push(DrcViolation {
                        rule_name: "Via to Via Clearance".into(),
                        severity: "error".into(),
                        net_name: format!("{} / {}", v1.net, v2.net),
                        location: (loc_x, loc_y),
                        actual_value: edge_dist.max(0.0),
                        required_value: required_clearance,
                        description: format!(
                            "Clearance between via net '{}' and via net '{}' is {:.3} mm (required: {:.3} mm)",
                            v1.net, v2.net, edge_dist.max(0.0), required_clearance
                        ),
                    });
                }
            }
        }

        violations
    }
}

#[cfg(test)]
#[allow(deprecated)]
mod tests {
    use super::*;
    use crate::board::PcbBoard;
    use crate::geometry::Point2D;
    use crate::layer::PcbLayer;

    #[test]
    pub fn test_drc_detects_clearance_violation_with_measured_distance() {
        let mut board = PcbBoard::new(100.0, 80.0);
        // Default Signal clearance is 0.20 mm, trace width 0.25 mm
        // Route trace 1 along Y=20.0 from X=10 to 30
        board.add_trace(
            "NetA",
            PcbLayer::TopCopper,
            Point2D::new(10.0, 20.0),
            Point2D::new(30.0, 20.0),
            0.25,
        );

        // Route trace 2 along Y=20.30 from X=10 to 30 (Center distance = 0.30 mm)
        // Edge distance = 0.30 - (0.125 + 0.125) = 0.050 mm
        // Required clearance = 0.200 mm
        // Expected violation: actual = 0.050 mm, required = 0.200 mm
        board.add_trace(
            "NetB",
            PcbLayer::TopCopper,
            Point2D::new(10.0, 20.30),
            Point2D::new(30.0, 20.30),
            0.25,
        );

        let violations = DrcEngine::check(&board);
        let clr_viol = violations
            .iter()
            .find(|v| v.rule_name == "Trace to Trace Clearance")
            .expect("Should flag trace-to-trace clearance violation");

        assert!(
            (clr_viol.actual_value - 0.050).abs() < 0.005,
            "Measured clearance {:.3} mm should be ~0.050 mm",
            clr_viol.actual_value
        );
        assert_eq!(clr_viol.required_value, 0.20);
    }

    #[test]
    pub fn test_drc_detects_unrouted_net() {
        let mut board = PcbBoard::new(100.0, 80.0);
        board.ratsnest.push(crate::board::RatsnestConnection {
            net: "Net_SPI_SCK".into(),
            from_comp: "U1".into(),
            from_pad: "21".into(),
            from_pos: Point2D::new(50.0, 40.0),
            to_comp: "R1".into(),
            to_pad: "1".into(),
            to_pos: Point2D::new(20.0, 20.0),
            is_routed: false,
        });

        let violations = DrcEngine::check(&board);
        let unrouted = violations
            .iter()
            .find(|v| v.rule_name == "Unrouted Net")
            .expect("Should flag unrouted net violation");

        assert_eq!(unrouted.net_name, "Net_SPI_SCK");
        assert!(unrouted.description.contains("U1:21"));
    }

    #[test]
    pub fn test_multilayer_stackup_via_transition_and_layer_specific_drc() {
        let mut board = PcbBoard::new(100.0, 80.0);

        // 1. Two traces on DIFFERENT layers at the exact same (x,y) location (crossing/overlapping vertically)
        // Trace 1 on TopCopper (L1) from (10, 20) to (30, 20)
        board.add_trace(
            "NetA",
            PcbLayer::TopCopper,
            Point2D::new(10.0, 20.0),
            Point2D::new(30.0, 20.0),
            0.25,
        );
        // Trace 2 on InnerCopper1 (L2 - GND plane) at identical coordinates
        board.add_trace(
            "NetB",
            PcbLayer::InnerCopper1,
            Point2D::new(10.0, 20.0),
            Point2D::new(30.0, 20.0),
            0.25,
        );

        let violations = DrcEngine::check(&board);
        let trace_clearance_viols: Vec<_> = violations
            .iter()
            .filter(|v| v.rule_name == "Trace to Trace Clearance")
            .collect();
        assert!(
            trace_clearance_viols.is_empty(),
            "Traces on separate copper layers must NOT produce false clearance violations!"
        );

        // 2. Add a third trace on TopCopper (L1) only 0.05 mm away from Trace 1 -> MUST produce violation
        board.add_trace(
            "NetC",
            PcbLayer::TopCopper,
            Point2D::new(10.0, 20.30),
            Point2D::new(30.0, 20.30),
            0.25,
        );
        let violations2 = DrcEngine::check(&board);
        assert!(
            violations2
                .iter()
                .any(|v| v.rule_name == "Trace to Trace Clearance"),
            "Traces on the same layer (TopCopper) with 0.05mm clearance must trigger DRC violation"
        );

        // 3. Via layer span check:
        // Add a blind microvia from TopCopper (L1) to InnerCopper1 (L2) at (50, 50)
        board.add_multilayer_via(
            "Net_Via_L1L2",
            Point2D::new(50.0, 50.0),
            0.3,
            0.6,
            PcbLayer::TopCopper,
            PcbLayer::InnerCopper1,
        );
        // Route trace on BottomCopper (L4) passing right through (50, 50)
        board.add_trace(
            "Net_Bottom",
            PcbLayer::BottomCopper,
            Point2D::new(40.0, 50.0),
            Point2D::new(60.0, 50.0),
            0.25,
        );

        let violations3 = DrcEngine::check(&board);
        let via_bottom_viols: Vec<_> = violations3
            .iter()
            .filter(|v| {
                v.rule_name == "Trace to Via Clearance" && v.net_name.contains("Net_Bottom")
            })
            .collect();
        assert!(
            via_bottom_viols.is_empty(),
            "Blind via (L1-L2) must NOT collide with trace on BottomCopper (L4)"
        );

        // 4. Through-hole via spanning Top to Bottom at (70, 70) colliding with trace on InnerCopper1 (L2)
        board.add_multilayer_via(
            "Net_ThroughVia",
            Point2D::new(70.0, 70.0),
            0.3,
            0.6,
            PcbLayer::TopCopper,
            PcbLayer::BottomCopper,
        );
        board.add_trace(
            "Net_InnerCollision",
            PcbLayer::InnerCopper1,
            Point2D::new(60.0, 70.0),
            Point2D::new(80.0, 70.0),
            0.25,
        );

        let violations4 = DrcEngine::check(&board);
        assert!(
            violations4
                .iter()
                .any(|v| v.rule_name == "Trace to Via Clearance"
                    && v.net_name.contains("Net_InnerCollision")),
            "Through-hole via must collide with trace passing through it on InnerCopper1"
        );
    }
}
