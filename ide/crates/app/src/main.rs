#![allow(
    clippy::upper_case_acronyms,
    clippy::not_unsafe_ptr_arg_deref,
    clippy::too_many_arguments,
    clippy::redundant_pattern_matching,
    clippy::collapsible_if,
    clippy::if_same_then_else,
    clippy::manual_is_multiple_of,
    clippy::manual_range_contains,
    clippy::manual_pattern_char_comparison,
    clippy::needless_return,
    clippy::io_other_error,
    clippy::doc_lazy_continuation,
    clippy::needless_range_loop,
    clippy::match_like_matches_macro,
    clippy::chunks_exact_to_as_chunks,
    clippy::derivable_impls,
    clippy::unnecessary_map_or,
    clippy::useless_format,
    clippy::vec_init_then_push
)]

mod app;
pub mod dock;
pub mod glass;
pub mod keyboard;
pub mod license;
pub mod theme;
mod views;

use app::EmbeddedIdeApp;
use eframe::NativeOptions;
use std::path::{Path, PathBuf};

fn resolve_workspace_dir() -> PathBuf {
    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(exe_dir) = exe_path.parent() {
            if exe_dir.ends_with("release") || exe_dir.ends_with("debug") {
                if let Some(target_dir) = exe_dir.parent() {
                    if let Some(ws_root) = target_dir.parent() {
                        return ws_root.to_path_buf();
                    }
                }
            }
            return exe_dir.to_path_buf();
        }
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

fn get_lock_file_path() -> PathBuf {
    if let Ok(base) = std::env::var("LOCALAPPDATA") {
        let p = PathBuf::from(base).join("EmbeddedStudio");
        if std::fs::create_dir_all(&p).is_ok() {
            return p.join("embedded-studio.lock");
        }
    }
    let tmp = std::env::temp_dir().join("EmbeddedStudio");
    let _ = std::fs::create_dir_all(&tmp);
    tmp.join("embedded-studio.lock")
}

#[derive(serde::Serialize, serde::Deserialize, Debug, Clone, PartialEq)]
pub struct InstanceLock {
    pub pid: u32,
    pub hwnd: isize,
    pub start_time: String,
    #[serde(default)]
    pub creation_time: u64,
    #[serde(default)]
    pub exe_path: Option<String>,
}

#[cfg(windows)]
pub mod platform {
    type HANDLE = *mut std::ffi::c_void;
    type HWND = *mut std::ffi::c_void;
    type BOOL = i32;
    type DWORD = u32;

    #[repr(C)]
    #[derive(Default, Copy, Clone)]
    struct FILETIME {
        dw_low_date_time: DWORD,
        dw_high_date_time: DWORD,
    }

    const PROCESS_QUERY_LIMITED_INFORMATION: DWORD = 0x1000;
    const STILL_ACTIVE: DWORD = 259;
    const SW_RESTORE: i32 = 9;

    extern "system" {
        fn OpenProcess(dwDesiredAccess: DWORD, bInheritHandle: BOOL, dwProcessId: DWORD) -> HANDLE;
        fn GetCurrentProcess() -> HANDLE;
        fn GetExitCodeProcess(hProcess: HANDLE, lpExitCode: *mut DWORD) -> BOOL;
        fn GetProcessTimes(
            hProcess: HANDLE,
            lpCreationTime: *mut FILETIME,
            lpExitTime: *mut FILETIME,
            lpKernelTime: *mut FILETIME,
            lpUserTime: *mut FILETIME,
        ) -> BOOL;
        fn QueryFullProcessImageNameW(
            hProcess: HANDLE,
            dwFlags: DWORD,
            lpExeName: *mut u16,
            lpdwSize: *mut DWORD,
        ) -> BOOL;
        fn CloseHandle(hObject: HANDLE) -> BOOL;
        fn SetForegroundWindow(hWnd: HWND) -> BOOL;
        fn ShowWindow(hWnd: HWND, nCmdShow: i32) -> BOOL;
    }

    pub fn get_process_creation_time(handle: HANDLE) -> u64 {
        unsafe {
            let mut creation = FILETIME::default();
            let mut exit = FILETIME::default();
            let mut kernel = FILETIME::default();
            let mut user = FILETIME::default();
            if GetProcessTimes(handle, &mut creation, &mut exit, &mut kernel, &mut user) != 0 {
                ((creation.dw_high_date_time as u64) << 32) | (creation.dw_low_date_time as u64)
            } else {
                0
            }
        }
    }

    pub fn get_current_process_creation_time() -> u64 {
        unsafe {
            let cur = GetCurrentProcess();
            get_process_creation_time(cur)
        }
    }

    pub fn get_process_image_path(handle: HANDLE) -> Option<String> {
        unsafe {
            let mut buf = [0u16; 1024];
            let mut size: DWORD = buf.len() as DWORD;
            if QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut size) != 0 && size > 0 {
                Some(String::from_utf16_lossy(&buf[..size as usize]))
            } else {
                None
            }
        }
    }

    pub fn is_instance_alive(
        pid: u32,
        expected_creation_time: u64,
        expected_exe: Option<&str>,
    ) -> bool {
        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if handle.is_null() {
                return false;
            }
            let mut exit_code: DWORD = 0;
            let ok = GetExitCodeProcess(handle, &mut exit_code);
            if ok == 0 || exit_code != STILL_ACTIVE {
                CloseHandle(handle);
                return false;
            }

            // Verify creation time to guard against PID reuse
            if expected_creation_time > 0 {
                let actual_creation = get_process_creation_time(handle);
                if actual_creation != 0 && actual_creation != expected_creation_time {
                    CloseHandle(handle);
                    return false; // PID was recycled!
                }
            }

            // Verify exe name if provided
            if let Some(expected) = expected_exe {
                if let Some(actual_path) = get_process_image_path(handle) {
                    let exp_filename = std::path::Path::new(expected).file_name();
                    let act_filename = std::path::Path::new(&actual_path).file_name();
                    if exp_filename.is_some()
                        && act_filename.is_some()
                        && exp_filename != act_filename
                    {
                        CloseHandle(handle);
                        return false; // Different executable running with this PID!
                    }
                }
            }

            CloseHandle(handle);
            true
        }
    }

    pub fn focus_window(hwnd_val: isize) -> bool {
        if hwnd_val == 0 {
            return false;
        }
        unsafe {
            let hwnd = hwnd_val as HWND;
            ShowWindow(hwnd, SW_RESTORE);
            SetForegroundWindow(hwnd) != 0
        }
    }
}

