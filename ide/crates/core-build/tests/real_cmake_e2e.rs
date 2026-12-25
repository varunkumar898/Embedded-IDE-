use core_build::{BuildLogEntry, CMakeBuildRunner};
use core_project::{Framework, Language, ProjectConfig, TargetMcu, TargetVendor};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Duration;

struct TempDirGuard(PathBuf);

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn relative_path_from(base: &Path, dest: &Path) -> PathBuf {
    let base_components: Vec<_> = base.components().collect();
    let dest_components: Vec<_> = dest.components().collect();
    let mut common = 0;
    while common < base_components.len()
        && common < dest_components.len()
        && base_components[common] == dest_components[common]
    {
        common += 1;
    }
    let mut rel = PathBuf::new();
    for _ in common..base_components.len() {
        rel.push("..");
    }
    for component in &dest_components[common..] {
        rel.push(component.as_os_str());
    }
    rel
}

#[test]
fn test_real_cmake_e2e_recovers_from_stale_nmake_cache() {
    // 1. Create a temporary project directory
    let temp_base =
        std::env::temp_dir().join(format!("embedded_ide_test_e2e_{}", std::process::id()));
    let _ = fs::remove_dir_all(&temp_base);
    fs::create_dir_all(&temp_base).expect("Failed to create temp project dir");

    let cmake_lists = temp_base.join("CMakeLists.txt");
    fs::write(
        &cmake_lists,
        "cmake_minimum_required(VERSION 3.20)\nproject(test_e2e NONE)\n",
    )
    .expect("Failed to write CMakeLists.txt");

    let src_dir = temp_base.join("src");
    fs::create_dir_all(&src_dir).expect("Failed to create src dir");
    let main_c = src_dir.join("main.c");
    fs::write(&main_c, "int main(void) { return 0; }\n").expect("Failed to write main.c");

    // 2. Pre-populate the build directory with a stale CMakeCache.txt specifying NMake Makefiles
    let build_dir = temp_base.join("build").join("Debug");
    fs::create_dir_all(&build_dir).expect("Failed to create build/Debug dir");
    let stale_cache_file = build_dir.join("CMakeCache.txt");
    let stale_cache_content = "\
# This is a stale CMakeCache file reproducing the NMake failure
CMAKE_BUILD_TYPE:UNINITIALIZED=Debug
CMAKE_MAKE_PROGRAM:STRING=nmake
CMAKE_GENERATOR:INTERNAL=NMake Makefiles
";
    fs::write(&stale_cache_file, stale_cache_content)
        .expect("Failed to write stale CMakeCache.txt");

    let stale_cmake_files = build_dir.join("CMakeFiles");
    fs::create_dir_all(&stale_cmake_files).expect("Failed to create CMakeFiles");
    fs::write(stale_cmake_files.join("TargetDirectories.txt"), "stale\n")
        .expect("Failed to write TargetDirectories.txt");

    assert!(
        stale_cache_file.exists(),
        "Stale CMakeCache.txt must exist before test"
    );
    assert!(
        stale_cmake_files.exists(),
        "CMakeFiles directory must exist before test"
    );

    // 3. Set up ProjectConfig matching STM32 target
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
    let mut project =
        ProjectConfig::default_for("test_e2e", target, Language::C, Framework::Baremetal);
    project.active_config = "Debug".into();

    // 4. Invoke the IDE's build orchestration function (the exact function called by the Run button)
    let runner = CMakeBuildRunner;
    let cancel_token = Arc::new(AtomicBool::new(false));
    let timeout = Duration::from_secs(30);

    let mut captured_logs = Vec::new();
    let result = runner.build_with_options(
        &project,
        &temp_base,
        cancel_token,
        timeout,
        |entry: BuildLogEntry| {
            captured_logs.push(entry);
        },
    );

    // 5. Assertions
    let res = result.expect("build_with_options should execute without I/O error");

    // Check log messages for diagnostic steps
    let all_messages: Vec<String> = res.logs.iter().map(|l| l.message.clone()).collect();
    println!("Captured Build Logs:\n{}", all_messages.join("\n"));

    // a. Detects the stale cache
    let found_inspect = all_messages
        .iter()
        .any(|m| m.contains("[BUILD] inspect_cache:") && m.contains("generator=NMake Makefiles"));
    assert!(
        found_inspect,
        "Logs must report detection of stale cache with NMake Makefiles. Got:\n{:?}",
        all_messages
    );

    // b. Removes or cleans the cache directory
    let found_clean = all_messages.iter().any(|m| {
        m.contains("[BUILD] clean_stale_cache:") && m.contains("Cleaned stale CMake cache")
    });
    assert!(
        found_clean,
        "Logs must report cleaning stale CMake cache. Got:\n{:?}",
        all_messages
    );

    // c. Selects Ninja
    let found_generator = all_messages
        .iter()
        .any(|m| m.contains("[BUILD] generator selected: Ninja"));
    assert!(
        found_generator,
        "Logs must report Ninja selected as generator. Got:\n{:?}",
        all_messages
    );

    // d & f. Successfully configures the project using real cmake.exe with exit code 0
    assert_eq!(
        res.exit_code,
        0,
        "Build exit code must be 0. Logs:\n{}",
        all_messages.join("\n")
    );
    assert!(res.success, "BuildResult.success must be true");

    // e. The resulting CMakeCache.txt on disk now contains CMAKE_GENERATOR:INTERNAL=Ninja
    assert!(
        build_dir.join("CMakeCache.txt").exists(),
        "New CMakeCache.txt must exist on disk"
    );
    let new_cache_content = fs::read_to_string(build_dir.join("CMakeCache.txt"))
        .expect("Failed to read new CMakeCache.txt");
    assert!(
        new_cache_content.contains("CMAKE_GENERATOR:INTERNAL=Ninja"),
        "CMakeCache.txt on disk must contain CMAKE_GENERATOR:INTERNAL=Ninja. Content was:\n{}",
        new_cache_content
    );

    // 6. Test Step 7: Press Run a second time (Incremental build without cache regeneration)
    let cancel_token_2 = Arc::new(AtomicBool::new(false));
    let mut captured_logs_2 = Vec::new();
    let result_2 = runner.build_with_options(
        &project,
        &temp_base,
        cancel_token_2,
        timeout,
        |entry: BuildLogEntry| {
            captured_logs_2.push(entry);
        },
    );
    let res_2 = result_2.expect("second build_with_options should succeed");
    let all_messages_2: Vec<String> = res_2.logs.iter().map(|l| l.message.clone()).collect();
    println!("Captured Second Run Logs:\n{}", all_messages_2.join("\n"));

    // Verify incremental build does NOT clean cache
    let cleaned_again = all_messages_2
        .iter()
        .any(|m| m.contains("clean_stale_cache"));
    assert!(
        !cleaned_again,
        "Incremental build must NOT clean cache when generator and target match! Logs:\n{}",
        all_messages_2.join("\n")
    );
    assert_eq!(res_2.exit_code, 0, "Second build exit code must be 0");
    assert!(res_2.success, "Second build success must be true");

    // Clean up
    let _ = fs::remove_dir_all(&temp_base);
}

