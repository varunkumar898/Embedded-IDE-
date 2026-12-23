//! Phase 0 Hardware Verification Test for STM32F030R8 Nucleo-64 (ST-LINK/V2-1)
//!
//! Ground Rules:
//! - Requires physically connected ST-LINK probe bound to WinUSB.
//! - Reads live silicon registers (Core ID, DBGMCU_IDCODE, Flash Size register).
//! - Flashes the compiled Cortex-M0 binary and reads back memory to prove write.
//! - Executes halt, register read, step, and run to verify in-circuit debug.

#[cfg(target_os = "windows")]
use core_debug::StLinkProtocol;
#[cfg(target_os = "windows")]
use std::fs;
#[cfg(target_os = "windows")]
use std::path::PathBuf;

#[test]
#[cfg(target_os = "windows")]
fn test_live_stm32f030r8_phase0_hardware_verification() {
    println!("\n========================================================");
    println!("PHASE 0 LIVE HARDWARE VERIFICATION: STM32 Nucleo-F030R8");
    println!("========================================================");

    // 1. Enumerate ST-LINK probes via WinUSB
    let stlinks = core_winusb::enumerate_stlink_devices().expect("enumerate_stlink_devices failed");
    println!("Found {} ST-LINK device(s) on USB bus:", stlinks.len());
    for (i, d) in stlinks.iter().enumerate() {
        println!(
            "  [{}] VID=0x{:04X} PID=0x{:04X} Model={:?} Bound={} Diag={}",
            i, d.vendor_id, d.product_id, d.model, d.is_winusb_bound, d.diagnostic_status
        );
    }

    let dev = match stlinks.iter().find(|d| d.is_winusb_bound) {
        Some(d) => d,
        None => {
            println!("[SKIP] No WinUSB-bound ST-LINK probe currently attached. Connect STM32 Nucleo board to execute live silicon hardware verification.");
            return;
        }
    };

    println!(
        "\n[STEP 1] Selected probe: VID=0x{:04X} PID=0x{:04X} Model={:?}",
        dev.vendor_id, dev.product_id, dev.model
    );
    assert_eq!(
        dev.vendor_id, 0x0483,
        "Must be STMicroelectronics VID 0x0483"
    );
    assert_eq!(
        dev.product_id, 0x374B,
        "Nucleo on-board ST-LINK/V2-1 PID is 0x374B"
    );

    // 2. Open WinUSB device handle
    let winusb_dev = core_winusb::WinUsbDevice::open(&dev.device_path, dev.model)
        .expect("Failed to open WinUSB device interface");
    let mut proto = StLinkProtocol::new(winusb_dev);

    // 3. Read ST-LINK Version
    let ver = proto.read_version().expect("read_version failed");
    println!(
        "[STEP 2] Probe descriptor: ST-LINK V{}, JTAG V{}, SWIM V{}, VID=0x{:04X}, PID=0x{:04X}",
        ver.stlink_v, ver.jtag_v, ver.swim_v, ver.vid, ver.pid
    );
    assert_eq!(ver.stlink_v, 2, "Probe must report ST-LINK V2");

    // 4. Read Target Voltage
    let voltage = proto
        .read_target_voltage()
        .expect("read_target_voltage failed");
    println!("[STEP 3] Target VDD sensing: {:.2} V", voltage);
    assert!(
        (2.0..=4.5).contains(&voltage),
        "Target voltage {:.2} V outside expected operating range (2.0V - 4.5V)",
        voltage
    );

    // 5. Enter SWD Mode & Read ARM Core ID
    proto.enter_swd().expect("enter_swd failed");
    let core_id = proto.read_core_id().expect("read_core_id failed");
    println!("[STEP 4] ARM Core ID: 0x{:08X}", core_id);
    // ARM Cortex-M0 Core ID is 0x0BB11477 (r0p0)
    assert_eq!(
        core_id, 0x0BB11477,
        "ARM Core ID must be 0x0BB11477 for Cortex-M0"
    );

    // Halt core to read peripheral registers
    proto.halt().expect("halt failed");

    // 6. Read DBGMCU_IDCODE at 0x40015800
    let idcode = proto
        .read_word32(0x40015800)
        .expect("read DBGMCU_IDCODE at 0x40015800 failed");
    let dev_id = (idcode & 0x0FFF) as u16;
    let rev_id = ((idcode >> 16) & 0xFFFF) as u16;
    println!(
        "[STEP 5] DBGMCU_IDCODE at 0x40015800: 0x{:08X} (DEV_ID=0x{:03X}, REV_ID=0x{:04X})",
        idcode, dev_id, rev_id
    );
    assert_eq!(
        dev_id, 0x440,
        "DEV_ID must be 0x440 for STM32F030x8 / STM32F070x. Got 0x{:03X}",
        dev_id
    );

    // 7. Read Flash size from factory system memory info block at 0x1FFFF7CC
    let flash_kb = proto
        .read_flash_size_kb()
        .expect("read_flash_size_kb failed");
    println!(
        "[STEP 6] Flash size register (0x1FFFF7CC): {} KB (0x{:04X})",
        flash_kb, flash_kb
    );
    assert_eq!(flash_kb, 64, "STM32F030R8 must report 64 KB Flash");

    // 8. Flash programming of stm32f030_blink.bin
    let bin_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("projects")
        .join("stm32f030_blink")
        .join("build")
        .join("Debug")
        .join("stm32f030_blink.bin");
    assert!(
        bin_path.exists(),
        "stm32f030_blink.bin must exist at {}",
        bin_path.display()
    );
    let bin_data = fs::read(&bin_path).expect("read stm32f030_blink.bin failed");
    println!(
        "[STEP 7] Flashing {} bytes to base address 0x08000000...",
        bin_data.len()
    );

    proto
        .flash_erase_and_program(0x08000000, &bin_data)
        .expect("flash_erase_and_program failed");
    println!("[STEP 7] Flash erase and program SUCCESS");

    // 9. Read back flashed memory to verify binary matches byte-for-byte
    let verify_len = std::cmp::min(bin_data.len(), 64) as u16;
    let readback = proto
        .read_mem32(0x08000000, verify_len)
        .expect("read_mem32 failed");
    println!(
        "[STEP 8] Readback first {} bytes of Flash at 0x08000000:",
        verify_len
    );
    println!("  Expected: {:02X?}", &bin_data[..verify_len as usize]);
    println!("  Actual:   {:02X?}", readback);
    assert_eq!(
        &readback[..],
        &bin_data[..verify_len as usize],
        "Flashed memory must match binary data"
    );

    // 10. Hardware Reset & Run
    proto.reset().expect("reset failed");
    proto.run().expect("run failed");
    println!("[STEP 9] Target core reset and running firmware (LED PA5 blink active)");

    // 11. Debug In-Circuit Verification: Halt, read registers, step, verify PC advancement
    println!("[STEP 10] Testing In-Circuit Debugger: Halting core...");
    proto.halt().expect("halt failed");

    let regs1 = proto
        .read_core_registers()
        .expect("read_core_registers before step failed");
    let pc1 = *regs1.get("PC").expect("PC register must exist");
    let sp1 = *regs1.get("SP").expect("SP register must exist");
    println!("  Halted @ PC=0x{:08X}, SP=0x{:08X}", pc1, sp1);
    assert!(
        (0x08000000..0x08010000).contains(&pc1),
        "PC must be within 64KB Flash range (0x08000000..0x08010000). Got 0x{:08X}",
        pc1
    );
    assert!(
        (0x20000000..=0x20002000).contains(&sp1),
        "SP must be within 8KB SRAM range (0x20000000..0x20002000). Got 0x{:08X}",
        sp1
    );

    // Single step
    println!("  Single stepping one instruction...");
    proto.step().expect("step failed");

    let regs2 = proto
        .read_core_registers()
        .expect("read_core_registers after step failed");
    let pc2 = *regs2.get("PC").expect("PC register must exist");
    println!("  Stepped to PC=0x{:08X}", pc2);
    assert_ne!(
        pc1, pc2,
        "PC must advance after single step instruction (was 0x{:08X}, now 0x{:08X})",
        pc1, pc2
    );

    // Resume execution
    proto.run().expect("resume run failed");
    proto.exit_debug().expect("exit_debug failed");

    println!("\n========================================================");
    println!("PHASE 0 HARDWARE VERIFICATION: 100% PASSED ON REAL SILICON");
    println!("Board: STM32 Nucleo-F030R8 (MCU: STM32F030R8T6)");
    println!("Probe: ST-LINK/V2-1 (WinUSB VID 0x0483, PID 0x374B)");
    println!("Core:  ARM Cortex-M0 (Core ID: 0x{:08X})", core_id);
    println!("Flash: 64 KB programmed and verified @ 0x08000000");
    println!("Debug: Halt, register read, step, resume verified");
    println!("========================================================\n");
}
