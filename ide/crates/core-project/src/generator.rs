use crate::config::{
    Framework, Language, ProjectConfig, ProjectError, TargetMcu, TargetVendor,
};
use camino::{Utf8Path, Utf8PathBuf};
use std::fs;

#[derive(Debug, Clone)]
pub struct ProjectTemplateOptions {
    pub name: String,
    pub language: Language,
    pub framework: Framework,
    pub target: TargetMcu,
    pub output_dir: Utf8PathBuf,
}

pub fn generate_project(opts: &ProjectTemplateOptions) -> Result<ProjectConfig, ProjectError> {
    let project_dir = &opts.output_dir;
    fs::create_dir_all(project_dir.as_std_path())?;

    let src_dir = project_dir.join("src");
    fs::create_dir_all(src_dir.as_std_path())?;

    let mut config = ProjectConfig::default_for(&opts.name, opts.target.clone(), opts.language, opts.framework);
    config.project_dir = Some(project_dir.to_path_buf());

    // Save project configuration: <name>.ide.toml
    let project_file = project_dir.join(format!("{}.ide.toml", opts.name));
    fs::write(project_file.as_std_path(), config.to_toml()?)?;

    match opts.language {
        Language::C | Language::Cpp => {
            generate_c_cpp_skeleton(opts, project_dir, &src_dir)?;
        }
        Language::Rust => {
            generate_rust_skeleton(opts, project_dir, &src_dir)?;
        }
    }

    Ok(config)
}

fn generate_c_cpp_skeleton(
    opts: &ProjectTemplateOptions,
    project_dir: &Utf8Path,
    src_dir: &Utf8Path,
) -> Result<(), ProjectError> {
    let ext = if opts.language == Language::Cpp { "cpp" } else { "c" };
    let main_file = src_dir.join(format!("main.{}", ext));

    let main_code = match opts.target.vendor {
        TargetVendor::Stm32 => format!(
            r#"/*
 * Embedded IDE Generated Project: {}
 * Target: {} ({})
 */
#include <stdint.h>
#include <stdbool.h>

static volatile uint32_t counter = 0;

void SysTick_Handler(void) {{
    counter++;
}}

int main(void) {{
    /* Setup LED GPIO and clock */
    while (1) {{
        counter++;
        for (volatile int i = 0; i < 100000; i++) {{
            __asm__("nop");
        }}
    }}
    return 0;
}}
"#,
            opts.name, opts.target.part_number, opts.target.core
        ),
        TargetVendor::Nxp => format!(
            r#"/*
 * Embedded IDE Generated Project: {}
 * Target: NXP {} ({})
 */
#include <stdint.h>

int main(void) {{
    volatile uint32_t tick = 0;
    while (1) {{
        tick++;
        for (volatile int i = 0; i < 100000; i++) {{
            __asm__("nop");
        }}
    }}
    return 0;
}}
"#,
            opts.name, opts.target.part_number, opts.target.core
        ),
        TargetVendor::Espressif => format!(
            r#"/*
 * Embedded IDE Generated Project: {}
 * Target: ESP32 ({})
 */
#include <stdio.h>

void app_main(void) {{
    printf("Embedded IDE: ESP32 Boot OK!\n");
    while (1) {{
        /* Loop */
    }}
}}
"#,
            opts.name, opts.target.part_number
        ),
        TargetVendor::RaspberryPi => format!(
            r#"/*
 * Embedded IDE Generated Project: {}
 * Target: Raspberry Pi {} ({})
 */
#include <stdint.h>

int main(void) {{
    /* RP2040 Dual Core M0+ entry */
    volatile uint32_t count = 0;
    while (1) {{
        count++;
        for (volatile int i = 0; i < 50000; i++) {{
            __asm__("nop");
        }}
    }}
    return 0;
}}
"#,
            opts.name, opts.target.part_number, opts.target.core
        ),
        TargetVendor::Nordic => format!(
            r#"/*
 * Embedded IDE Generated Project: {}
 * Target: Nordic {} ({})
 */
#include <stdint.h>

int main(void) {{
    /* nRF52840 System Init */
    volatile uint32_t ticks = 0;
    while (1) {{
        ticks++;
    }}
    return 0;
}}
"#,
            opts.name, opts.target.part_number, opts.target.core
        ),
        _ => format!(
            r#"/* Embedded IDE Project: {} */
#include <stdint.h>

int main(void) {{
    volatile uint32_t loop = 0;
    while (1) {{
        loop++;
    }}
    return 0;
}}
"#,
            opts.name
        ),
    };

    fs::write(main_file.as_std_path(), main_code)?;

    // CMakeLists.txt
    let cmake_file = project_dir.join("CMakeLists.txt");
    let cmake_content = format!(
        r#"cmake_minimum_required(VERSION 3.20)
project({name} LANGUAGES C CXX ASM)

set(CMAKE_C_STANDARD 11)
set(CMAKE_CXX_STANDARD 17)

add_executable({name}
    src/main.{ext}
)

target_include_directories({name} PRIVATE
    src
)
"#,
        name = opts.name,
        ext = ext
    );
    fs::write(cmake_file.as_std_path(), cmake_content)?;

    Ok(())
}