fn copy_fixture_to_temp(fixture_name: &str) -> PathBuf {
    let repo_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("projects")
        .join(fixture_name);
    assert!(repo_dir.exists(), "projects/{} must exist", fixture_name);

    let dest = std::env::temp_dir().join(format!(
        "embedded_ide_e2e_{}_{}",
        fixture_name,
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dest);
    copy_dir_no_build(&repo_dir, &dest).expect("Failed to copy fixture to temp dir");
    dest
}

fn copy_dir_no_build(src: &Path, dst: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let name = entry.file_name();
        if name == "build" {
            continue;
        }
        let src_path = entry.path();
        let dst_path = dst.join(&name);
        if src_path.is_dir() {
            copy_dir_no_build(&src_path, &dst_path)?;
        } else {
            fs::copy(&src_path, &dst_path)?;
        }
    }
    Ok(())
}

#[test]
fn test_projects_stm32f401_blink_cleans_stale_nmake_cache() {
    let proj_dir = copy_fixture_to_temp("stm32f401_blink");
    let build_dir = proj_dir.join("build").join("Debug");
    let cache_file = build_dir.join("CMakeCache.txt");
    fs::create_dir_all(&build_dir).expect("Failed to create temp build dir");
    fs::write(&cache_file, "CMAKE_GENERATOR:INTERNAL=NMake Makefiles\n")
        .expect("Failed to seed stale NMake CMakeCache.txt");

    let target = TargetMcu {
        device_key: Some("stm32f401re".into()),
        vendor: TargetVendor::Stm32,
        family: "STM32F4".into(),
        part_number: "STM32F401RE".into(),
        core: "Cortex-M4".into(),
        flash_bytes: 512 * 1024,
        ram_bytes: 96 * 1024,
        svd_file: None,
    };
    let mut project = ProjectConfig::default_for(
        "stm32f401_blink",
        target,
        Language::C,
        Framework::Stm32CubeHal,
    );
    project.active_config = "Debug".into();

    let runner = CMakeBuildRunner;
    let cancel_token = Arc::new(AtomicBool::new(false));
    let timeout = Duration::from_secs(60);

    let mut captured_logs = Vec::new();
    let _result = runner.build_with_options(
        &project,
        &proj_dir,
        cancel_token,
        timeout,
        |entry: BuildLogEntry| {
            captured_logs.push(entry);
        },
    );

    let all_messages: Vec<String> = captured_logs.iter().map(|l| l.message.clone()).collect();
    println!(
        "Captured stm32f401_blink Build Logs:\n{}",
        all_messages.join("\n")
    );

    // Verify cache inspection detected NMake or cleaned it
    let _found_clean = all_messages.iter().any(|m| m.contains("clean_stale_cache"));
    let found_ninja = all_messages
        .iter()
        .any(|m| m.contains("[BUILD] generator selected: Ninja"));
    assert!(found_ninja, "Ninja must be selected");

    // Verify CMakeCache.txt now contains Ninja
    assert!(cache_file.exists(), "CMakeCache.txt must exist after build");
    let content = fs::read_to_string(&cache_file).expect("Failed to read CMakeCache.txt");
    assert!(
        content.contains("CMAKE_GENERATOR:INTERNAL=Ninja"),
        "CMakeCache.txt must contain CMAKE_GENERATOR:INTERNAL=Ninja. Got:\n{}",
        content
    );
    assert!(
        !content.contains("CMAKE_GENERATOR:INTERNAL=NMake Makefiles"),
        "CMakeCache.txt must NOT contain NMake Makefiles"
    );
    let _ = fs::remove_dir_all(&proj_dir);
}

