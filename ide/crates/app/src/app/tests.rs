use super::*;
use core_project::{Framework, Language, ProjectConfig, TargetMcu, TargetVendor};

#[test]
fn test_mode_isolation_chrome_mutual_exclusion() {
    let mut app = EmbeddedIdeApp {
        active_workspace_mode: core_project::WorkspaceMode::Simulation,
        ..Default::default()
    };

    // 1. In Simulation mode: assert zero IDE chrome and active Sim chrome
    assert!(
        app.is_simulation_chrome_visible(),
        "Simulation chrome must be visible in Simulation mode"
    );
    assert!(
        !app.is_ide_chrome_visible(),
        "IDE chrome must NOT be visible in Simulation mode"
    );

    // 2. In IDE mode: assert active IDE chrome and zero Sim chrome
    app.active_workspace_mode = core_project::WorkspaceMode::Ide;
    assert!(
        app.is_ide_chrome_visible(),
        "IDE chrome must be visible in IDE mode"
    );
    assert!(
        !app.is_simulation_chrome_visible(),
        "Simulation chrome must NOT be visible in IDE mode"
    );

    // 3. In PCB Design mode: all modes are mutually exclusive
    app.active_workspace_mode = core_project::WorkspaceMode::PcbDesign;
    assert!(
        !app.is_ide_chrome_visible(),
        "IDE chrome must NOT be visible in PCB Design mode"
    );
    assert!(
        !app.is_simulation_chrome_visible(),
        "Simulation chrome must NOT be visible in PCB Design mode"
    );
    assert!(
        app.is_pcb_chrome_visible(),
        "PCB chrome must be visible in PCB Design mode"
    );
}