fn generate_rust_skeleton(
    opts: &ProjectTemplateOptions,
    project_dir: &Utf8Path,
    src_dir: &Utf8Path,
) -> Result<(), ProjectError> {
    let main_file = src_dir.join("main.rs");
    let main_code = format!(
        r#"//! Embedded IDE Firmware: {name}
//! Target: {part} ({core})

#![no_std]
#![no_main]

use core::panic::PanicInfo;

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {{
    loop {{}}
}}

#[no_mangle]
pub extern "C" fn main() -> ! {{
    let mut counter: u32 = 0;
    loop {{
        counter = counter.wrapping_add(1);
        cortex_m::asm::nop();
    }}
}}
"#,
        name = opts.name,
        part = opts.target.part_number,
        core = opts.target.core
    );
    fs::write(main_file.as_std_path(), main_code)?;

    // Cargo.toml
    let cargo_file = project_dir.join("Cargo.toml");
    let cargo_content = format!(
        r#"[package]
name = "{name}"
version = "0.1.0"
edition = "2021"

[dependencies]
cortex-m = "0.7"
cortex-m-rt = "0.7"

[profile.dev]
opt-level = 0
debug = true

[profile.release]
opt-level = "s"
lto = true
"#,
        name = opts.name
    );
    fs::write(cargo_file.as_std_path(), cargo_content)?;

    // memory.x linker map
    let memory_x_file = project_dir.join("memory.x");
    let flash_kb = opts.target.flash_bytes / 1024;
    let ram_kb = opts.target.ram_bytes / 1024;
    let memory_x_content = format!(
        r#"MEMORY
{{
  FLASH : ORIGIN = 0x08000000, LENGTH = {flash_kb}K
  RAM   : ORIGIN = 0x20000000, LENGTH = {ram_kb}K
}}
"#
    );
    fs::write(memory_x_file.as_std_path(), memory_x_content)?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_generate_c_project() {
        let dir = tempdir().unwrap();
        let target = TargetMcu {
            vendor: TargetVendor::Stm32,
            family: "STM32F4".into(),
            part_number: "STM32F401RE".into(),
            core: "Cortex-M4".into(),
            flash_bytes: 512 * 1024,
            ram_bytes: 96 * 1024,
            svd_file: None,
        };

        let opts = ProjectTemplateOptions {
            name: "test-c-proj".into(),
            language: Language::C,
            framework: Framework::Baremetal,
            target,
            output_dir: Utf8PathBuf::from_path_buf(dir.path().to_path_buf()).unwrap(),
        };

        let cfg = generate_project(&opts).expect("generate project");
        assert_eq!(cfg.name, "test-c-proj");
        assert!(dir.path().join("src/main.c").exists());
        assert!(dir.path().join("CMakeLists.txt").exists());
        assert!(dir.path().join("test-c-proj.ide.toml").exists());
    }

    #[test]
    fn test_generate_rust_project() {
        let dir = tempdir().unwrap();
        let target = TargetMcu {
            vendor: TargetVendor::Nxp,
            family: "i.MX RT".into(),
            part_number: "MIMXRT1062".into(),
            core: "Cortex-M7".into(),
            flash_bytes: 8192 * 1024,
            ram_bytes: 1024 * 1024,
            svd_file: None,
        };

        let opts = ProjectTemplateOptions {
            name: "test-rust-nxp".into(),
            language: Language::Rust,
            framework: Framework::Baremetal,
            target,
            output_dir: Utf8PathBuf::from_path_buf(dir.path().to_path_buf()).unwrap(),
        };

        let cfg = generate_project(&opts).expect("generate rust project");
        assert_eq!(cfg.name, "test-rust-nxp");
        assert!(dir.path().join("src/main.rs").exists());
        assert!(dir.path().join("Cargo.toml").exists());
        assert!(dir.path().join("memory.x").exists());
    }
}
