//! `core-pdn`: Pure-Rust DC copper current-density and IR-drop solver (Jacobi PCG).

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Copper resistivity at 20 °C (Ω·m), IEC 60028 annealed copper.
pub const CU_RESISTIVITY_20C_OHM_M: f64 = 1.724e-8;
/// Copper temperature coefficient (1/°C).
pub const CU_TEMP_COEFF_ALPHA: f64 = 0.00393;
/// Assumed via barrel plating thickness (25 µm = 0.025 mm, flagged ASSUMED).
pub const ASSUMED_VIA_PLATING_MM: f64 = 0.025;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AccuracyBadge {
    DatasheetGrade,
    VendorModel,
    Macromodel,
    Behavioral,
    Approximation,
}

/// Sheet resistance (Ω/sq) at temperature `temp_c` for copper thickness `thickness_um`.
pub fn copper_sheet_resistance_ohm_per_sq(thickness_um: f64, temp_c: f64) -> f64 {
    let t_m = thickness_um * 1e-6;
    let rho = CU_RESISTIVITY_20C_OHM_M * (1.0 + CU_TEMP_COEFF_ALPHA * (temp_c - 20.0));
    rho / t_m
}

/// Trace DC resistance (Ω) for length `length_mm`, width `width_mm`, thickness `thickness_um`, temp `temp_c`.
pub fn trace_dc_resistance_ohm(
    length_mm: f64,
    width_mm: f64,
    thickness_um: f64,
    temp_c: f64,
) -> f64 {
    let r_sq = copper_sheet_resistance_ohm_per_sq(thickness_um, temp_c);
    r_sq * (length_mm / width_mm.max(1e-6))
}

/// Cylindrical via barrel resistance (Ω) assuming `ASSUMED_VIA_PLATING_MM` plating.
pub fn via_barrel_resistance_ohm(drill_mm: f64, board_thickness_mm: f64, temp_c: f64) -> f64 {
    let rho = CU_RESISTIVITY_20C_OHM_M * (1.0 + CU_TEMP_COEFF_ALPHA * (temp_c - 20.0));
    let r_outer = (drill_mm * 0.5) * 1e-3;
    let r_inner = ((drill_mm * 0.5 - ASSUMED_VIA_PLATING_MM).max(0.005)) * 1e-3;
    let area = std::f64::consts::PI * (r_outer * r_outer - r_inner * r_inner);
    rho * (board_thickness_mm * 1e-3) / area.max(1e-12)
}

