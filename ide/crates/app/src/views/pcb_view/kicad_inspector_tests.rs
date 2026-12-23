use super::*;
use core_pcb::footprint::PcbPad;

#[test]
fn test_kicad_import_summary_reports_pads() {
    let mut fp = PcbFootprint::new(1, "U1", "TestPart", "SOIC-8", 0.0, 0.0);
    fp.pads.push(PcbPad::new_smd_rect(
        "1",
        -1.0,
        0.0,
        0.6,
        1.5,
        PcbLayer::TopCopper,
    ));
    fp.pads.push(PcbPad::new_smd_rect(
        "2",
        1.0,
        0.0,
        0.6,
        1.5,
        PcbLayer::TopCopper,
    ));
    fp.pads.push(PcbPad::new_th_circle("3", 0.0, 0.0, 1.8, 0.9));

    let summary = PcbView::kicad_import_summary(&fp);
    assert!(summary.contains("SOIC-8"));
    assert!(summary.contains("3 pad(s)"));
    assert!(summary.contains("1 through-hole"));
}

#[test]
fn test_kicad_mod_parses_for_preview() {
    let sample = r#"(footprint "Resistor_SMD:R_0603_1608Metric"
  (layer "F.Cu")
  (pad "1" smd roundrect (at -0.825 0) (size 0.8 0.95) (layers "F.Cu" "F.Paste" "F.Mask"))
  (pad "2" smd roundrect (at 0.825 0) (size 0.8 0.95) (layers "F.Cu" "F.Paste" "F.Mask"))
)"#;
    let fp = core_pcb::kicad_parser::parse_kicad_mod(sample).expect("parse sample kicad_mod");
    assert_eq!(fp.package_name, "Resistor_SMD:R_0603_1608Metric");
    assert_eq!(fp.pads.len(), 2);
}