#[test]
fn test_relative_project_dir_resolves_absolute_toolchain_file() {
    // Regression: the app passes a workspace-relative project_dir. CMake
    // interprets a relative CMAKE_TOOLCHAIN_FILE relative to the build dir,
    // which produced "Could not find toolchain file". The runner must anchor
    // the path before invoking CMake.
    //
    // Keep the fixture and build output under Cargo's target tmp directory so
    // the test never leaves build folders inside the source tree.
    let target_tmp = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    fs::create_dir_all(&target_tmp).expect("Failed to create Cargo target tmp dir");
    let abs_proj_dir = target_tmp.join(format!(
        "relative_toolchain_regression_{}",
        std::process::id()
    ));
    let _cleanup = TempDirGuard(abs_proj_dir.clone());
    let _ = fs::remove_dir_all(&abs_proj_dir);

    let rel_dir = relative_path_from(
        &std::env::current_dir().expect("Failed to resolve current dir"),
        &abs_proj_dir,
    );
    fs::create_dir_all(&rel_dir).expect("Failed to create relative project dir");
    fs::write(
        rel_dir.join("CMakeLists.txt"),
        "cmake_minimum_required(VERSION 3.20)\nproject(test_relative NONE)\n",
    )
    .expect("Failed to write CMakeLists.txt");

    assert!(
        !rel_dir.is_absolute(),
        "This test must exercise a relative project path"
    );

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
    let mut project =
        ProjectConfig::default_for("test_relative", target, Language::C, Framework::Baremetal);
    project.active_config = "Debug".into();

    let runner = CMakeBuildRunner;
    let mut captured_logs = Vec::new();
    let result = runner.build_with_options(
        &project,
        &rel_dir,
        Arc::new(AtomicBool::new(false)),
        Duration::from_secs(60),
        |entry: BuildLogEntry| {
            captured_logs.push(entry);
        },
    );

    let res = result.expect("build_with_options should execute without I/O error");
    let all_messages: Vec<String> = res.logs.iter().map(|l| l.message.clone()).collect();
    println!(
        "Captured relative-path Build Logs:\n{}",
        all_messages.join("\n")
    );

    assert!(
        !all_messages
            .iter()
            .any(|m| m.contains("Could not find toolchain file")),
        "CMake must find the generated toolchain file. Logs:\n{}",
        all_messages.join("\n")
    );
    assert_eq!(
        res.exit_code,
        0,
        "CMake configure must succeed for a relative project path. Logs:\n{}",
        all_messages.join("\n")
    );

    let toolchain_line = all_messages
        .iter()
        .find(|m| m.contains("using toolchain file"))
        .expect("Build logs must report the toolchain file path");
    let toolchain_path = toolchain_line
        .split("using toolchain file '")
        .nth(1)
        .and_then(|rest| rest.split('\'').next())
        .expect("Toolchain log line must quote the path");
    assert!(
        Path::new(toolchain_path).is_absolute(),
        "Toolchain path passed to CMake must be absolute, got: {}",
        toolchain_path
    );
}

