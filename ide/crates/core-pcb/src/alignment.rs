//! 2D Alignment and Distribution tools for PCB component layout.
//!
//! Provides geometric alignment (Left, Right, Top, Bottom, Center Horizontal, Center Vertical)
//! and even spacing distribution (Horizontal, Vertical) across multiple selected components.

use crate::footprint::PcbFootprint;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AlignMode {
    Left,
    Right,
    Top,
    Bottom,
    CenterHorizontal,
    CenterVertical,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DistributeMode {
    Horizontal,
    Vertical,
}

pub struct PcbAlignmentEngine;

impl PcbAlignmentEngine {
    /// Align selected footprints according to the specified mode.
    /// Modifies footprint positions in-place.
    pub fn align(footprints: &mut [&mut PcbFootprint], mode: AlignMode) {
        if footprints.len() < 2 {
            return;
        }

        match mode {
            AlignMode::Left => {
                let min_x = footprints
                    .iter()
                    .map(|fp| fp.bounding_box().min_x)
                    .fold(f64::INFINITY, f64::min);
                for fp in footprints.iter_mut() {
                    let cur_min = fp.bounding_box().min_x;
                    let delta = min_x - cur_min;
                    fp.pos_x += delta;
                }
            }
            AlignMode::Right => {
                let max_x = footprints
                    .iter()
                    .map(|fp| fp.bounding_box().max_x)
                    .fold(f64::NEG_INFINITY, f64::max);
                for fp in footprints.iter_mut() {
                    let cur_max = fp.bounding_box().max_x;
                    let delta = max_x - cur_max;
                    fp.pos_x += delta;
                }
            }
            AlignMode::Top => {
                let min_y = footprints
                    .iter()
                    .map(|fp| fp.bounding_box().min_y)
                    .fold(f64::INFINITY, f64::min);
                for fp in footprints.iter_mut() {
                    let cur_min = fp.bounding_box().min_y;
                    let delta = min_y - cur_min;
                    fp.pos_y += delta;
                }
            }
            AlignMode::Bottom => {
                let max_y = footprints
                    .iter()
                    .map(|fp| fp.bounding_box().max_y)
                    .fold(f64::NEG_INFINITY, f64::max);
                for fp in footprints.iter_mut() {
                    let cur_max = fp.bounding_box().max_y;
                    let delta = max_y - cur_max;
                    fp.pos_y += delta;
                }
            }
            AlignMode::CenterHorizontal => {
                let sum_x: f64 = footprints.iter().map(|fp| fp.pos_x).sum();
                let avg_x = sum_x / footprints.len() as f64;
                for fp in footprints.iter_mut() {
                    fp.pos_x = avg_x;
                }
            }
            AlignMode::CenterVertical => {
                let sum_y: f64 = footprints.iter().map(|fp| fp.pos_y).sum();
                let avg_y = sum_y / footprints.len() as f64;
                for fp in footprints.iter_mut() {
                    fp.pos_y = avg_y;
                }
            }
        }
    }

    /// Distribute selected footprints evenly across their bounding span.
    pub fn distribute(footprints: &mut [&mut PcbFootprint], mode: DistributeMode) {
        if footprints.len() < 3 {
            return;
        }

        match mode {
            DistributeMode::Horizontal => {
                // Sort by position X
                footprints.sort_by(|a, b| {
                    a.pos_x
                        .partial_cmp(&b.pos_x)
                        .unwrap_or(std::cmp::Ordering::Equal)
                });
                let first_x = footprints[0].bounding_box().min_x;
                let last_x = footprints[footprints.len() - 1].bounding_box().max_x;
                let total_span = last_x - first_x;

                let total_width: f64 = footprints.iter().map(|fp| fp.bounding_box().width()).sum();
                let n_gaps = footprints.len() - 1;
                let total_gap = total_span - total_width;
                let gap = if total_gap > 0.0 {
                    total_gap / n_gaps as f64
                } else {
                    1.0
                };

                let mut current_edge = first_x;
                for fp in footprints.iter_mut() {
                    let width = fp.bounding_box().width();
                    let offset_from_min = fp.pos_x - fp.bounding_box().min_x;
                    fp.pos_x = current_edge + offset_from_min;
                    current_edge += width + gap;
                }
            }
            DistributeMode::Vertical => {
                // Sort by position Y
                footprints.sort_by(|a, b| {
                    a.pos_y
                        .partial_cmp(&b.pos_y)
                        .unwrap_or(std::cmp::Ordering::Equal)
                });
                let first_y = footprints[0].bounding_box().min_y;
                let last_y = footprints[footprints.len() - 1].bounding_box().max_y;
                let total_span = last_y - first_y;

                let total_height: f64 =
                    footprints.iter().map(|fp| fp.bounding_box().height()).sum();
                let n_gaps = footprints.len() - 1;
                let total_gap = total_span - total_height;
                let gap = if total_gap > 0.0 {
                    total_gap / n_gaps as f64
                } else {
                    1.0
                };

                let mut current_edge = first_y;
                for fp in footprints.iter_mut() {
                    let height = fp.bounding_box().height();
                    let offset_from_min = fp.pos_y - fp.bounding_box().min_y;
                    fp.pos_y = current_edge + offset_from_min;
                    current_edge += height + gap;
                }
            }
        }
    }

    /// Nudge selected components by delta (dx, dy) in millimeters
    pub fn nudge(footprints: &mut [&mut PcbFootprint], dx: f64, dy: f64) {
        for fp in footprints.iter_mut() {
            fp.pos_x += dx;
            fp.pos_y += dy;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipc7351::generate_resistor_0603;

    #[test]
    fn test_2d_alignment_and_distribution_math() {
        let mut fp1 = generate_resistor_0603(1, "R1", "10k", 10.0, 20.0);
        let mut fp2 = generate_resistor_0603(2, "R2", "10k", 25.0, 35.0);
        let mut fp3 = generate_resistor_0603(3, "R3", "10k", 40.0, 50.0);

        // 1. Align Left
        {
            let mut list = vec![&mut fp1, &mut fp2, &mut fp3];
            PcbAlignmentEngine::align(&mut list, AlignMode::Left);
        }
        let b1 = fp1.bounding_box();
        let b2 = fp2.bounding_box();
        let b3 = fp3.bounding_box();
        assert!(
            (b1.min_x - b2.min_x).abs() < 1e-4,
            "R1 and R2 min_x must align"
        );
        assert!(
            (b1.min_x - b3.min_x).abs() < 1e-4,
            "R1 and R3 min_x must align"
        );

        // 2. Distribute Vertically
        {
            let mut list = vec![&mut fp1, &mut fp2, &mut fp3];
            PcbAlignmentEngine::distribute(&mut list, DistributeMode::Vertical);
        }
        // After distribution, gap between fp1 & fp2 should match gap between fp2 & fp3
        let gap1 = fp2.bounding_box().min_y - fp1.bounding_box().max_y;
        let gap2 = fp3.bounding_box().min_y - fp2.bounding_box().max_y;
        assert!(
            (gap1 - gap2).abs() < 1e-3,
            "Vertical gaps between components must be equal: {} vs {}",
            gap1,
            gap2
        );

        // 3. Numeric nudge
        let old_x = fp1.pos_x;
        {
            let mut list = vec![&mut fp1];
            PcbAlignmentEngine::nudge(&mut list, 5.0, -2.5);
        }
        assert!((fp1.pos_x - (old_x + 5.0)).abs() < 1e-4);
    }
}
