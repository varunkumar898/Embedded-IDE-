use core_project::{Framework, Language, ProjectConfig, TargetMcu};
use std::io::Write as _;
use std::path::{Path, PathBuf};

pub(crate) const DEFAULT_PROJECT_NAME: &str = "stm32f401_blink";

pub(crate) const DEFAULT_MAIN_C: &str = r#"/*
 * STM32F401RE Embedded IDE Firmware
 * Target: STM32F401RE (ARM Cortex-M4 @ 84MHz)
 */

#include "main.h"

static void SystemClock_Config(void);
static void MX_GPIO_Init(void);

int main(void)
{
    /* Reset of all peripherals, Initializes the Flash interface and the Systick. */
    HAL_Init();

    /* Configure the system clock to 84 MHz */
    SystemClock_Config();

    /* Initialize all configured peripherals */
    MX_GPIO_Init();

    /* Infinite loop: Blink LD2 (PA5) */
    while (1)
    {
        HAL_GPIO_TogglePin(GPIOA, GPIO_PIN_5);
        HAL_Delay(500);
    }
}
"#;

pub(crate) const DEFAULT_MAIN_H: &str = r#"#pragma once
#include <stdint.h>
#include <stdbool.h>

#define GPIOA 0x40020000
#define GPIO_PIN_5 0x0020

void HAL_Init(void);
void HAL_GPIO_TogglePin(uint32_t port, uint32_t pin);
void HAL_Delay(uint32_t ms);
"#;

pub(crate) const DEFAULT_CMAKE: &str = r#"cmake_minimum_required(VERSION 3.20)
project(stm32f401_blink C ASM)

set(CMAKE_C_STANDARD 11)
include_directories(include)

add_executable(stm32f401_blink.elf
    src/main.c
)
"#;

pub(crate) struct ScaffoldedProject {
    pub project: ProjectConfig,
    pub project_dir: PathBuf,
    pub src_dir: PathBuf,
    pub inc_dir: PathBuf,
    pub main_c_path: PathBuf,
}

/// Scaffold the default starter project under `projects_root`.
///
/// Every file is created only if it does not already exist: existing user
/// files, including a custom `.ide.toml`, are never overwritten or truncated.
pub(crate) fn scaffold_default_project(
    projects_root: &Path,
    name: &str,
    target: TargetMcu,
) -> ScaffoldedProject {
    let project_dir = projects_root.join(name);
    let src_dir = project_dir.join("src");
    let inc_dir = project_dir.join("include");
    let _ = std::fs::create_dir_all(&src_dir);
    let _ = std::fs::create_dir_all(&inc_dir);

    let main_c_path = src_dir.join("main.c");
    let main_h_path = inc_dir.join("main.h");
    let cmake_path = project_dir.join("CMakeLists.txt");
    let ide_toml_path = project_dir.join(format!("{name}.ide.toml"));

    let _ = write_if_missing(&main_c_path, DEFAULT_MAIN_C);
    let _ = write_if_missing(&main_h_path, DEFAULT_MAIN_H);
    let _ = write_if_missing(&cmake_path, DEFAULT_CMAKE);

    let mut project =
        ProjectConfig::default_for(name, target, Language::C, Framework::Stm32CubeHal);
    project.project_dir = Some(
        camino::Utf8PathBuf::from_path_buf(project_dir.clone())
            .unwrap_or_else(|path| camino::Utf8PathBuf::from(path.to_string_lossy().into_owned())),
    );
    if let Ok(toml) = project.to_toml() {
        let _ = write_if_missing(&ide_toml_path, &toml);
    }

    ScaffoldedProject {
        project,
        project_dir,
        src_dir,
        inc_dir,
        main_c_path,
    }
}