#[cfg(not(windows))]
pub mod platform {
    pub fn get_current_process_creation_time() -> u64 {
        0
    }
    pub fn is_instance_alive(_pid: u32, _creation: u64, _exe: Option<&str>) -> bool {
        false
    }
    pub fn focus_window(_hwnd: isize) -> bool {
        false
    }
}

pub fn check_and_acquire_lock<F>(
    lock_path: &Path,
    is_alive_fn: F,
    my_pid: u32,
    my_creation_time: u64,
    my_exe_path: Option<String>,
) -> Result<Option<u32>, std::io::Error>
where
    F: Fn(u32, u64, Option<&str>) -> bool,
{
    if lock_path.exists() {
        let is_valid_running_instance = match std::fs::read_to_string(lock_path) {
            Ok(content) if !content.trim().is_empty() => {
                match serde_json::from_str::<InstanceLock>(&content) {
                    Ok(lock) => {
                        if lock.pid != my_pid
                            && is_alive_fn(lock.pid, lock.creation_time, lock.exe_path.as_deref())
                        {
                            platform::focus_window(lock.hwnd);
                            return Ok(Some(lock.pid));
                        } else {
                            // Lock is stale, recycled PID, or belongs to self
                            false
                        }
                    }
                    Err(e) => {
                        eprintln!(
                            "[WARN] Single-instance lock file corrupted ({}). Overwriting.",
                            e
                        );
                        false
                    }
                }
            }
            Ok(_) => {
                eprintln!("[WARN] Single-instance lock file is empty. Overwriting.");
                false
            }
            Err(e) => {
                eprintln!("[WARN] Failed to read lock file ({}). Overwriting.", e);
                false
            }
        };

        if !is_valid_running_instance {
            let _ = std::fs::remove_file(lock_path);
        }
    }

    if let Some(parent) = lock_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    let my_lock = InstanceLock {
        pid: my_pid,
        hwnd: 0,
        start_time: core_transport::session_log::current_iso_timestamp(),
        creation_time: my_creation_time,
        exe_path: my_exe_path,
    };
    let json = serde_json::to_string(&my_lock)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
    std::fs::write(lock_path, json)?;

    Ok(None)
}

fn acquire_instance_lock(lock_path: &Path) -> Result<Option<u32>, std::io::Error> {
    let my_pid = std::process::id();
    let my_creation = platform::get_current_process_creation_time();
    let my_exe = std::env::current_exe()
        .ok()
        .map(|p| p.to_string_lossy().to_string());
    check_and_acquire_lock(
        lock_path,
        platform::is_instance_alive,
        my_pid,
        my_creation,
        my_exe,
    )
}

struct LockGuard(PathBuf);
impl Drop for LockGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn main() {
    let ws_root = resolve_workspace_dir();
    let lock_path = get_lock_file_path();

    let _ = std::fs::write(ws_root.join("ide_started.log"), "main entered\n");
    std::panic::set_hook(Box::new({
        let ws = ws_root.clone();
        let lp = lock_path.clone();
        move |info| {
            let msg = format!("PANIC: {}\n", info);
            eprintln!("{}", msg);
            let _ = std::fs::write(ws.join("ide_crash.log"), &msg);
            let _ = std::fs::remove_file(&lp);
            core_transport::log_hardware_event("APPLICATION", "CRASH", &msg);
        }
    }));

    tracing_subscriber::fmt::init();