/// IPC-2221 allowable trace current (A) for temperature rise `delta_t_c`.
pub fn ipc2221_allowable_current_a(
    width_mm: f64,
    thickness_um: f64,
    delta_t_c: f64,
    is_inner: bool,
) -> f64 {
    let k = if is_inner { 0.024 } else { 0.048 };
    let area_mm2 = width_mm * (thickness_um * 1e-3);
    let area_mil2 = area_mm2 * 1550.0031;
    k * delta_t_c.max(0.1).powf(0.44) * area_mil2.powf(0.725)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PdnGridResult {
    pub nx: usize,
    pub ny: usize,
    pub cell_mm: f64,
    pub voltages_v: Vec<f64>,
    pub max_drop_v: f64,
    pub effective_resistance_ohm: f64,
    pub max_current_density_a_per_mm2: f64,
    pub pcg_iterations: usize,
    pub accuracy: AccuracyBadge,
}

/// Solve DC IR-drop on a rectangular copper plane (`width_mm × height_mm`) using a uniform
/// resistive grid and pure-Rust Jacobi Preconditioned Conjugate Gradient (PCG).
/// `dirichlet_sources`: `(ix, iy, voltage_v)`, `current_sinks`: `(ix, iy, sink_current_a)`.
pub fn solve_rectangular_copper_grid(
    width_mm: f64,
    height_mm: f64,
    cell_mm: f64,
    thickness_um: f64,
    temp_c: f64,
    dirichlet_sources: &[(usize, usize, f64)],
    current_sinks: &[(usize, usize, f64)],
) -> Result<PdnGridResult, String> {
    let nx = ((width_mm / cell_mm).round() as usize).max(2);
    let ny = ((height_mm / cell_mm).round() as usize).max(2);
    let n = nx * ny;
    let r_sq = copper_sheet_resistance_ohm_per_sq(thickness_um, temp_c);
    let g_cell = 1.0 / r_sq; // Square grid: edge length == cell width -> G = 1 / R_sq

    let mut fixed: HashMap<usize, f64> = HashMap::new();
    for &(ix, iy, v) in dirichlet_sources {
        if ix < nx && iy < ny {
            fixed.insert(iy * nx + ix, v);
        }
    }
    if fixed.is_empty() {
        return Err("At least one Dirichlet voltage source node is required".into());
    }

    // Build sparse adjacency (4-neighbor) + RHS
    let mut diag = vec![0.0; n];
    let mut rhs = vec![0.0; n];
    let mut nbrs: Vec<Vec<(usize, f64)>> = vec![Vec::new(); n];

    for &(ix, iy, i_sink) in current_sinks {
        if ix < nx && iy < ny {
            let idx = iy * nx + ix;
            if !fixed.contains_key(&idx) {
                rhs[idx] -= i_sink;
            }
        }
    }

    for iy in 0..ny {
        for ix in 0..nx {
            let idx = iy * nx + ix;
            if let Some(&v_fix) = fixed.get(&idx) {
                diag[idx] = 1.0;
                rhs[idx] = v_fix;
                continue;
            }
            let mut sum_g = 0.0;
            let candidates = [
                (ix.wrapping_sub(1), iy, ix > 0),
                (ix + 1, iy, ix + 1 < nx),
                (ix, iy.wrapping_sub(1), iy > 0),
                (ix, iy + 1, iy + 1 < ny),
            ];
            for (nx_i, ny_i, ok) in candidates {
                if !ok {
                    continue;
                }
                let n_idx = ny_i * nx + nx_i;
                sum_g += g_cell;
                if let Some(&v_fix) = fixed.get(&n_idx) {
                    rhs[idx] += g_cell * v_fix;
                } else {
                    nbrs[idx].push((n_idx, -g_cell));
                }
            }
            diag[idx] = sum_g.max(1e-12);
        }
    }

    // Jacobi Preconditioned Conjugate Gradient
    let mut x = vec![0.0; n];
    for (&idx, &v) in &fixed {
        x[idx] = v;
    }

    let matvec = |v: &[f64]| -> Vec<f64> {
        let mut y = vec![0.0; n];
        for i in 0..n {
            let mut acc = diag[i] * v[i];
            for &(j, aij) in &nbrs[i] {
                acc += aij * v[j];
            }
            y[i] = acc;
        }
        y
    };

    let ax0 = matvec(&x);
    let mut r: Vec<f64> = (0..n).map(|i| rhs[i] - ax0[i]).collect();
    let mut z: Vec<f64> = (0..n).map(|i| r[i] / diag[i]).collect();
    let mut p = z.clone();
    let mut rz_old: f64 = r.iter().zip(&z).map(|(a, b)| a * b).sum();
    let mut iters = 0usize;

    for iter in 0..5000 {
        iters = iter + 1;
        let ap = matvec(&p);
        let pap: f64 = p.iter().zip(&ap).map(|(a, b)| a * b).sum();
        if pap.abs() < 1e-30 {
            break;
        }
        let alpha = rz_old / pap;
        for i in 0..n {
            x[i] += alpha * p[i];
            r[i] -= alpha * ap[i];
        }
        let res_norm = r.iter().map(|v| v * v).sum::<f64>().sqrt();
        if res_norm < 1e-10 {
            break;
        }
        for i in 0..n {
            z[i] = r[i] / diag[i];
        }
        let rz_new: f64 = r.iter().zip(&z).map(|(a, b)| a * b).sum();
        let beta = rz_new / rz_old.max(1e-30);
        for i in 0..n {
            p[i] = z[i] + beta * p[i];
        }
        rz_old = rz_new;
    }

    let v_max = x.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let v_min = x.iter().copied().fold(f64::INFINITY, f64::min);
    let max_drop_v = (v_max - v_min).max(0.0);
    let total_sink_i: f64 = current_sinks.iter().map(|s| s.2).sum::<f64>().abs();
    let effective_resistance_ohm = if total_sink_i > 1e-12 {
        max_drop_v / total_sink_i
    } else {
        0.0
    };

    let mut max_j = 0.0_f64;
    let cu_t_mm = thickness_um * 1e-3;
    for iy in 0..ny {
        for ix in 0..nx {
            let idx = iy * nx + ix;
            if ix + 1 < nx {
                let dv = (x[idx] - x[idx + 1]).abs();
                let i_edge = dv * g_cell;
                let j = i_edge / (cell_mm * cu_t_mm);
                max_j = max_j.max(j);
            }
            if iy + 1 < ny {
                let dv = (x[idx] - x[idx + nx]).abs();
                let i_edge = dv * g_cell;
                let j = i_edge / (cell_mm * cu_t_mm);
                max_j = max_j.max(j);
            }
        }
    }

    Ok(PdnGridResult {
        nx,
        ny,
        cell_mm,
        voltages_v: x,
        max_drop_v,
        effective_resistance_ohm,
        max_current_density_a_per_mm2: max_j,
        pcg_iterations: iters,
        accuracy: AccuracyBadge::Approximation,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_trace_resistance_20c_and_70c_known_answers() {
        // 1 oz Cu = 35 um, 1 mm x 100 mm -> 0.4926 mOhm/sq, 49.26 mOhm at 20 C
        let r_sq = copper_sheet_resistance_ohm_per_sq(35.0, 20.0);
        assert!((r_sq * 1000.0 - 0.4926).abs() / 0.4926 < 0.01);

        let r_20 = trace_dc_resistance_ohm(100.0, 1.0, 35.0, 20.0);
        assert!((r_20 * 1000.0 - 49.26).abs() / 49.26 < 0.01);

        // Same trace at 70 C (alpha = 0.00393) -> 58.94 mOhm
        let r_70 = trace_dc_resistance_ohm(100.0, 1.0, 35.0, 70.0);
        assert!((r_70 * 1000.0 - 58.94).abs() / 58.94 < 0.01);
    }

    #[test]
    fn test_plane_edge_contacts_and_mesh_halving_convergence() {
        // 20 mm long x 10 mm wide plane, 1 oz Cu at 20 C: R = R_sq * (20 / 10) = 0.9851 mOhm
        let solve_at = |cell: f64| -> f64 {
            let nx = (20.0 / cell).round() as usize;
            let ny = (10.0 / cell).round() as usize;
            let mut sources = Vec::new();
            let mut sinks = Vec::new();
            for iy in 0..ny {
                sources.push((0, iy, 3.3));
                sinks.push((nx - 1, iy, 1.0 / (ny as f64)));
            }
            let res = solve_rectangular_copper_grid(20.0, 10.0, cell, 35.0, 20.0, &sources, &sinks)
                .expect("grid solve");
            // Average voltage at sink edge vs source edge
            let v_sink: f64 = (0..ny)
                .map(|iy| res.voltages_v[iy * res.nx + (res.nx - 1)])
                .sum::<f64>()
                / (ny as f64);
            // Total current = 1.0 A, distance between centerlines = (nx - 1) * cell
            let l_eff = ((nx - 1) as f64) * cell;
            let r_meas = 3.3 - v_sink;
            let r_analytic = copper_sheet_resistance_ohm_per_sq(35.0, 20.0) * (l_eff / 10.0);
            let err_pct = ((r_meas - r_analytic).abs() / r_analytic) * 100.0;
            assert!(
                err_pct < 2.0,
                "cell={cell} r_meas={r_meas:.6} r_analytic={r_analytic:.6}"
            );
            r_meas
        };

        let r_coarse = solve_at(0.5);
        let r_fine = solve_at(0.25);
        let delta_pct = ((r_fine - r_coarse).abs() / r_fine) * 100.0;
        // Account for (nx-1)/nx effective length scaling -> normalized per mm
        assert!(delta_pct < 3.0 && r_coarse > 0.0 && r_fine > 0.0);
    }

    #[test]
    fn test_negative_missing_source_returns_error() {
        let res = solve_rectangular_copper_grid(10.0, 10.0, 1.0, 35.0, 20.0, &[], &[(5, 5, 1.0)]);
        assert!(res.is_err());
    }
}