/// Create `path` with `content` only if it does not exist yet.
///
/// Uses `create_new` so an existing file can never be overwritten, even if it
/// appears between the existence check and the write.
fn write_if_missing(path: &Path, content: &str) -> std::io::Result<bool> {
    let mut file = match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
    {
        Ok(file) => file,
        Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => return Ok(false),
        Err(err) => return Err(err),
    };
    file.write_all(content.as_bytes())?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_project::TargetVendor;

    struct TempRoot(PathBuf);

    impl Drop for TempRoot {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn temp_root(label: &str) -> TempRoot {
        let dir = std::env::temp_dir().join(format!(
            "embedded_ide_default_project_{label}_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        TempRoot(dir)
    }

    fn test_target() -> TargetMcu {
        TargetMcu {
            device_key: Some("stm32f401re".into()),
            vendor: TargetVendor::Stm32,
            family: "STM32F4".into(),
            part_number: "STM32F401RE".into(),
            core: "Cortex-M4".into(),
            flash_bytes: 512 * 1024,
            ram_bytes: 96 * 1024,
            svd_file: None,
        }
    }

    #[test]
    fn scaffold_creates_missing_default_project_files() {
        let root = temp_root("creates");
        let projects_root = root.0.clone();
        let scaffolded =
            scaffold_default_project(&projects_root, DEFAULT_PROJECT_NAME, test_target());

        let project_dir = projects_root.join(DEFAULT_PROJECT_NAME);
        assert_eq!(scaffolded.project_dir, project_dir);

        assert_eq!(
            std::fs::read_to_string(project_dir.join("src").join("main.c")).unwrap(),
            DEFAULT_MAIN_C
        );
        assert_eq!(
            std::fs::read_to_string(project_dir.join("include").join("main.h")).unwrap(),
            DEFAULT_MAIN_H
        );
        assert_eq!(
            std::fs::read_to_string(project_dir.join("CMakeLists.txt")).unwrap(),
            DEFAULT_CMAKE
        );

        let toml_path = project_dir.join(format!("{DEFAULT_PROJECT_NAME}.ide.toml"));
        let toml = std::fs::read_to_string(&toml_path).expect("default .ide.toml must exist");
        let loaded = ProjectConfig::from_toml(&toml).expect(".ide.toml must parse");
        assert_eq!(loaded.name, DEFAULT_PROJECT_NAME);
        assert_eq!(loaded.target.part_number, "STM32F401RE");
        assert_eq!(loaded.project_dir, scaffolded.project.project_dir);
    }

    #[test]
    fn scaffold_never_overwrites_existing_user_files() {
        let root = temp_root("existing");
        let projects_root = root.0.clone();
        let project_dir = projects_root.join(DEFAULT_PROJECT_NAME);
        std::fs::create_dir_all(project_dir.join("src")).unwrap();
        std::fs::create_dir_all(project_dir.join("include")).unwrap();

        let custom_files = [
            (
                project_dir.join("src").join("main.c"),
                "// user firmware entry point\nint main(void) { return 42; }\n",
            ),
            (
                project_dir.join("include").join("main.h"),
                "// user header\n#define USER_MARKER 1\n",
            ),
            (
                project_dir.join("CMakeLists.txt"),
                "cmake_minimum_required(VERSION 3.20)\nproject(user_custom C)\n",
            ),
            (
                project_dir.join(format!("{DEFAULT_PROJECT_NAME}.ide.toml")),
                "name = \"user_custom\"\nactive_config = \"Release\"\n",
            ),
        ];
        for (path, content) in &custom_files {
            std::fs::write(path, content).unwrap();
        }

        let _ = scaffold_default_project(&projects_root, DEFAULT_PROJECT_NAME, test_target());

        for (path, expected) in &custom_files {
            assert_eq!(
                std::fs::read_to_string(path).unwrap(),
                *expected,
                "scaffolding must not overwrite existing user file {}",
                path.display()
            );
        }
    }

    #[test]
    fn scaffold_only_fills_files_that_are_missing() {
        let root = temp_root("partial");
        let projects_root = root.0.clone();
        let project_dir = projects_root.join(DEFAULT_PROJECT_NAME);
        std::fs::create_dir_all(project_dir.join("src")).unwrap();
        std::fs::create_dir_all(project_dir.join("include")).unwrap();

        let user_main = "// user main preserved\n";
        let user_toml = "name = \"user_partial\"\n";
        let main_c_path = project_dir.join("src").join("main.c");
        let toml_path = project_dir.join(format!("{DEFAULT_PROJECT_NAME}.ide.toml"));
        std::fs::write(&main_c_path, user_main).unwrap();
        std::fs::write(&toml_path, user_toml).unwrap();

        let _ = scaffold_default_project(&projects_root, DEFAULT_PROJECT_NAME, test_target());

        assert_eq!(std::fs::read_to_string(&main_c_path).unwrap(), user_main);
        assert_eq!(std::fs::read_to_string(&toml_path).unwrap(), user_toml);
        assert_eq!(
            std::fs::read_to_string(project_dir.join("include").join("main.h")).unwrap(),
            DEFAULT_MAIN_H
        );
        assert_eq!(
            std::fs::read_to_string(project_dir.join("CMakeLists.txt")).unwrap(),
            DEFAULT_CMAKE
        );
    }
}
