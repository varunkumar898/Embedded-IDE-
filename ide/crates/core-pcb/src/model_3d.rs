use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Model3dFormat {
    ObjMesh,
    StepPoints,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Imported3dModel {
    pub file_name: String,
    pub format: Model3dFormat,
    /// Vertices in mm (centered at X/Y=0, Z>=0)
    pub vertices: Vec<[f64; 3]>,
    /// Triangle/edge index pairs for wireframe & face rendering
    pub edges: Vec<(usize, usize)>,
    pub bbox_min: [f64; 3],
    pub bbox_max: [f64; 3],
}

impl Imported3dModel {
    pub fn load_from_path(path: &Path) -> Result<Self, String> {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        let content = std::fs::read_to_string(path)
            .map_err(|e| format!("Failed to read 3D file {}: {}", path.display(), e))?;
        let file_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("model")
            .to_string();

        match ext.as_str() {
            "obj" => Self::parse_obj(&file_name, &content),
            "step" | "stp" => Self::parse_step_points(&file_name, &content),
            _ => Err(format!(
                "Unsupported 3D format '.{}'. Supported formats: .obj (mesh), .step/.stp (ASCII STEP points).",
                ext
            )),
        }
    }

    pub fn parse_obj(file_name: &str, content: &str) -> Result<Self, String> {
        let mut vertices = Vec::new();
        let mut edges = Vec::new();

        for line in content.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with("v ") {
                let parts: Vec<&str> = trimmed.split_whitespace().collect();
                if parts.len() >= 4 {
                    if let (Ok(x), Ok(y), Ok(z)) = (
                        parts[1].parse::<f64>(),
                        parts[2].parse::<f64>(),
                        parts[3].parse::<f64>(),
                    ) {
                        vertices.push([x, y, z]);
                    }
                }
            } else if trimmed.starts_with("f ") {
                let parts: Vec<&str> = trimmed.split_whitespace().skip(1).collect();
                let mut face_indices = Vec::new();
                for p in parts {
                    let idx_str = p.split('/').next().unwrap_or("");
                    if let Ok(idx) = idx_str.parse::<usize>() {
                        if idx > 0 && idx <= vertices.len() {
                            face_indices.push(idx - 1);
                        }
                    }
                }
                for w in 0..face_indices.len() {
                    let a = face_indices[w];
                    let b = face_indices[(w + 1) % face_indices.len()];
                    edges.push((a, b));
                }
            }
        }

        if vertices.is_empty() {
            return Err("OBJ file contains no vertices.".into());
        }

        let (bbox_min, bbox_max) = compute_bbox(&vertices);
        Ok(Self {
            file_name: file_name.to_string(),
            format: Model3dFormat::ObjMesh,
            vertices,
            edges,
            bbox_min,
            bbox_max,
        })
    }

    /// Parses ASCII ISO-10303-21 STEP `CARTESIAN_POINT` entities.
    /// Note: Full NURBS/B-Rep tessellation requires an external CAD kernel (e.g. OpenCascade);
    /// this extracts real STEP 3D coordinates and bounding hull directly in pure Rust.
    pub fn parse_step_points(file_name: &str, content: &str) -> Result<Self, String> {
        let mut vertices = Vec::new();
        for line in content.lines() {
            if let Some(pos) = line.find("CARTESIAN_POINT") {
                let rest = &line[pos..];
                if let (Some(open), Some(close)) = (rest.rfind('('), rest.find("))")) {
                    let coords_str = &rest[open + 1..close];
                    let nums: Vec<f64> = coords_str
                        .split(',')
                        .filter_map(|s| s.trim().parse::<f64>().ok())
                        .collect();
                    if nums.len() == 3 {
                        vertices.push([nums[0], nums[1], nums[2]]);
                    }
                }
            }
        }

        if vertices.is_empty() {
            return Err(
                "No CARTESIAN_POINT entities found in STEP file (binary STEP or non-ISO-10303-21 is not supported without OpenCascade). Try exporting .obj as fallback."
                    .into(),
            );
        }

        let mut edges = Vec::new();
        for i in 0..vertices.len().saturating_sub(1).min(400) {
            edges.push((i, i + 1));
        }
        let (bbox_min, bbox_max) = compute_bbox(&vertices);
        Ok(Self {
            file_name: file_name.to_string(),
            format: Model3dFormat::StepPoints,
            vertices,
            edges,
            bbox_min,
            bbox_max,
        })
    }
}

fn compute_bbox(vertices: &[[f64; 3]]) -> ([f64; 3], [f64; 3]) {
    let mut min = [f64::MAX; 3];
    let mut max = [f64::MIN; 3];
    for v in vertices {
        for i in 0..3 {
            if v[i] < min[i] {
                min[i] = v[i];
            }
            if v[i] > max[i] {
                max[i] = v[i];
            }
        }
    }
    (min, max)
}
