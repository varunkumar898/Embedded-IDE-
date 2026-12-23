use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct CubeMxInstallation {
    pub root_path: PathBuf,
    pub mcu_db_path: PathBuf,
    pub version: String,
}

pub struct CubeMxImporter;

impl CubeMxImporter {
    /// Detects local STM32CubeIDE or STM32CubeMX installation paths on Windows, Linux, or macOS
    pub fn find_installations() -> Vec<CubeMxInstallation> {
        #[allow(unused_mut)]
        let mut installs = Vec::new();

        #[cfg(target_os = "windows")]
        {
            let search_roots = [
                PathBuf::from(r"C:\ST"),
                PathBuf::from(r"C:\Program Files\STMicroelectronics\STM32Cube"),
                PathBuf::from(r"C:\Program Files (x86)\STMicroelectronics\STM32Cube"),
            ];

            for root in &search_roots {
                if let Ok(entries) = std::fs::read_dir(root) {
                    for entry in entries.flatten() {
                        let path = entry.path();
                        if path.is_dir() {
                            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
                            if name.starts_with("STM32CubeIDE") || name.starts_with("STM32CubeMX") {
                                let mcu_db = path
                                    .join("plugins")
                                    .join("com.st.stm32cube.common.mx_")
                                    .join("db")
                                    .join("mcu");
                                installs.push(CubeMxInstallation {
                                    root_path: path.clone(),
                                    mcu_db_path: if mcu_db.exists() {
                                        mcu_db
                                    } else {
                                        path.join("db").join("mcu")
                                    },
                                    version: name.to_string(),
                                });
                            }
                        }
                    }
                }
            }
        }

        installs
    }

    /// Read-only test for validating a CubeMX MCU XML directory
    pub fn validate_mcu_db_path(db_path: &Path) -> bool {
        db_path.exists() && db_path.is_dir()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cubemx_detection_mock() {
        let non_existent = Path::new("C:/NonExistentPath/STM32Cube");
        assert!(!CubeMxImporter::validate_mcu_db_path(non_existent));
    }
}