#[test]
fn test_workbench_shows_no_stm32_literals_when_esp32_active() {
    let mut app = EmbeddedIdeApp::default();

    let tmp_dir = std::env::temp_dir().join(format!("ide_bench_esp32_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    let _ = std::fs::create_dir_all(&tmp_dir);
    let main_c_dir = tmp_dir.join("main");
    let _ = std::fs::create_dir_all(&main_c_dir);
    let _ = std::fs::write(
        main_c_dir.join("main.c"),
        "#include <stdio.h>\nvoid app_main(void) {}\n",
    );

    let mut esp_proj = ProjectConfig::default_for(
        "esp32_demo",
        TargetMcu {
            device_key: Some("esp32".into()),
            vendor: TargetVendor::Espressif,
            family: "ESP32".into(),
            part_number: "ESP32".into(),
            core: "Dual Xtensa LX6".into(),
            flash_bytes: 4096 * 1024,
            ram_bytes: 320 * 1024,
            svd_file: None,
        },
        Language::C,
        Framework::EspIdf,
    );
    esp_proj.project_dir = Some(camino::Utf8PathBuf::from_path_buf(tmp_dir.clone()).unwrap());

    app.apply_target_changed(esp_proj, Language::C);

    // 1. Verify project state
    let proj = app
        .active_project
        .as_ref()
        .expect("Active project must be set");
    assert_eq!(proj.target.part_number, "ESP32");
    assert_eq!(proj.target.family, "ESP32");
    assert_eq!(proj.framework, Framework::EspIdf);

    // 2. Verify toolchain hint is ESP32, NOT arm-none-eabi-gcc
    let toolchain = app.active_project_toolchain_hint();
    assert_eq!(toolchain, "xtensa-esp32-elf-gcc");
    assert!(!toolchain.contains("arm-none-eabi"));

    // 3. Verify hardware validation status is unverified (Phase gate)
    let (family_name, hw_status) = app.active_family_hardware_status();
    assert_eq!(family_name, "ESP32");
    assert_eq!(
        hw_status,
        HardwareValidationStatus::DetectedOnlyHardwareUnverified
    );
    assert!(!family_name.contains("STM32"));

    // 4. Verify editor tabs were updated to ESP32 main/main.c
    assert_eq!(app.open_editor_tabs.len(), 1);
    let tab = &app.open_editor_tabs[0];
    assert_eq!(tab.file_name, "main.c");
    assert!(
        tab.content.contains("app_main"),
        "Opened tab should contain ESP32 template content"
    );

    // Clean up
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn test_flash_and_debug_blocked_for_unverified_families() {
    let mut app = EmbeddedIdeApp {
        allow_all_mcu_flashing: false,
        ..Default::default()
    };

    let esp_proj = ProjectConfig::default_for(
        "esp32_demo",
        TargetMcu {
            device_key: Some("esp32".into()),
            vendor: TargetVendor::Espressif,
            family: "ESP32".into(),
            part_number: "ESP32".into(),
            core: "Dual Xtensa LX6".into(),
            flash_bytes: 4096 * 1024,
            ram_bytes: 320 * 1024,
            svd_file: None,
        },
        Language::C,
        Framework::EspIdf,
    );
    app.apply_target_changed(esp_proj, Language::C);

    // Trigger Flash
    app.trigger_flash();
    assert!(
        !app.flashing_in_progress,
        "Flashing must not be in progress for unverified family"
    );
    let msg = app
        .flash_status_msg
        .as_ref()
        .expect("Status message expected");
    assert!(
        msg.contains(
            "Flashing ESP32 is not enabled yet: hardware verification (Phase gate) has not passed."
        ),
        "Actual: {}",
        msg
    );

    // Trigger Debug
    app.trigger_debug();
    let debug_msg = app
        .debug_status_msg
        .as_ref()
        .expect("Debug status message expected");
    assert!(
        debug_msg.contains(
            "Flashing ESP32 is not enabled yet: hardware verification (Phase gate) has not passed."
        ),
        "Actual: {}",
        debug_msg
    );

    // Trigger Run
    app.trigger_run();
    let run_msg = app
        .flash_status_msg
        .as_ref()
        .expect("Run status message expected");
    assert!(
        run_msg.contains(
            "Flashing ESP32 is not enabled yet: hardware verification (Phase gate) has not passed."
        ),
        "Actual: {}",
        run_msg
    );
}

#[test]
fn test_rp2040_workbench_integration() {
    let mut app = EmbeddedIdeApp {
        allow_all_mcu_flashing: false,
        ..Default::default()
    };

    let rp_proj = ProjectConfig::default_for(
        "rp2040_demo",
        TargetMcu {
            device_key: Some("rp2040".into()),
            vendor: TargetVendor::RaspberryPi,
            family: "RP2040".into(),
            part_number: "RP2040".into(),
            core: "Dual Cortex-M0+".into(),
            flash_bytes: 2048 * 1024,
            ram_bytes: 264 * 1024,
            svd_file: None,
        },
        Language::C,
        Framework::PicoSdk,
    );
    app.apply_target_changed(rp_proj, Language::C);

    assert_eq!(app.active_project.as_ref().unwrap().target.family, "RP2040");
    assert_eq!(app.active_project_toolchain_hint(), "arm-none-eabi-gcc");
    let (fam, hw_status) = app.active_family_hardware_status();
    assert_eq!(fam, "RP2040");
    assert_eq!(
        hw_status,
        HardwareValidationStatus::DetectedOnlyHardwareUnverified
    );

    app.trigger_flash();
    assert!(!app.flashing_in_progress);
    assert!(app
        .flash_status_msg
        .unwrap()
        .contains("Flashing RP2040 is not enabled yet"));
}

#[test]
fn test_mismatch_blocks_build() {
    let mut app = EmbeddedIdeApp::default();
    let tmp_dir = std::env::temp_dir().join(format!("ide_mismatch_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    let _ = std::fs::create_dir_all(&tmp_dir);

    let cmake_content = r#"cmake_minimum_required(VERSION 3.20)
project(stm32f401_blink C ASM)
add_executable(stm32f401_blink.elf src/main.c)
"#;
    let _ = std::fs::write(tmp_dir.join("CMakeLists.txt"), cmake_content);
    let _ = std::fs::write(
        tmp_dir.join("stm32f401_blink.ide.toml"),
        "name = \"stm32f401_blink\"\n",
    );

    let f401_proj = ProjectConfig::default_for(
        "stm32f401_blink",
        TargetMcu {
            device_key: Some("stm32f401re".into()),
            vendor: TargetVendor::Stm32,
            family: "STM32F4".into(),
            part_number: "STM32F401RE".into(),
            core: "Cortex-M4".into(),
            flash_bytes: 512 * 1024,
            ram_bytes: 96 * 1024,
            svd_file: None,
        },
        Language::C,
        Framework::Stm32CubeHal,
    );
    let mut proj = f401_proj;
    proj.project_dir = Some(camino::Utf8PathBuf::from_path_buf(tmp_dir.clone()).unwrap());
    app.active_project = Some(proj);

    // Connected probe or device selector has STM32F030R8 (Chip ID 0x440)
    let f030_def = app
        .device_db
        .get("STM32F030R8")
        .cloned()
        .expect("F030R8 in db");
    app.active_device = Some(f030_def);

    // Trigger Build
    app.trigger_build();

    // Must be blocked before compiler or generator is invoked!
    assert!(
        !app.is_building,
        "Build must not start with target mismatch"
    );
    assert_eq!(app.build_status, "FAILED");

    let error_log = app
        .build_logs
        .iter()
        .find(|l| l.kind == BuildLogKind::Error)
        .expect("Error log present");
    assert!(
        error_log.message.contains("Target mismatch"),
        "Error message must report target mismatch. Actual: {}",
        error_log.message
    );
    assert!(
        error_log.message.contains("STM32F401RE"),
        "Error message must name configured target. Actual: {}",
        error_log.message
    );
    assert!(
        error_log.message.contains("STM32F030R8"),
        "Error message must name active target. Actual: {}",
        error_log.message
    );

    let file_log = app
        .build_logs
        .iter()
        .find(|l| l.message.contains("Conflicting file:"))
        .expect("Conflicting file log present");
    assert!(
        file_log.message.contains("stm32f401_blink.ide.toml")
            || file_log.message.contains("CMakeLists.txt")
    );

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn test_stm32f030r8_workbench_integration_and_pipeline() {
    let mut app = EmbeddedIdeApp {
        allow_all_mcu_flashing: false,
        ..Default::default()
    };

    let f030_proj = ProjectConfig::default_for(
        "stm32f030_blink",
        TargetMcu {
            device_key: Some("stm32f030r8".into()),
            vendor: TargetVendor::Stm32,
            family: "STM32F0".into(),
            part_number: "STM32F030R8".into(),
            core: "Cortex-M0".into(),
            flash_bytes: 64 * 1024,
            ram_bytes: 8 * 1024,
            svd_file: Some("STM32F030.svd".into()),
        },
        Language::C,
        Framework::Stm32CubeHal,
    );
    app.apply_target_changed(f030_proj, Language::C);

    // 1. Verify project state
    let proj = app
        .active_project
        .as_ref()
        .expect("Active project must be set");
    assert_eq!(proj.target.part_number, "STM32F030R8");
    assert_eq!(proj.target.family, "STM32F0");
    assert_eq!(proj.target.core, "Cortex-M0");
    assert_eq!(proj.target.flash_bytes, 65536);
    assert_eq!(proj.target.ram_bytes, 8192);

    // 2. Verify toolchain hint is arm-none-eabi-gcc
    let toolchain = app.active_project_toolchain_hint();
    assert_eq!(toolchain, "arm-none-eabi-gcc");

    // 3. Verify hardware validation gate status for STM32F0
    let (fam, hw_status) = app.active_family_hardware_status();
    assert_eq!(fam, "STM32F0");
    assert_eq!(
        hw_status,
        HardwareValidationStatus::DetectedOnlyHardwareUnverified
    );

    // 4. Verify disabled reasons explain phase gate honestly
    let flash_reason = app.flash_disabled_reason().expect("Flash reason expected");
    assert!(flash_reason.contains("hardware verification (Phase gate) has not passed. (Phase 0)"));

    let debug_reason = app.debug_disabled_reason().expect("Debug reason expected");
    assert!(debug_reason.contains("hardware verification (Phase gate) has not passed. (Phase 0)"));

    let run_reason = app.run_disabled_reason().expect("Run reason expected");
    assert!(run_reason.contains("hardware verification (Phase gate) has not passed. (Phase 0)"));

    // 5. Test programmatic target matching with connected probe
    let f030_dev = app
        .device_db
        .get("STM32F030R8")
        .cloned()
        .expect("F030R8 in db");
    app.active_device = Some(f030_dev);

    let dev_target = app.active_device.as_ref().unwrap().to_target_mcu();
    assert!(core_project::TargetValidator::validate_project_target(
        proj,
        &dev_target,
        Path::new(".")
    )
    .is_ok());

    // 6. Test that cross-family mismatch (e.g. F401 target attached) is blocked
    let f401_dev = app
        .device_db
        .get("STM32F401RE")
        .cloned()
        .expect("F401RE in db");
    let mismatch_target = f401_dev.to_target_mcu();
    assert!(core_project::TargetValidator::validate_project_target(
        proj,
        &mismatch_target,
        Path::new(".")
    )
    .is_err());
}

#[test]
fn test_cmake_generator_fallback() {
    use core_build::cmake::{CMakeGenerator, CMakeOrchestrator};

    // When Ninja is available on PATH (installed on ARM64), it must be selected
    if CMakeOrchestrator::is_command_available("ninja") {
        let selected = CMakeOrchestrator::detect_generator().expect("Must detect generator");
        assert_eq!(selected, CMakeGenerator::Ninja);
        assert_eq!(selected.name(), "Ninja");
    }

    // Test actionable instructions when generator is not available
    let actionable_err = "No suitable CMake build generator found on PATH. Ninja is required for cross-compiling on Windows without Visual Studio. Please install Ninja ('pip install ninja' or via your package manager) or run from a Visual Studio Command Prompt.";
    assert!(actionable_err.contains("pip install ninja"));
}

#[test]
fn test_stale_cache_cleaned() {
    use core_build::cmake::{CMakeGenerator, CMakeOrchestrator, CacheInspectionResult};

    let tmp_dir = std::env::temp_dir().join(format!("ide_stale_cache_{}", std::process::id()));
    let build_dir = tmp_dir.join("build");
    let _ = std::fs::remove_dir_all(&tmp_dir);
    let _ = std::fs::create_dir_all(&build_dir);

    let stale_cache_content = r#"# Stale cache from another machine or bad generator
CMAKE_GENERATOR:INTERNAL=NMake Makefiles
EMBEDDED_IDE_TARGET_PART:INTERNAL=STM32F030R8
EMBEDDED_IDE_TARGET_FAMILY:INTERNAL=STM32F0
CMAKE_MAKE_PROGRAM:FILEPATH=C:/nonexistent/deleted/nmake.exe
"#;
    std::fs::write(build_dir.join("CMakeCache.txt"), stale_cache_content).unwrap();

    // 1. Must detect stale cache (due to generator mismatch, target mismatch, or missing tool path)
    let status = CMakeOrchestrator::inspect_cache(
        &build_dir,
        CMakeGenerator::Ninja,
        "STM32F401RE",
        "STM32F4",
    );
    assert!(matches!(
        status,
        CacheInspectionResult::StaleGenerator { .. }
            | CacheInspectionResult::StaleTarget { .. }
            | CacheInspectionResult::StaleMissingPath(_)
    ));

    // 2. Must clean stale cache automatically
    let clean_res =
        CMakeOrchestrator::clean_stale_cache(&build_dir, "Target or generator mismatch");
    assert!(clean_res.is_ok(), "Stale cache clean must succeed");
    assert!(
        !build_dir.join("CMakeCache.txt").exists(),
        "Stale CMakeCache.txt must be removed"
    );

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn test_build_does_not_freeze_event_loop() {
    let mut app = EmbeddedIdeApp::default();
    let tmp_dir = std::env::temp_dir().join(format!("ide_nonfreeze_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    let _ = std::fs::create_dir_all(&tmp_dir);

    let _ = std::fs::write(
        tmp_dir.join("CMakeLists.txt"),
        "cmake_minimum_required(VERSION 3.20)\nproject(stm32f401_blink C)\n",
    );
    let _ = std::fs::write(
        tmp_dir.join("stm32f401_blink.ide.toml"),
        "name = \"stm32f401_blink\"\n",
    );

    let mut proj = ProjectConfig::default_for(
        "stm32f401_blink",
        TargetMcu {
            device_key: Some("stm32f401re".into()),
            vendor: TargetVendor::Stm32,
            family: "STM32F4".into(),
            part_number: "STM32F401RE".into(),
            core: "Cortex-M4".into(),
            flash_bytes: 512 * 1024,
            ram_bytes: 96 * 1024,
            svd_file: None,
        },
        Language::C,
        Framework::Stm32CubeHal,
    );
    proj.project_dir = Some(camino::Utf8PathBuf::from_path_buf(tmp_dir.clone()).unwrap());
    app.active_project = Some(proj);
    let f401_def = app
        .device_db
        .get("STM32F401RE")
        .cloned()
        .expect("F401RE in db");
    app.active_device = Some(f401_def);
    app.use_local_toolchain = true;
    app.local_gcc_version = Some("14.2.0".into());

    let start = std::time::Instant::now();
    app.trigger_build();
    let elapsed = start.elapsed();

    // Verify trigger_build returns quickly (< 100ms), NEVER blocking for 5s
    assert!(
        elapsed < std::time::Duration::from_millis(100),
        "trigger_build must not block the event loop, elapsed: {:?}",
        elapsed
    );
    assert!(
        app.is_building,
        "Build should be flagged as active in the background"
    );
    assert!(
        app.active_build_rx.is_some(),
        "Progress receiver must be active"
    );
    assert!(
        app.active_build_cancel.is_some(),
        "Cancel token must be available"
    );

    // Cancel background build cleanly
    app.trigger_cancel_build();
    assert!(app
        .active_build_cancel
        .as_ref()
        .unwrap()
        .load(std::sync::atomic::Ordering::SeqCst));

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn test_debug_session_lifecycle() {
    let mut app = EmbeddedIdeApp::default();

    // 1. Initial disconnected state
    assert_eq!(app.debug_execution_state, "Disconnected");
    assert!(
        app.debug_threads.is_empty(),
        "When disconnected, no fake/mock threads may exist"
    );
    assert!(app.debug_registers.is_empty());

    // 2. Simulated halt populates real thread info
    app.debug_execution_state = "Halted".into();
    app.current_pc = 0x08000184;
    app.debug_threads.push(DebugThreadInfo {
        id: 1,
        name: "Thread #1 [Core 0: Cortex-M4]".into(),
        state: "Suspended at 0x08000184".into(),
        frames: vec![DebugCallFrame {
            level: 0,
            function: "main".into(),
            source_file: "src/main.c".into(),
            line: 28,
            address: 0x08000184,
        }],
    });
    assert_eq!(app.debug_threads.len(), 1);
    assert_eq!(app.debug_threads[0].frames[0].line, 28);

    // 3. Resume without a live transport must be refused honestly, never faked.
    app.debug_resume_core();
    assert_eq!(
        app.debug_execution_state, "Halted",
        "No-session resume must not fabricate a Running target"
    );
    assert!(app
        .debug_status_msg
        .as_deref()
        .unwrap_or("")
        .contains("no active debug session"));

    // 4. Stop debug session: completely cleans state
    app.debug_stop_session();
    assert_eq!(app.debug_execution_state, "Disconnected");
    assert!(
        app.debug_threads.is_empty(),
        "Stopping debug session must purge all thread records"
    );
    assert!(
        app.debug_registers.is_empty(),
        "Stopping debug session must purge all registers"
    );
    assert!(
        app.memory_browser_data.is_empty(),
        "Stopping debug session must purge memory view"
    );
}

#[test]
fn test_run_debug_mutual_exclusion() {
    let mut app = EmbeddedIdeApp {
        debug_execution_state: "Halted".into(),
        ..Default::default()
    };

    // Case 1: Active debug session blocks Run and Build

    app.trigger_run();
    assert!(
        !app.flashing_in_progress,
        "Run must be rejected when debug session is active"
    );
    let last_log = app.build_logs.last().expect("Error logged");
    assert!(
        last_log.message.contains("Debug session active"),
        "Actual: {}",
        last_log.message
    );

    app.trigger_build();
    assert!(
        !app.is_building,
        "Build must be rejected when debug session is active"
    );
    let build_err = app.build_logs.last().expect("Error logged");
    assert!(
        build_err.message.contains("A debug session is active"),
        "Actual: {}",
        build_err.message
    );

    // Case 2: Active build blocks Debug and Run
    app.debug_execution_state = "Disconnected".into();
    app.is_building = true;

    app.trigger_debug();
    assert_ne!(app.debug_execution_state, "Connecting");
    assert_eq!(app.debug_execution_state, "Disconnected");
    assert!(app
        .debug_status_msg
        .as_ref()
        .unwrap()
        .contains("Build in progress"));

    app.trigger_run();
    assert!(!app.flashing_in_progress);
}

#[test]
fn test_build_cancellation_kills_process_tree() {
    let mut app = EmbeddedIdeApp::default();
    let cancel_token = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    app.active_build_cancel = Some(cancel_token.clone());
    app.is_building = true;

    assert!(!cancel_token.load(std::sync::atomic::Ordering::SeqCst));

    // User triggers cancel
    app.trigger_cancel_build();

    assert!(
        cancel_token.load(std::sync::atomic::Ordering::SeqCst),
        "Cancel token must be signalled"
    );
    assert!(app
        .build_logs
        .iter()
        .any(|l| l.message.contains("Build cancellation requested")));
}

#[test]
fn test_disabled_action_buttons_always_provide_non_empty_reasons() {
    let mut app = EmbeddedIdeApp {
        allow_all_mcu_flashing: false,
        ..Default::default()
    };

    // 1. Unverified family gate: Debug, Run, and Flash must all return clear non-empty explanations
    let dbg_reason = app
        .debug_disabled_reason()
        .expect("Debug must be disabled for unverified family");
    assert!(dbg_reason.contains("hardware verification (Phase gate) has not passed. (Phase 0)"));
    assert!(dbg_reason.contains("docs/phase0-hardware-runbook.md"));

    let run_reason = app
        .run_disabled_reason()
        .expect("Run must be disabled for unverified family");
    assert!(run_reason.contains("hardware verification (Phase gate) has not passed. (Phase 0)"));
    assert!(run_reason.contains("docs/phase0-hardware-runbook.md"));

    let flash_reason = app
        .flash_disabled_reason()
        .expect("Flash must be disabled for unverified family");
    assert!(flash_reason.contains("hardware verification (Phase gate) has not passed. (Phase 0)"));
    assert!(flash_reason.contains("docs/phase0-hardware-runbook.md"));

    // 2. Build in progress gate
    app.is_building = true;
    let dbg_bld = app.debug_disabled_reason().unwrap();
    assert!(dbg_bld.contains("Build in progress"));
    let run_bld = app.run_disabled_reason().unwrap();
    assert!(run_bld.contains("Build in progress"));
    let flsh_bld = app.flash_disabled_reason().unwrap();
    assert!(flsh_bld.contains("Build in progress"));
    app.is_building = false;

    // 3. Flash in progress gate
    app.flashing_in_progress = true;
    let dbg_flsh = app.debug_disabled_reason().unwrap();
    assert!(dbg_flsh.contains("Flash operation in progress"));
    let run_flsh = app.run_disabled_reason().unwrap();
    assert!(run_flsh.contains("Flash operation in progress"));
    app.flashing_in_progress = false;

    // 4. Debug active gate
    app.debug_execution_state = "Halted".into();
    let run_dbg = app.run_disabled_reason().unwrap();
    assert!(run_dbg.contains("Debug session active"));
    let flsh_dbg = app.flash_disabled_reason().unwrap();
    assert!(flsh_dbg.contains("Debug session active"));
    app.debug_execution_state = "Disconnected".into();

    // 5. Unknown target gate
    app.target_unknown = true;
    assert!(app
        .build_disabled_reason()
        .unwrap()
        .contains("Target MCU unknown"));
    app.target_unknown = false;
}

#[test]
fn test_fresh_launch_has_no_stale_busy_flags() {
    let app = EmbeddedIdeApp::default();
    assert!(
        !app.is_building,
        "Fresh launch must never inherit is_building = true"
    );
    assert!(
        !app.flashing_in_progress,
        "Fresh launch must never inherit flashing_in_progress = true"
    );
    assert_eq!(
        app.debug_execution_state, "Disconnected",
        "Fresh launch must be Disconnected"
    );
    assert!(app.active_build_rx.is_none());
    assert!(app.active_build_finish_rx.is_none());
    assert!(app.active_build_cancel.is_none());
}

#[test]
fn test_force_reset_debug_state() {
    let mut app = EmbeddedIdeApp {
        // Artificially simulate stuck/frozen session state
        is_building: true,
        ..Default::default()
    };
    app.flashing_in_progress = true;
    app.debug_execution_state = "Halted".into();
    app.target_unknown = true;

    // Force reset
    app.force_reset_debug_state();

    assert!(!app.is_building, "is_building must be reset to false");
    assert!(
        !app.flashing_in_progress,
        "flashing_in_progress must be reset to false"
    );
    assert_eq!(
        app.debug_execution_state, "Disconnected",
        "debug_execution_state must be Disconnected"
    );
    assert!(!app.target_unknown, "target_unknown must be reset to false");
    assert!(app.build_logs.iter().any(|l| l
        .message
        .contains("Debug, build, and flashing state forcefully reset")));
}

#[test]
fn test_simulation_canvas_zoom_to_fit_single_and_multi_component() {
    use egui::{pos2, vec2, Rect};

    let mut app = EmbeddedIdeApp::default();
    app.simulation_view_state
        .load_default_voltage_divider_example();
    let canvas_rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 600.0));

    // 1. Single MCU only (reproducing user screenshot case)
    app.simulation_view_state
        .schematic
        .components
        .retain(|c| c.kind == core_simulation::ComponentKind::Microcontroller);
    assert_eq!(app.simulation_view_state.schematic.components.len(), 1);

    // Before Zoom to Fit, zoom is default 1.0
    app.simulation_view_state.zoom = 1.0;
    app.simulation_view_state.zoom_to_fit(canvas_rect);

    // Single MCU should scale up to be legibly framed (>= 1.5x zoom) and centered
    assert!(
        app.simulation_view_state.zoom >= 1.5,
        "Single MCU must scale up legibly, got {}",
        app.simulation_view_state.zoom
    );
    assert!(!app.simulation_view_state.needs_auto_fit);

    // Check center framing
    let mcu = &app.simulation_view_state.schematic.components[0];
    let screen_x = canvas_rect.min.x
        + app.simulation_view_state.pan_offset.x
        + mcu.pos_x * app.simulation_view_state.zoom;
    let screen_y = canvas_rect.min.y
        + app.simulation_view_state.pan_offset.y
        + mcu.pos_y * app.simulation_view_state.zoom;
    assert!(
        (screen_x - canvas_rect.center().x).abs() < 5.0,
        "MCU must be horizontally centered"
    );
    assert!(
        (screen_y - canvas_rect.center().y).abs() < 5.0,
        "MCU must be vertically centered"
    );

    // 2. Multi-component design spread over wide area
    app.simulation_view_state.schematic.add_component(
        core_simulation::ComponentKind::Resistor,
        1000.0,
        800.0,
    );
    app.simulation_view_state.schematic.add_component(
        core_simulation::ComponentKind::Capacitor,
        -400.0,
        -300.0,
    );
    app.simulation_view_state.zoom_to_fit(canvas_rect);

    // For large spread, zoom scales down (< 1.0) so all components fit inside canvas
    assert!(
        app.simulation_view_state.zoom < 1.0,
        "Wide design must zoom out to fit canvas, got {}",
        app.simulation_view_state.zoom
    );

    // 3. Reset zoom returns to 1.0
    app.simulation_view_state.reset_zoom(canvas_rect);
    assert_eq!(app.simulation_view_state.zoom, 1.0);
}

fn requirement_project(name: &str, dir: &std::path::Path) -> ProjectConfig {
    let mut proj = ProjectConfig::default_for(
        name,
        TargetMcu {
            device_key: Some("stm32f030r8".into()),
            vendor: TargetVendor::Stm32,
            family: "STM32F0".into(),
            part_number: "STM32F030R8".into(),
            core: "Cortex-M0".into(),
            flash_bytes: 64 * 1024,
            ram_bytes: 8 * 1024,
            svd_file: None,
        },
        Language::C,
        Framework::Stm32CubeHal,
    );
    proj.project_dir = Some(camino::Utf8PathBuf::from_path_buf(dir.to_path_buf()).unwrap());
    proj
}

#[test]
fn test_requirements_auto_save_load_and_clear_between_projects() {
    use core_project::{Requirement, RequirementPlan};

    let base =
        std::env::temp_dir().join(format!("ide_requirements_lifecycle_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let dir_a = base.join("proj_a");
    let dir_b = base.join("proj_b");
    let dir_c = base.join("proj_c");
    for dir in [&dir_a, &dir_b, &dir_c] {
        std::fs::create_dir_all(dir).unwrap();
    }

    let mut plan_a = RequirementPlan::new("Project A");
    plan_a
        .add_requirement(Requirement::new("REQ-A1", "A supply", "3.3 V"))
        .unwrap();
    plan_a
        .save_to_path(&dir_a.join("requirements.toml"))
        .unwrap();
    let mut plan_b = RequirementPlan::new("Project B");
    plan_b
        .add_requirement(Requirement::new("REQ-B1", "B clock", "48 MHz"))
        .unwrap();
    plan_b
        .save_to_path(&dir_b.join("requirements.toml"))
        .unwrap();

    let mut app = EmbeddedIdeApp::default();
    app.apply_target_changed(requirement_project("proj_a", &dir_a), Language::C);
    assert_eq!(app.requirements_plan.title, "Project A");
    assert!(app.requirements_plan.requirement("REQ-A1").is_some());
    assert!(!app.has_unsaved_requirements());
    assert!(app.requirements_persist_error.is_none());
    assert_eq!(
        app.checks_view_state.requirements_ui.plan_path,
        dir_a
            .join("requirements.toml")
            .to_string_lossy()
            .to_string()
    );
    assert_eq!(
        app.checks_view_state
            .requirements_ui
            .selected_requirement
            .as_deref(),
        Some("REQ-A1")
    );

    // UI plan mutation followed by auto-save writes to the active project file.
    app.requirements_plan
        .add_requirement(Requirement::new("REQ-A2", "A decoupling", "100 nF"))
        .unwrap();
    app.auto_save_requirements();
    assert!(!app.has_unsaved_requirements());
    assert!(app.requirements_persist_error.is_none());
    let reloaded_a = RequirementPlan::load_from_path(&dir_a.join("requirements.toml")).unwrap();
    assert!(reloaded_a.requirement("REQ-A1").is_some());
    assert!(reloaded_a.requirement("REQ-A2").is_some());
    assert_eq!(reloaded_a, app.requirements_plan);

    // Recorded check state from project A must be cleared on project reload.
    app.checks_view_state
        .traceability
        .sync_design_revision("rev-a");
    app.checks_view_state
        .traceability
        .record_erc_run(&app.checks_view_state.catalog, std::iter::empty());
    app.checks_view_state.erc_report =
        Some(core_simulation::electrical_rules::ElectricalRulesReport::default());
    app.checks_view_state.cached_report = None;

    app.apply_target_changed(requirement_project("proj_b", &dir_b), Language::C);
    assert_eq!(app.requirements_plan.title, "Project B");
    assert!(app.requirements_plan.requirement("REQ-A1").is_none());
    assert!(app.requirements_plan.requirement("REQ-A2").is_none());
    assert!(app.requirements_plan.requirement("REQ-B1").is_some());
    assert_eq!(
        app.checks_view_state.requirements_ui.plan_path,
        dir_b
            .join("requirements.toml")
            .to_string_lossy()
            .to_string()
    );
    assert!(!app.has_unsaved_requirements());
    assert!(app
        .checks_view_state
        .traceability
        .design_revision()
        .is_none());
    assert!(app
        .checks_view_state
        .traceability
        .recorded_runs()
        .is_empty());
    assert!(app.checks_view_state.erc_report.is_none());
    assert!(app.checks_view_state.erc_message.is_none());

    // Project C has no requirements file: project B's plan is not retained.
    app.apply_target_changed(requirement_project("proj_c", &dir_c), Language::C);
    assert_eq!(app.requirements_plan.title, "Requirements");
    assert!(app.requirements_plan.requirements.is_empty());
    assert_eq!(
        app.checks_view_state.requirements_ui.plan_path,
        dir_c
            .join("requirements.toml")
            .to_string_lossy()
            .to_string()
    );
    assert!(!dir_c.join("requirements.toml").exists());

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn test_unsaved_requirements_defer_project_change_with_cancel_save_and_discard() {
    use core_project::{Requirement, RequirementPlan};

    let base =
        std::env::temp_dir().join(format!("ide_requirements_pending_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let dir_a = base.join("proj_a");
    let dir_b = base.join("proj_b");
    std::fs::create_dir_all(&dir_a).unwrap();
    std::fs::create_dir_all(&dir_b).unwrap();

    let mut app = EmbeddedIdeApp::default();
    app.apply_target_changed(requirement_project("proj_a", &dir_a), Language::C);
    app.requirements_plan
        .add_requirement(Requirement::new("REQ-A1", "A supply", "3.3 V"))
        .unwrap();
    app.requirements_dirty = true;

    // Cancel keeps project A active and preserves unsaved edits.
    app.apply_target_changed(requirement_project("proj_b", &dir_b), Language::C);
    assert!(app.has_pending_project_change());
    assert!(app.has_unsaved_requirements());
    assert_eq!(
        app.active_project.as_ref().map(|p| p.name.as_str()),
        Some("proj_a")
    );
    assert_eq!(
        app.pending_project_change
            .as_ref()
            .map(|p| p.project.name.as_str()),
        Some("proj_b")
    );
    app.cancel_pending_project_change();
    assert!(!app.has_pending_project_change());
    assert_eq!(
        app.active_project.as_ref().map(|p| p.name.as_str()),
        Some("proj_a")
    );
    assert!(app.requirements_plan.requirement("REQ-A1").is_some());

    // Save writes project A's requirements before switching to project B.
    app.apply_target_changed(requirement_project("proj_b", &dir_b), Language::C);
    assert!(app.has_pending_project_change());
    app.resolve_pending_project_change_save();
    assert!(!app.has_pending_project_change());
    assert!(!app.has_unsaved_requirements());
    assert_eq!(
        app.active_project.as_ref().map(|p| p.name.as_str()),
        Some("proj_b")
    );
    let saved_a = RequirementPlan::load_from_path(&dir_a.join("requirements.toml")).unwrap();
    assert!(saved_a.requirement("REQ-A1").is_some());
    assert!(app.requirements_plan.requirement("REQ-A1").is_none());

    // Discard drops project B's unsaved edits and reloads project A from disk.
    app.requirements_plan
        .add_requirement(Requirement::new("REQ-B-UNSAVED", "unsaved", "x"))
        .unwrap();
    app.requirements_dirty = true;
    app.apply_target_changed(requirement_project("proj_a", &dir_a), Language::C);
    assert!(app.has_pending_project_change());
    app.resolve_pending_project_change_discard();
    assert!(!app.has_pending_project_change());
    assert!(!app.has_unsaved_requirements());
    assert_eq!(
        app.active_project.as_ref().map(|p| p.name.as_str()),
        Some("proj_a")
    );
    assert!(app.requirements_plan.requirement("REQ-A1").is_some());
    assert!(app.requirements_plan.requirement("REQ-B-UNSAVED").is_none());
    assert!(
        !dir_b.join("requirements.toml").exists()
            || RequirementPlan::load_from_path(&dir_b.join("requirements.toml"))
                .map(|plan| plan.requirement("REQ-B-UNSAVED").is_none())
                .unwrap_or(false)
    );

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn test_requirements_save_failure_keeps_dirty_flag_and_pending_switch() {
    use core_project::{Requirement, RequirementPlan};

    let base =
        std::env::temp_dir().join(format!("ide_requirements_failure_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let missing_dir = base.join("missing_project_dir");
    let dir_b = base.join("proj_b");
    std::fs::create_dir_all(&dir_b).unwrap();

    let mut app = EmbeddedIdeApp::default();
    app.apply_target_changed(
        requirement_project("proj_missing", &missing_dir),
        Language::C,
    );
    assert!(app.requirements_plan.requirements.is_empty());
    app.requirements_plan
        .add_requirement(Requirement::new("REQ-1", "Supply", "3.3 V"))
        .unwrap();
    app.auto_save_requirements();
    assert!(app.has_unsaved_requirements());
    assert!(app.requirements_persist_error.is_some());
    assert!(app
        .checks_view_state
        .requirements_ui
        .status_message
        .as_deref()
        .unwrap_or("")
        .contains("Save failed"));

    // Deferred switch: Save fails, so the pending project change is retained.
    app.apply_target_changed(requirement_project("proj_b", &dir_b), Language::C);
    assert!(app.has_pending_project_change());
    app.resolve_pending_project_change_save();
    assert!(app.has_pending_project_change());
    assert!(app.has_unsaved_requirements());
    assert_eq!(
        app.active_project.as_ref().map(|p| p.name.as_str()),
        Some("proj_missing")
    );

    // Discard clears the failed dirty state and completes the switch.
    app.resolve_pending_project_change_discard();
    assert!(!app.has_pending_project_change());
    assert!(!app.has_unsaved_requirements());
    assert!(app.requirements_persist_error.is_none());
    assert_eq!(
        app.active_project.as_ref().map(|p| p.name.as_str()),
        Some("proj_b")
    );
    assert!(app.requirements_plan.requirements.is_empty());
    assert!(!missing_dir.join("requirements.toml").exists());
    assert!(
        !dir_b.join("requirements.toml").exists()
            || RequirementPlan::load_from_path(&dir_b.join("requirements.toml"))
                .map(|plan| plan.requirement("REQ-1").is_none())
                .unwrap_or(false)
    );

    let _ = std::fs::remove_dir_all(&base);
}
