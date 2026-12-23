use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PinSide {
    Left,
    Right,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginPinDef {
    pub name: String,
    pub side: PinSide,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CustomComponentPlugin {
    pub id: String,
    pub name: String,
    pub category: String,
    pub ref_prefix: String,
    pub symbol_width: f32,
    pub symbol_height: f32,
    pub pins: Vec<PluginPinDef>,
    /// SPICE subcircuit/model or behavioral description
    pub spice_model: String,
    /// Optional C/C++ firmware driver stub for Embedded IDE
    pub firmware_driver_stub: Option<String>,
}

impl CustomComponentPlugin {
    pub fn plugins_dir() -> PathBuf {
        PathBuf::from("plugins").join("components")
    }

    pub fn load_all() -> Vec<Self> {
        let dir = Self::plugins_dir();
        let mut out = Vec::new();
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.extension().and_then(|e| e.to_str()) == Some("json") {
                    if let Ok(data) = std::fs::read_to_string(&p) {
                        if let Ok(plugin) = serde_json::from_str::<Self>(&data) {
                            if crate::sanitiser::sanitize_netlist(
                                &plugin.spice_model,
                                &[],
                                crate::sanitiser::DEFAULT_MAX_NETLIST_BYTES,
                            )
                            .is_ok()
                            {
                                out.push(plugin);
                            }
                        }
                    }
                }
            }
        }
        out
    }

    pub fn save(&self) -> Result<PathBuf, String> {
        let dir = Self::plugins_dir();
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let path = dir.join(format!("{}.json", self.id));
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(&path, json).map_err(|e| e.to_string())?;
        Ok(path)
    }
}