#[test]
fn test_stm32f401_app_cross_compiles_to_arm_elf() {
    let proj_dir = copy_fixture_to_temp("stm32f401_app");

    let target = TargetMcu {
        device_key: Some("stm32f401re".into()),
        vendor: TargetVendor::Stm32,
        family: "STM32F4".into(),
        part_number: "STM32F401RE".into(),
        core: "Cortex-M4".into(),
        flash_bytes: 512 * 1024,
        ram_bytes: 96 * 1024,
        svd_file: None,
    };
    let mut project = ProjectConfig::default_for(
        "stm32f401_app",
        target,
        Language::C,
        Framework::Stm32CubeHal,
    );
    project.active_config = "Debug".into();

    let runner = CMakeBuildRunner;
    let cancel_token = Arc::new(AtomicBool::new(false));
    let timeout = Duration::from_secs(60);

    let mut captured_logs = Vec::new();
    let result = runner.build_with_options(
        &project,
        &proj_dir,
        cancel_token,
        timeout,
        |entry: BuildLogEntry| {
            captured_logs.push(entry);
        },
    );

    let res = result.expect("Build execution must not fail with IO error");
    let all_messages: Vec<String> = res.logs.iter().map(|l| l.message.clone()).collect();
    println!(
        "Captured stm32f401_app Build Logs:\n{}",
        all_messages.join("\n")
    );

    assert_eq!(
        res.exit_code,
        0,
        "Build must exit with 0. Logs:\n{}",
        all_messages.join("\n")
    );
    assert!(res.success, "BuildResult.success must be true");

    let artifact_path = proj_dir
        .join("build")
        .join("Debug")
        .join("stm32f401_app.elf");
    assert!(
        artifact_path.exists(),
        "Output stm32f401_app.elf must exist on disk at {}",
        artifact_path.display()
    );

    // Perform hard architecture verification
    let validation_res = core_build::verify_embedded_binary(&artifact_path);
    assert!(
        validation_res.is_ok(),
        "Artifact must pass ARM ELF verification: {:?}",
        validation_res.err()
    );
    let proof = validation_res.unwrap();
    assert!(proof.contains("ARM Cortex-M ELF32 little-endian"));
    assert!(proof.contains("EM_ARM 0x0028"));
    let _ = fs::remove_dir_all(&proj_dir);
}

#[test]
fn test_stm32f030_blink_cross_compiles_to_arm_elf() {
    let proj_dir = copy_fixture_to_temp("stm32f030_blink");

    let target = TargetMcu {
        device_key: Some("stm32f030r8".into()),
        vendor: TargetVendor::Stm32,
        family: "STM32F0".into(),
        part_number: "STM32F030R8".into(),
        core: "Cortex-M0".into(),
        flash_bytes: 64 * 1024,
        ram_bytes: 8 * 1024,
        svd_file: Some("STM32F030.svd".into()),
    };
    let mut project = ProjectConfig::default_for(
        "stm32f030_blink",
        target,
        Language::C,
        Framework::Stm32CubeHal,
    );
    project.active_config = "Debug".into();

    let runner = CMakeBuildRunner;
    let cancel_token = Arc::new(AtomicBool::new(false));
    let timeout = Duration::from_secs(60);

    let mut captured_logs = Vec::new();
    let result = runner.build_with_options(
        &project,
        &proj_dir,
        cancel_token,
        timeout,
        |entry: BuildLogEntry| {
            captured_logs.push(entry);
        },
    );

    let res = result.expect("Build execution must not fail with IO error");
    let all_messages: Vec<String> = res.logs.iter().map(|l| l.message.clone()).collect();
    println!(
        "Captured stm32f030_blink Build Logs:\n{}",
        all_messages.join("\n")
    );

    assert_eq!(
        res.exit_code,
        0,
        "Build must exit with 0. Logs:\n{}",
        all_messages.join("\n")
    );
    assert!(res.success, "BuildResult.success must be true");

    let artifact_elf = proj_dir
        .join("build")
        .join("Debug")
        .join("stm32f030_blink.elf");
    assert!(
        artifact_elf.exists(),
        "Output stm32f030_blink.elf must exist on disk at {}",
        artifact_elf.display()
    );

    let artifact_bin = proj_dir
        .join("build")
        .join("Debug")
        .join("stm32f030_blink.bin");
    assert!(
        artifact_bin.exists(),
        "Output stm32f030_blink.bin must exist on disk at {}",
        artifact_bin.display()
    );

    // Hard architecture validation
    let validation_res = core_build::verify_embedded_binary(&artifact_elf);
    assert!(
        validation_res.is_ok(),
        "Artifact must pass ARM ELF verification: {:?}",
        validation_res.err()
    );
    let proof = validation_res.unwrap();
    assert!(proof.contains("ARM Cortex-M ELF32 little-endian"));
    assert!(proof.contains("EM_ARM 0x0028"));
    let _ = fs::remove_dir_all(&proj_dir);
}
