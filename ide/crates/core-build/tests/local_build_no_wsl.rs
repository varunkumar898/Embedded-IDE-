use core_build::backend::{BuildBackendDispatcher, LocalBuildBackend};
use core_build::{BuildBackend, BuildLogEntry, RemoteBuildConfig};
use core_project::{Framework, Language, ProjectConfig, TargetMcu, TargetVendor};
use std::fs;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[test]
fn test_build_backend_dispatcher_always_selects_local() {
    let remote_config = RemoteBuildConfig::default();

    let backend = BuildBackendDispatcher::select_backend(&remote_config, false);
    assert_eq!(backend.name(), "Local");
    assert!(!backend.name().contains("Remote"));
    assert!(!backend.name().contains("Docker"));
    assert!(!backend.name().contains("WSL"));
}

#[test]
fn test_local_build_runs_natively_without_wsl_or_docker() {
    // 1. Create temporary project directory
    let temp_base = std::env::temp_dir().join(format!("ide_local_no_wsl_{}", std::process::id()));
    let _ = fs::remove_dir_all(&temp_base);
    fs::create_dir_all(&temp_base).expect("Failed to create temp project dir");

    let cmake_lists = temp_base.join("CMakeLists.txt");
    fs::write(
        &cmake_lists,
        "cmake_minimum_required(VERSION 3.20)\nproject(test_local_build NONE)\n",
    )
    .expect("Failed to write CMakeLists.txt");

    let src_dir = temp_base.join("src");
    fs::create_dir_all(&src_dir).expect("Failed to create src dir");
    let main_c = src_dir.join("main.c");
    fs::write(&main_c, "int main(void) { return 0; }\n").expect("Failed to write main.c");

    let target = TargetMcu {
        device_key: None,
        vendor: TargetVendor::Stm32,
        family: "STM32F4".into(),
        part_number: "STM32F401RE".into(),
        core: "Cortex-M4".into(),
        flash_bytes: 512 * 1024,
        ram_bytes: 96 * 1024,
        svd_file: None,
    };
    let mut project = ProjectConfig::default_for(
        "test_local_build",
        target,
        Language::C,
        Framework::Baremetal,
    );
    project.active_config = "Debug".into();

    let backend = LocalBuildBackend;
    assert_eq!(backend.name(), "Local");

    let cancel_token = Arc::new(AtomicBool::new(false));
    let collected_logs = Arc::new(Mutex::new(Vec::<BuildLogEntry>::new()));
    let logs_clone = Arc::clone(&collected_logs);

    // 2. Execute local build
    let build_res = backend.build_with_options(
        &project,
        &temp_base,
        cancel_token,
        Duration::from_secs(30),
        move |entry| {
            logs_clone.lock().unwrap().push(entry);
        },
    );

    // 3. Assert execution succeeded
    assert!(
        build_res.is_ok(),
        "Local build must succeed without Docker/WSL. Error: {:?}",
        build_res.err()
    );

    // 4. Verify logged command lines and tool executions contain zero WSL or Docker references
    let logs = collected_logs.lock().unwrap();
    assert!(!logs.is_empty(), "Logs should be captured during build");
    for log in logs.iter() {
        let msg_lower = log.message.to_ascii_lowercase();
        assert!(
            !msg_lower.contains("wsl.exe"),
            "Build log must NOT contain wsl.exe: {}",
            log.message
        );
        assert!(
            !msg_lower.contains("docker.exe") && !msg_lower.contains("docker run"),
            "Build log must NOT contain docker: {}",
            log.message
        );
        assert!(
            !msg_lower.contains("mini-dock"),
            "Build log must NOT contain mini-dock: {}",
            log.message
        );
    }

    // 5. Cleanup
    let _ = fs::remove_dir_all(&temp_base);
}