    let args: Vec<String> = std::env::args().collect();
    let mut screenshot_path = None;
    let mut show_wizard = false;
    let mut show_workspace_picker = false;
    let mut simulation_mode_arg = false;
    let mut keyboard_scheme_arg = None;
    let mut show_license = false;
    let mut show_about = false;
    let mut perspective_arg = None;
    let mut theme_arg = None;
    let mut density_arg = None;
    let mut wizard_step_arg = None;
    let mut wizard_family_arg = None;
    let mut wizard_part_arg = None;
    let mut wizard_framework_arg = None;
    let mut wizard_focus_arg = None;
    let mut show_density_menu = false;
    let mut reduce_transparency_arg = None;
    let mut intensity_arg = None;
    let mut sim_part_arg: Option<String> = None;
    let mut sim_tab_arg: Option<String> = None;
    let mut sim_clock_conflict_arg = false;
    let mut sim_pin_conflict_arg = false;
    let mut sim_select_r1_arg = false;
    let mut sim_edit_r1_val_arg: Option<String> = None;
    let mut sim_show_validation_arg = false;
    let mut sim_speed_arg: Option<f32> = None;
    let mut sim_select_wire_arg: Option<usize> = None;
    let mut sim_assign_pins_arg = false;
    let mut sim_collapse_scope_arg = false;
    let mut sim_marquee_demo_arg = false;
    let mut sim_marquee_delete_demo_arg = false;
    let mut pcb_mode_arg = false;
    let mut pcb_tab_arg: Option<String> = None;
    let mut pcb_drc_arg = false;
    let mut pcb_drc_violation_arg = false;
    let mut pcb_export_arg = false;
    let mut pcb_stackup_arg = false;
    let mut pcb_3d_arg = false;
    let mut pcb_variant_arg: Option<String> = None;
    let mut sim_single_mcu_arg = false;
    let mut sim_multi_comp_arg = false;
    let mut pcb_multi_comp_arg = false;
    let mut width = 1100.0_f32;
    let mut height = 680.0_f32;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--screenshot" if i + 1 < args.len() => {
                screenshot_path = Some(args[i + 1].clone());
                i += 1;
            }
            "--wizard" | "--first-run" => {
                show_wizard = true;
            }
            "--workspace-picker" | "--picker" => {
                show_workspace_picker = true;
            }
            "--simulation" | "--sim" => {
                simulation_mode_arg = true;
            }
            "--pcb" | "--pcb-mode" => {
                pcb_mode_arg = true;
            }
            "--pcb-tab" if i + 1 < args.len() => {
                pcb_tab_arg = Some(args[i + 1].clone());
                pcb_mode_arg = true;
                i += 1;
            }
            "--pcb-drc" => {
                pcb_drc_arg = true;
                pcb_mode_arg = true;
            }
            "--pcb-drc-violation" => {
                pcb_drc_violation_arg = true;
                pcb_mode_arg = true;
            }
            "--pcb-export" => {
                pcb_export_arg = true;
                pcb_mode_arg = true;
            }
            "--pcb-stackup" => {
                pcb_stackup_arg = true;
                pcb_mode_arg = true;
            }
            "--pcb-3d" | "--pcb-3d-view" => {
                pcb_3d_arg = true;
                pcb_mode_arg = true;
            }
            "--pcb-variant" if i + 1 < args.len() => {
                pcb_variant_arg = Some(args[i + 1].clone());
                pcb_mode_arg = true;
                i += 1;
            }
            "--keyboard-scheme" if i + 1 < args.len() => {
                keyboard_scheme_arg = match args[i + 1].to_lowercase().as_str() {
                    "kicad" => Some(keyboard::KeyboardScheme::KiCad),
                    _ => Some(keyboard::KeyboardScheme::Default),
                };
                i += 1;
            }
            "--wizard-step" if i + 1 < args.len() => {
                if let Ok(s) = args[i + 1].parse::<u32>() {
                    wizard_step_arg = Some(s);
                }
                i += 1;
            }
            "--wizard-family" if i + 1 < args.len() => {
                wizard_family_arg = Some(args[i + 1].clone());
                i += 1;
            }
            "--wizard-part" if i + 1 < args.len() => {
                wizard_part_arg = Some(args[i + 1].clone());
                i += 1;
            }
            "--wizard-framework" if i + 1 < args.len() => {
                wizard_framework_arg = Some(args[i + 1].clone());
                i += 1;
            }
            "--wizard-focus" if i + 1 < args.len() => {
                wizard_focus_arg = Some(args[i + 1].clone());
                i += 1;
            }
            "--density" if i + 1 < args.len() => {
                density_arg = match args[i + 1].to_lowercase().as_str() {
                    "comfortable" => Some(theme::UiDensity::Comfortable),
                    _ => Some(theme::UiDensity::Compact),
                };
                i += 1;
            }
            "--density-menu" => {
                show_density_menu = true;
            }
            "--license" => {
                show_license = true;
            }
            "--about" => {
                show_about = true;
            }
            "--theme" if i + 1 < args.len() => {
                theme_arg = match args[i + 1].to_lowercase().as_str() {
                    "matte_black" | "matte" | "black" => Some(theme::ThemeMode::MatteBlack),
                    _ => Some(theme::ThemeMode::Glass),
                };
                i += 1;
            }
            "--reduce-transparency" => {
                reduce_transparency_arg = Some(true);
            }
            "--intensity" if i + 1 < args.len() => {
                if let Ok(val) = args[i + 1].parse::<f32>() {
                    intensity_arg = Some(val);
                }
                i += 1;
            }
            "--perspective" if i + 1 < args.len() => {
                perspective_arg = match args[i + 1].to_lowercase().as_str() {
                    "debug" => Some(app::Perspective::Debug),
                    "config" | "deviceconfig" => Some(app::Perspective::DeviceConfig),
                    "monitor" => Some(app::Perspective::Monitor),
                    "re" | "reverseengineering" => Some(app::Perspective::ReverseEngineering),
                    _ => Some(app::Perspective::Develop),
                };
                i += 1;
            }
            "--width" if i + 1 < args.len() => {
                if let Ok(w) = args[i + 1].parse::<f32>() {
                    width = w;
                }
                i += 1;
            }
            "--height" if i + 1 < args.len() => {
                if let Ok(h) = args[i + 1].parse::<f32>() {
                    height = h;
                }
                i += 1;
            }
            "--sim-part" if i + 1 < args.len() => {
                sim_part_arg = Some(args[i + 1].clone());
                i += 1;
            }
            "--sim-tab" if i + 1 < args.len() => {
                sim_tab_arg = Some(args[i + 1].clone());
                i += 1;
            }
            "--sim-clock-conflict" => {
                sim_clock_conflict_arg = true;
            }
            "--sim-pin-conflict" => {
                sim_pin_conflict_arg = true;
            }
            "--sim-select-r1" => {
                sim_select_r1_arg = true;
            }
            "--sim-edit-r1" if i + 1 < args.len() => {
                sim_edit_r1_val_arg = Some(args[i + 1].clone());
                sim_select_r1_arg = true;
                i += 1;
            }
            "--sim-show-validation" => {
                sim_show_validation_arg = true;
            }
            "--sim-speed" if i + 1 < args.len() => {
                if let Ok(spd) = args[i + 1].parse::<f32>() {
                    sim_speed_arg = Some(spd);
                }
                i += 1;
            }
            "--sim-select-wire" if i + 1 < args.len() => {
                if let Ok(wid) = args[i + 1].parse::<usize>() {
                    sim_select_wire_arg = Some(wid);
                }
                i += 1;
            }
            "--sim-assign-pins" => {
                sim_assign_pins_arg = true;
            }
            "--sim-collapse-scope" => {
                sim_collapse_scope_arg = true;
            }
            "--sim-marquee-demo" => {
                sim_marquee_demo_arg = true;
            }
            "--sim-marquee-delete-demo" => {
                sim_marquee_delete_demo_arg = true;
            }
            "--sim-single-mcu" => {
                sim_single_mcu_arg = true;
                simulation_mode_arg = true;
            }
            "--sim-multi-comp" => {
                sim_multi_comp_arg = true;
                simulation_mode_arg = true;
            }
            "--pcb-multi-comp" => {
                pcb_multi_comp_arg = true;
                pcb_mode_arg = true;
            }
            _ => {}
        }
        i += 1;
    }

    // Single-instance check (bypassed in automated screenshot mode)
    if screenshot_path.is_none() {
        if let Ok(Some(existing_pid)) = acquire_instance_lock(&lock_path) {
            println!(
                "[INFO] Embedded Studio is already running (PID: {}). Focused existing window.",
                existing_pid
            );
            return;
        }
    }

    let _lock_guard = LockGuard(lock_path);

    let native_options = NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Embedded Studio - Workbench")
            .with_app_id("embedded-studio")
            .with_inner_size([width, height])
            .with_min_inner_size([1100.0, 680.0])
            .with_active(true)
            .with_visible(true),
        ..Default::default()
    };

    let shot_req = screenshot_path.clone();
    let ws_for_runner = ws_root.clone();

    let res = eframe::run_native(
        "Embedded Studio - Workbench",
        native_options,
        Box::new(move |cc| {
            let _ = std::fs::write(
                ws_for_runner.join("ide_run.log"),
                "Creator callback invoked\n",
            );
            let mut cfg = theme::Theme::config();
            if let Some(m) = theme_arg {
                cfg.mode = m;
            }
            if let Some(d) = density_arg {
                cfg.density = d;
            }
            if let Some(rt) = reduce_transparency_arg {
                cfg.reduce_transparency = rt;
            }
            if let Some(it) = intensity_arg {
                cfg.glass_intensity = it;
            }
            theme::Theme::set_config(cfg);
            theme::Theme::apply(&cc.egui_ctx);

            let mut app = EmbeddedIdeApp {
                screenshot_request: shot_req,
                show_first_run_wizard: show_wizard,
                show_workspace_picker,
                show_license_viewer: show_license,
                show_about_dialog: show_about,
                wizard_focus_target: wizard_focus_arg,
                show_density_menu_preview: show_density_menu,
                ..Default::default()
            };
            if simulation_mode_arg {
                app.active_workspace_mode = core_project::WorkspaceMode::Simulation;
            }
            if let Some(ks) = keyboard_scheme_arg {
                app.keyboard_scheme = ks;
            }
            if let Some(fam) = wizard_family_arg {
                app.first_run_wizard_state.selected_family = fam.clone();
                if fam.contains("ESP32") {
                    app.first_run_wizard_state.selected_mcu_part = "ESP32-WROOM-32".into();
                    app.first_run_wizard_state.selected_framework =
                        core_framework::FrameworkKind::EspIdf;
                    app.first_run_wizard_state.vendor_filter =
                        Some(core_project::TargetVendor::Espressif);
                } else if fam.contains("STM32F0") {
                    app.first_run_wizard_state.selected_mcu_part = "STM32F030R8".into();
                    app.first_run_wizard_state.selected_framework =
                        core_framework::FrameworkKind::Stm32CubeHal;
                    app.first_run_wizard_state.vendor_filter =
                        Some(core_project::TargetVendor::Stm32);
                } else {
                    app.first_run_wizard_state.selected_mcu_part = "STM32F401RE".into();
                    app.first_run_wizard_state.selected_framework =
                        core_framework::FrameworkKind::Stm32CubeHal;
                    app.first_run_wizard_state.vendor_filter =
                        Some(core_project::TargetVendor::Stm32);
                }
            }
            if let Some(part) = wizard_part_arg {
                app.first_run_wizard_state.selected_mcu_part = part;
            }
            if let Some(fw_str) = wizard_framework_arg {
                match fw_str.as_str() {
                    "Stm32CubeHal" => {
                        app.first_run_wizard_state.selected_framework =
                            core_framework::FrameworkKind::Stm32CubeHal
                    }
                    "Stm32CubeLl" => {
                        app.first_run_wizard_state.selected_framework =
                            core_framework::FrameworkKind::Stm32CubeLl
                    }
                    "BareMetalCmsis" => {
                        app.first_run_wizard_state.selected_framework =
                            core_framework::FrameworkKind::BareMetalCmsis
                    }
                    "Arduino" => {
                        app.first_run_wizard_state.selected_framework =
                            core_framework::FrameworkKind::Arduino
                    }
                    "RustEmbassy" => {
                        app.first_run_wizard_state.selected_framework =
                            core_framework::FrameworkKind::RustEmbassy
                    }
                    "Zephyr" => {
                        app.first_run_wizard_state.selected_framework =
                            core_framework::FrameworkKind::Zephyr
                    }
                    "FreeRtosStandalone" => {
                        app.first_run_wizard_state.selected_framework =
                            core_framework::FrameworkKind::FreeRtosStandalone
                    }
                    "MicroPython" => {
                        app.first_run_wizard_state.selected_framework =
                            core_framework::FrameworkKind::MicroPython
                    }
                    "EspIdf" => {
                        app.first_run_wizard_state.selected_framework =
                            core_framework::FrameworkKind::EspIdf
                    }
                    _ => {}
                }
            }
            if let Some(s) = wizard_step_arg {
                match s {
                    2 => {
                        app.first_run_wizard_state.current_step =
                            views::first_run_wizard::WizardStep::Step2Framework
                    }
                    3 => {
                        app.first_run_wizard_state.current_step =
                            views::first_run_wizard::WizardStep::Step3Options
                    }
                    _ => {
                        app.first_run_wizard_state.current_step =
                            views::first_run_wizard::WizardStep::Step1Target
                    }
                }
            }
            if show_license {
                app.is_license_accepted = false;
            } else if app.screenshot_request.is_some() {
                app.is_license_accepted = true;
                app.initialize_workbench_subsystems();
            }
            if let Some(p) = perspective_arg {
                app.active_perspective = p;
            }

            if let Some(ref part) = sim_part_arg {
                if let Some(mcu_comp) = app
                    .simulation_view_state
                    .schematic
                    .components
                    .iter_mut()
                    .find(|c| c.kind == core_simulation::ComponentKind::Microcontroller)
                {
                    mcu_comp.props.value_str = part.clone();
                    if let Some(ref mut mcu) = mcu_comp.props.mcu_config {
                        mcu.part_number = part.clone();
                        mcu.family_name = if part.contains("ESP32") {
                            "ESP32".into()
                        } else {
                            "STM32F4".into()
                        };
                    }
                }
            }
            if let Some(ref tab_str) = sim_tab_arg {
                if let Some(mcu_comp) = app
                    .simulation_view_state
                    .schematic
                    .components
                    .iter_mut()
                    .find(|c| c.kind == core_simulation::ComponentKind::Microcontroller)
                {
                    if let Some(ref mut mcu) = mcu_comp.props.mcu_config {
                        mcu.active_tab = match tab_str.to_lowercase().as_str() {
                            "clock" => core_simulation::McuConfigTab::Clock,
                            "peripherals" | "periph" => core_simulation::McuConfigTab::Peripherals,
                            _ => core_simulation::McuConfigTab::Pins,
                        };
                    }
                }
            }
            if sim_clock_conflict_arg {
                if let Some(mcu_comp) = app
                    .simulation_view_state
                    .schematic
                    .components
                    .iter_mut()
                    .find(|c| c.kind == core_simulation::ComponentKind::Microcontroller)
                {
                    if let Some(ref mut mcu) = mcu_comp.props.mcu_config {
                        mcu.clock_source_is_hse = false;
                        mcu.pll_m = 1;
                        mcu.pll_n = 8;
                        mcu.pll_p = 1;
                        mcu.ahb_prescaler = 1;
                        mcu.apb1_prescaler = 4;
                        mcu.apb2_prescaler = 1;
                        mcu.active_tab = core_simulation::McuConfigTab::Clock;
                    }
                }
            }
            if sim_pin_conflict_arg {
                if let Some(mcu_comp) = app
                    .simulation_view_state
                    .schematic
                    .components
                    .iter_mut()
                    .find(|c| c.kind == core_simulation::ComponentKind::Microcontroller)
                {
                    if let Some(ref mut mcu) = mcu_comp.props.mcu_config {
                        mcu.pin_assignments.insert("PA2".into(), "USART2_TX".into());
                        let pins = app
                            .simulation_view_state
                            .registry
                            .get_pins(&mcu.family_name, &mcu.part_number);
                        if let Err(e) = core_device_db::validate_pin_assignment(
                            &pins,
                            &mcu.pin_assignments,
                            "PD5",
                            "USART2_TX",
                        ) {
                            mcu.conflict_message = Some(e);
                        }
                        mcu.active_tab = core_simulation::McuConfigTab::Pins;
                    }
                }
            }
            if sim_select_r1_arg {
                if let Some(r1_comp) = app
                    .simulation_view_state
                    .schematic
                    .components
                    .iter_mut()
                    .find(|c| c.ref_des == "R1")
                {
                    app.simulation_view_state.selected_component_id = Some(r1_comp.id);
                    if let Some(ref val) = sim_edit_r1_val_arg {
                        r1_comp.props.value_str = val.clone();
                    }
                }
            }
            if sim_show_validation_arg {
                app.simulation_view_state.validation_results =
                    core_simulation::CircuitValidator::run_all()
                        .into_iter()
                        .filter_map(|r| r.ok())
                        .collect();
                app.simulation_view_state.show_validation_modal = true;
            }
            if let Some(spd) = sim_speed_arg {
                app.simulation_view_state.animation_speed = spd;
            }
            if let Some(wid) = sim_select_wire_arg {
                app.simulation_view_state.selected_wire_id = Some(wid);
                app.simulation_view_state.selected_wire_ids.clear();
                app.simulation_view_state.selected_wire_ids.insert(wid);
                app.simulation_view_state.selected_component_id = None;
                app.simulation_view_state.selected_component_ids.clear();
            }
            if sim_assign_pins_arg {
                if let Some(mcu_comp) = app
                    .simulation_view_state
                    .schematic
                    .components
                    .iter_mut()
                    .find(|c| c.kind == core_simulation::ComponentKind::Microcontroller)
                {
                    if let Some(ref mut mcu) = mcu_comp.props.mcu_config {
                        mcu.pin_assignments.insert("PA2".into(), "USART2_TX".into());
                        mcu.pin_assignments.insert("PA3".into(), "USART2_RX".into());
                        mcu.pin_assignments.insert("PA5".into(), "TIM2_CH1".into());
                        mcu.pin_assignments.insert("PA6".into(), "SPI1_MISO".into());
                    }
                }
            }
            if sim_collapse_scope_arg {
                app.simulation_view_state.show_scope_panel = false;
            }
            if sim_marquee_demo_arg {
                let r1_id = app
                    .simulation_view_state
                    .schematic
                    .components
                    .iter()
                    .find(|c| c.ref_des == "R1")
                    .map(|c| c.id);
                let ip1_id = app
                    .simulation_view_state
                    .schematic
                    .components
                    .iter()
                    .find(|c| c.ref_des == "IP1")
                    .map(|c| c.id);
                app.simulation_view_state.selected_component_ids.clear();
                app.simulation_view_state.selected_wire_ids.clear();
                if let Some(r1) = r1_id {
                    app.simulation_view_state.selected_component_ids.insert(r1);
                }
                if let Some(ip1) = ip1_id {
                    app.simulation_view_state.selected_component_ids.insert(ip1);
                }
                if let Some(w) = app.simulation_view_state.schematic.wires.get(1) {
                    app.simulation_view_state.selected_wire_ids.insert(w.id);
                }
                app.simulation_view_state.selected_component_id = None;
                app.simulation_view_state.selected_wire_id = None;
            }
            if sim_marquee_delete_demo_arg {
                let r1_id = app
                    .simulation_view_state
                    .schematic
                    .components
                    .iter()
                    .find(|c| c.ref_des == "R1")
                    .map(|c| c.id);
                let ip1_id = app
                    .simulation_view_state
                    .schematic
                    .components
                    .iter()
                    .find(|c| c.ref_des == "IP1")
                    .map(|c| c.id);
                let mut comps = Vec::new();
                let mut wires = Vec::new();
                if let Some(r1) = r1_id {
                    comps.push(r1);
                }
                if let Some(ip1) = ip1_id {
                    comps.push(ip1);
                }
                if let Some(w) = app.simulation_view_state.schematic.wires.get(1) {
                    wires.push(w.id);
                }
                app.simulation_view_state
                    .schematic
                    .remove_selection(&comps, &wires);
                app.simulation_view_state.selected_component_ids.clear();
                app.simulation_view_state.selected_wire_ids.clear();
                app.simulation_view_state.selected_component_id = None;
                app.simulation_view_state.selected_wire_id = None;
                app.simulation_view_state.status_message =
                    Some("Deleted selected elements.".into());
            }

            if sim_single_mcu_arg {
                app.simulation_view_state
                    .schematic
                    .components
                    .retain(|c| c.kind == core_simulation::ComponentKind::Microcontroller);
                app.simulation_view_state.schematic.wires.clear();
                app.simulation_view_state.selected_component_id = app
                    .simulation_view_state
                    .schematic
                    .components
                    .first()
                    .map(|c| c.id);
                app.simulation_view_state.needs_auto_fit = true;
            }
            if sim_multi_comp_arg {
                app.simulation_view_state.schematic.components.clear();
                app.simulation_view_state.schematic.wires.clear();
                app.simulation_view_state.schematic.add_component(
                    core_simulation::ComponentKind::Microcontroller,
                    240.0,
                    200.0,
                );
                app.simulation_view_state.schematic.add_component(
                    core_simulation::ComponentKind::VoltageSource,
                    40.0,
                    80.0,
                );
                app.simulation_view_state.schematic.add_component(
                    core_simulation::ComponentKind::Resistor,
                    120.0,
                    80.0,
                );
                app.simulation_view_state.schematic.add_component(
                    core_simulation::ComponentKind::Capacitor,
                    120.0,
                    160.0,
                );
                app.simulation_view_state.schematic.add_component(
                    core_simulation::ComponentKind::Ground,
                    40.0,
                    240.0,
                );
                app.simulation_view_state.schematic.add_component(
                    core_simulation::ComponentKind::Diode,
                    400.0,
                    80.0,
                );
                app.simulation_view_state.schematic.add_component(
                    core_simulation::ComponentKind::Resistor,
                    480.0,
                    80.0,
                );
                app.simulation_view_state.schematic.add_component(
                    core_simulation::ComponentKind::OpAmp,
                    420.0,
                    220.0,
                );
                app.simulation_view_state.schematic.add_component(
                    core_simulation::ComponentKind::Diode,
                    520.0,
                    220.0,
                );
                app.simulation_view_state.schematic.add_component(
                    core_simulation::ComponentKind::VoltageRegulator,
                    120.0,
                    360.0,
                );
                app.simulation_view_state.schematic.add_component(
                    core_simulation::ComponentKind::Bjt,
                    260.0,
                    360.0,
                );
                app.simulation_view_state.schematic.add_component(
                    core_simulation::ComponentKind::CurrentProbe,
                    400.0,
                    360.0,
                );
                app.simulation_view_state.schematic.add_component(
                    core_simulation::ComponentKind::Ground,
                    520.0,
                    360.0,
                );
                app.simulation_view_state.needs_auto_fit = true;
            }
            if pcb_multi_comp_arg {
                app.pcb_view_state.needs_auto_fit = true;
            }

            if pcb_mode_arg {
                app.active_workspace_mode = core_project::WorkspaceMode::PcbDesign;
            }
            if let Some(ref tab_str) = pcb_tab_arg {
                app.pcb_view_state.left_panel_tab = match tab_str.to_lowercase().as_str() {
                    "projects" | "project" | "tree" => views::pcb_view::LeftPanelTab::Projects,
                    "footprints" | "footprintlib" => views::pcb_view::LeftPanelTab::FootprintLib,
                    "symbols" | "symbollib" => views::pcb_view::LeftPanelTab::SymbolLib,
                    "board" | "stats" => views::pcb_view::LeftPanelTab::BoardStats,
                    _ => views::pcb_view::LeftPanelTab::Projects,
                };
            }
            if let Some(ref var_name) = pcb_variant_arg {
                app.pcb_view_state.studio_project.active_variant = var_name.clone();
                app.pcb_view_state.bom_doc = Some(core_pcb::BomDocument::generate(
                    &app.pcb_view_state.studio_project,
                    &app.pcb_view_state.multi_sheet,
                ));
            }
            if pcb_stackup_arg {
                app.pcb_view_state.show_stackup_dialog = true;
            }
            if pcb_3d_arg {
                app.pcb_view_state.view_3d_mode = true;
            }
            if pcb_drc_violation_arg {
                // Intentionally route two traces closer than clearance (0.05 mm spacing vs 0.20 mm clearance)
                app.pcb_view_state.board.add_trace(
                    "Net_A",
                    core_pcb::PcbLayer::TopCopper,
                    core_pcb::Point2D::new(10.0, 20.0),
                    core_pcb::Point2D::new(30.0, 20.0),
                    0.25,
                );
                app.pcb_view_state.board.add_trace(
                    "Net_B",
                    core_pcb::PcbLayer::TopCopper,
                    core_pcb::Point2D::new(10.0, 20.30),
                    core_pcb::Point2D::new(30.0, 20.30),
                    0.25,
                );
                let status = core_pcb::KiCadCli::detect();
                app.pcb_view_state.kicad_status = status.clone();
                if let core_pcb::KiCadStatus::Available { binary_path, .. } = status {
                    if let Ok(cli) = core_pcb::KiCadCli::new(binary_path) {
                        let temp_dir = std::env::temp_dir().join("app_pcb_drc");
                        let _ = std::fs::create_dir_all(&temp_dir);
                        let pcb_path = temp_dir.join("board.kicad_pcb");
                        let rep_path = temp_dir.join("drc.json");
                        let _ = std::fs::write(
                            &pcb_path,
                            core_pcb::export_kicad_pcb(&app.pcb_view_state.board),
                        );
                        if let Ok(viols) = cli.run_drc(&pcb_path, &rep_path) {
                            app.pcb_view_state.drc_violations = viols;
                        }
                    }
                }
                app.pcb_view_state.drc_has_run = true;
                if !app.pcb_view_state.drc_violations.is_empty() {
                    app.pcb_view_state.selected_violation_idx = Some(0);
                }
            } else if pcb_drc_arg {
                let status = core_pcb::KiCadCli::detect();
                app.pcb_view_state.kicad_status = status.clone();
                if let core_pcb::KiCadStatus::Available { binary_path, .. } = status {
                    if let Ok(cli) = core_pcb::KiCadCli::new(binary_path) {
                        let temp_dir = std::env::temp_dir().join("app_pcb_drc");
                        let _ = std::fs::create_dir_all(&temp_dir);
                        let pcb_path = temp_dir.join("board.kicad_pcb");
                        let rep_path = temp_dir.join("drc.json");
                        let _ = std::fs::write(
                            &pcb_path,
                            core_pcb::export_kicad_pcb(&app.pcb_view_state.board),
                        );
                        if let Ok(viols) = cli.run_drc(&pcb_path, &rep_path) {
                            app.pcb_view_state.drc_violations = viols;
                        }
                    }
                }
                app.pcb_view_state.drc_has_run = true;
            }
            if pcb_export_arg {
                app.pcb_view_state.exported_gerber_files.clear();
                app.pcb_view_state.exported_file_paths.clear();
                let status = core_pcb::KiCadCli::detect();
                app.pcb_view_state.kicad_status = status.clone();
                if let core_pcb::KiCadStatus::Available { binary_path, .. } = status {
                    if let Ok(cli) = core_pcb::KiCadCli::new(binary_path) {
                        let temp_dir = std::env::temp_dir().join("app_pcb_export");
                        let _ = std::fs::create_dir_all(&temp_dir);
                        let pcb_path = temp_dir.join("board.kicad_pcb");
                        let _ = std::fs::write(
                            &pcb_path,
                            core_pcb::export_kicad_pcb(&app.pcb_view_state.board),
                        );
                        let g_dir = temp_dir.join("gerbers");
                        let d_dir = temp_dir.join("drill");
                        if let Ok(files) = cli.export_gerbers(&pcb_path, &g_dir) {
                            for f in files {
                                if let Ok(s) = std::fs::read_to_string(&f) {
                                    let name = f
                                        .file_name()
                                        .and_then(|n| n.to_str())
                                        .unwrap_or("layer.gbr");
                                    app.pcb_view_state
                                        .exported_gerber_files
                                        .insert(name.to_string(), s);
                                    app.pcb_view_state.exported_file_paths.push(f);
                                }
                            }
                        }
                        if let Ok(files) = cli.export_drill(&pcb_path, &d_dir) {
                            for f in files {
                                if let Ok(s) = std::fs::read_to_string(&f) {
                                    let name = f
                                        .file_name()
                                        .and_then(|n| n.to_str())
                                        .unwrap_or("board.drl");
                                    app.pcb_view_state
                                        .exported_gerber_files
                                        .insert(name.to_string(), s);
                                    app.pcb_view_state.exported_file_paths.push(f);
                                }
                            }
                        }
                    }
                }
                app.pcb_view_state.show_gerber_dialog = true;

                let (verified_layers, total_prims) =
                    views::pcb_view::PcbView::verify_exported_gerbers(
                        &app.pcb_view_state.exported_gerber_files,
                    );
                if verified_layers > 0 {
                    app.pcb_view_state.gerber_verify_success = true;
                    app.pcb_view_state.gerber_verify_message = Some(format!(
                        "✓ RS-274X Verification Passed: Parsed {} primitive(s) across {} KiCad Gerber layer(s)",
                        total_prims, verified_layers
                    ));
                }
            }

            Ok(Box::new(app))
        }),
    );

    let final_msg = format!("run_native returned: {:?}\n", res);
    let _ = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(ws_root.join("ide_run.log"))
        .map(|mut f| {
            use std::io::Write;
            let _ = write!(f, "{}", final_msg);
        });
}

#[cfg(test)]
mod instance_lock_tests {
    use super::*;

    #[test]
    fn test_lock_acquire_fresh() {
        let dir = std::env::temp_dir().join("embedded_ide_test_lock_fresh");
        let _ = std::fs::remove_dir_all(&dir);
        let lock_path = dir.join("embedded-ide.lock");

        let res = check_and_acquire_lock(
            &lock_path,
            |_pid, _creation, _exe| false,
            1234,
            99999,
            Some("C:\\path\\embedded-ide-app.exe".into()),
        );

        assert!(res.is_ok());
        assert_eq!(res.unwrap(), None);
        assert!(lock_path.exists());

        let content = std::fs::read_to_string(&lock_path).unwrap();
        let lock: InstanceLock = serde_json::from_str(&content).unwrap();
        assert_eq!(lock.pid, 1234);
        assert_eq!(lock.creation_time, 99999);
        assert_eq!(lock.exe_path, Some("C:\\path\\embedded-ide-app.exe".into()));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_lock_blocks_second_instance() {
        let dir = std::env::temp_dir().join("embedded_ide_test_lock_blocks");
        let _ = std::fs::remove_dir_all(&dir);
        let lock_path = dir.join("embedded-ide.lock");
        std::fs::create_dir_all(&dir).unwrap();

        let initial_lock = InstanceLock {
            pid: 5555,
            hwnd: 0,
            start_time: "2026-11-19T15:00:00Z".into(),
            creation_time: 1000,
            exe_path: Some("C:\\path\\embedded-ide-app.exe".into()),
        };
        std::fs::write(&lock_path, serde_json::to_string(&initial_lock).unwrap()).unwrap();

        // Second instance tries to acquire with a live mock process
        let res = check_and_acquire_lock(
            &lock_path,
            |pid, creation, _exe| pid == 5555 && creation == 1000,
            6666,
            2000,
            Some("C:\\path\\embedded-ide-app.exe".into()),
        );

        assert!(res.is_ok());
        assert_eq!(res.unwrap(), Some(5555)); // Blocked by PID 5555

        // Lock file should still belong to PID 5555
        let content = std::fs::read_to_string(&lock_path).unwrap();
        let lock: InstanceLock = serde_json::from_str(&content).unwrap();
        assert_eq!(lock.pid, 5555);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_lock_recovers_stale_pid() {
        let dir = std::env::temp_dir().join("embedded_ide_test_lock_stale");
        let _ = std::fs::remove_dir_all(&dir);
        let lock_path = dir.join("embedded-ide.lock");
        std::fs::create_dir_all(&dir).unwrap();

        let stale_lock = InstanceLock {
            pid: 7777,
            hwnd: 0,
            start_time: "2026-11-19T15:00:00Z".into(),
            creation_time: 1000,
            exe_path: Some("C:\\path\\embedded-ide-app.exe".into()),
        };
        std::fs::write(&lock_path, serde_json::to_string(&stale_lock).unwrap()).unwrap();

        // PID 7777 is dead (is_alive returns false)
        let res = check_and_acquire_lock(
            &lock_path,
            |_pid, _creation, _exe| false,
            8888,
            2000,
            Some("C:\\path\\embedded-ide-app.exe".into()),
        );

        assert!(res.is_ok());
        assert_eq!(res.unwrap(), None); // Successfully acquired!

        let content = std::fs::read_to_string(&lock_path).unwrap();
        let lock: InstanceLock = serde_json::from_str(&content).unwrap();
        assert_eq!(lock.pid, 8888);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_lock_recovers_empty_file() {
        let dir = std::env::temp_dir().join("embedded_ide_test_lock_empty");
        let _ = std::fs::remove_dir_all(&dir);
        let lock_path = dir.join("embedded-ide.lock");
        std::fs::create_dir_all(&dir).unwrap();

        // Write 0-byte file
        std::fs::write(&lock_path, b"").unwrap();

        let res =
            check_and_acquire_lock(&lock_path, |_pid, _creation, _exe| true, 1234, 5000, None);

        assert!(res.is_ok());
        assert_eq!(res.unwrap(), None);

        let content = std::fs::read_to_string(&lock_path).unwrap();
        let lock: InstanceLock = serde_json::from_str(&content).unwrap();
        assert_eq!(lock.pid, 1234);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_lock_recovers_corrupt_json() {
        let dir = std::env::temp_dir().join("embedded_ide_test_lock_corrupt");
        let _ = std::fs::remove_dir_all(&dir);
        let lock_path = dir.join("embedded-ide.lock");
        std::fs::create_dir_all(&dir).unwrap();

        // Write malformed JSON
        std::fs::write(&lock_path, b"{ \"pid\": 123, \"invalid_json...").unwrap();

        let res =
            check_and_acquire_lock(&lock_path, |_pid, _creation, _exe| true, 4321, 6000, None);

        assert!(res.is_ok());
        assert_eq!(res.unwrap(), None);

        let content = std::fs::read_to_string(&lock_path).unwrap();
        let lock: InstanceLock = serde_json::from_str(&content).unwrap();
        assert_eq!(lock.pid, 4321);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_lock_detects_pid_reuse() {
        let dir = std::env::temp_dir().join("embedded_ide_test_lock_reuse");
        let _ = std::fs::remove_dir_all(&dir);
        let lock_path = dir.join("embedded-ide.lock");
        std::fs::create_dir_all(&dir).unwrap();

        // Lock file has PID 9999 created at timestamp 1000
        let original_lock = InstanceLock {
            pid: 9999,
            hwnd: 0,
            start_time: "2026-11-19T14:00:00Z".into(),
            creation_time: 1000,
            exe_path: Some("C:\\path\\embedded-ide-app.exe".into()),
        };
        std::fs::write(&lock_path, serde_json::to_string(&original_lock).unwrap()).unwrap();

        // Check with mock where PID 9999 is currently running an unrelated process created at timestamp 99999
        let res = check_and_acquire_lock(
            &lock_path,
            |pid, creation, _exe| {
                // If creation time doesn't match expected (1000), it's PID reuse!
                if pid == 9999 && creation != 1000 {
                    return false;
                }
                false
            },
            1111,
            7000,
            Some("C:\\path\\embedded-ide-app.exe".into()),
        );

        assert!(res.is_ok());
        assert_eq!(res.unwrap(), None); // Overwritten because creation time didn't match

        let content = std::fs::read_to_string(&lock_path).unwrap();
        let lock: InstanceLock = serde_json::from_str(&content).unwrap();
        assert_eq!(lock.pid, 1111);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_lock_guard_raii_drop() {
        let dir = std::env::temp_dir().join("embedded_ide_test_lock_guard");
        let _ = std::fs::remove_dir_all(&dir);
        let lock_path = dir.join("embedded-ide.lock");
        std::fs::create_dir_all(&dir).unwrap();

        std::fs::write(&lock_path, b"lock content").unwrap();
        assert!(lock_path.exists());

        {
            let _guard = LockGuard(lock_path.clone());
        }

        assert!(!lock_path.exists(), "LockGuard must remove file on drop");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[test]
    fn test_live_platform_process_checks() {
        let cur_pid = std::process::id();
        let cur_creation = platform::get_current_process_creation_time();
        assert!(
            cur_creation > 0,
            "Current process creation time should be non-zero"
        );

        let cur_exe = std::env::current_exe().unwrap();
        let cur_exe_str = cur_exe.to_string_lossy();

        // Live check against self should succeed
        assert!(platform::is_instance_alive(
            cur_pid,
            cur_creation,
            Some(&cur_exe_str)
        ));

        // Live check with wrong creation time should detect PID reuse and return false
        assert!(!platform::is_instance_alive(
            cur_pid,
            cur_creation + 1234567,
            Some(&cur_exe_str)
        ));

        // Live check with non-existent PID should return false
        assert!(!platform::is_instance_alive(999999, cur_creation, None));
    }
}
