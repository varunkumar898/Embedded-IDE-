//! Unified debug transport contract.
//!
//! The Debug view talks to one trait, so it never branches on vendor. Concrete
//! transports are selected by [`plan_transport`] and opened through
//! [`open_transport`]:
//!
//! - [`TransportKind::StLinkNative`] — the existing hand-rolled ST-LINK/SWD path
//!   (STM32 regression baseline; no hardware breakpoints yet).
//! - [`TransportKind::ProbeRs`] — probe-rs linked in-process, used for every
//!   chip probe-rs has a real target definition for.
//! - [`TransportKind::OpenOcd`] — a separately installed, unmodified OpenOCD
//!   binary driven as an external process. Never linked or bundled.
//!
//! A plan is refused, with an install hint, when no transport can genuinely
//! serve the chip. There is no silent mock fallback.

use crate::debug_config::{DebugInterface, ResetType};
use crate::multicore::CoreDescriptor;
use crate::{CoreRegister, DebugError, TargetExecutionState};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::OnceLock;

/// Which transport the user asks for. `Auto` keeps the STM32 baseline on the
/// native ST-LINK path and uses probe-rs everywhere it has a target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum DebugTransportPreference {
    #[default]
    Auto,
    NativeStLink,
    ProbeRs,
    OpenOcd,
}

impl DebugTransportPreference {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::NativeStLink => "Native ST-LINK",
            Self::ProbeRs => "probe-rs",
            Self::OpenOcd => "OpenOCD",
        }
    }
}

#[derive(Debug, Clone)]
pub struct DebugAttachRequest {
    pub chip: String,
    pub family: String,
    pub probe_selector: Option<String>,
    pub protocol: DebugInterface,
    pub speed_khz: u32,
    pub connect_under_reset: bool,
    pub reset_type: ResetType,
    pub preference: DebugTransportPreference,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransportKind {
    StLinkNative,
    ProbeRs { target: String },
    OpenOcd { executable: PathBuf, config: String },
}

impl TransportKind {
    pub fn label(&self) -> String {
        match self {
            Self::StLinkNative => "native ST-LINK/SWD".into(),
            Self::ProbeRs { target } => format!("probe-rs ({target})"),
            Self::OpenOcd { executable, .. } => {
                format!("OpenOCD ({})", executable.display())
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct DebugTransportPlan {
    pub kind: TransportKind,
    pub rationale: String,
}

/// Where optional third-party tools were found. Kept injectable so selection
/// logic is testable without the tool installed.
#[derive(Debug, Clone, Default)]
pub struct TransportEnvironment {
    pub openocd: Option<PathBuf>,
}

impl TransportEnvironment {
    pub fn detect() -> Self {
        Self {
            openocd: find_openocd(),
        }
    }

    pub fn with_openocd(openocd: Option<PathBuf>) -> Self {
        Self { openocd }
    }
}

#[derive(Debug, Clone, Default)]
pub struct RegisterSnapshot {
    pub registers: HashMap<String, CoreRegister>,
    pub order: Vec<String>,
    pub pc: u32,
}

/// The one interface the Debug view uses.
pub trait DebugTransport: Send {
    fn kind(&self) -> TransportKind;
    fn target_name(&self) -> &str;

    fn state(&mut self) -> Result<TargetExecutionState, DebugError>;
    fn halt(&mut self) -> Result<(), DebugError>;
    fn resume(&mut self) -> Result<(), DebugError>;
    fn step_instruction(&mut self) -> Result<u32, DebugError>;
    fn reset(&mut self, reset: ResetType) -> Result<(), DebugError>;

    fn read_registers(&mut self) -> Result<RegisterSnapshot, DebugError>;
    fn write_register(&mut self, name: &str, value: u32) -> Result<(), DebugError>;
    fn read_memory(&mut self, address: u32, len: usize) -> Result<Vec<u8>, DebugError>;
    fn write_memory(&mut self, address: u32, data: &[u8]) -> Result<(), DebugError>;

    fn set_breakpoint(&mut self, address: u32) -> Result<u32, DebugError>;
    fn clear_breakpoint(&mut self, id: u32) -> Result<(), DebugError>;
    fn list_breakpoints(&mut self) -> Result<Vec<(u32, u32)>, DebugError>;

    fn cores(&self) -> &[CoreDescriptor];
    fn select_core(&mut self, core: usize) -> Result<(), DebugError>;

    fn detach(&mut self) -> Result<(), DebugError>;
}

/// A live session owns exactly one transport for its whole lifetime, so the
/// probe is never re-enumerated per button press.
pub struct DebugSession {
    pub transport: Box<dyn DebugTransport>,
    pub chip: String,
    pub plan: DebugTransportPlan,
    next_breakpoint_id: u32,
    breakpoints: Vec<(u32, u32)>,
}

impl DebugSession {
    pub fn from_transport(
        transport: Box<dyn DebugTransport>,
        chip: impl Into<String>,
        plan: DebugTransportPlan,
    ) -> Self {
        Self {
            transport,
            chip: chip.into(),
            plan,
            next_breakpoint_id: 1,
            breakpoints: Vec::new(),
        }
    }

    pub fn start(req: &DebugAttachRequest) -> Result<Self, DebugError> {
        let env = TransportEnvironment::detect();
        let plan = plan_transport(req, &env)?;
        let transport = open_transport(req, &plan)?;
        Ok(Self {
            transport,
            chip: req.chip.clone(),
            plan,
            next_breakpoint_id: 1,
            breakpoints: Vec::new(),
        })
    }

    /// Idempotent at the session level: the same address keeps its id even if
    /// the UI re-sends it.
    pub fn add_breakpoint(&mut self, address: u32) -> Result<u32, DebugError> {
        if let Some((id, _)) = self.breakpoints.iter().find(|(_, a)| *a == address) {
            return Ok(*id);
        }
        let id = self.transport.set_breakpoint(address)?;
        self.breakpoints.push((id, address));
        self.next_breakpoint_id = self.next_breakpoint_id.max(id + 1);
        Ok(id)
    }

    pub fn remove_breakpoint(&mut self, id: u32) -> Result<(), DebugError> {
        self.transport.clear_breakpoint(id)?;
        self.breakpoints.retain(|(bp_id, _)| *bp_id != id);
        Ok(())
    }

    /// Remove the breakpoint at an address, if one is set. Used by the
    /// disassembly view, which tracks addresses rather than transport ids.
    pub fn remove_breakpoint_at(&mut self, address: u32) -> Result<(), DebugError> {
        if let Some((id, _)) = self
            .breakpoints
            .iter()
            .find(|(_, at)| *at == address)
            .copied()
        {
            self.remove_breakpoint(id)?;
        }
        Ok(())
    }

    pub fn breakpoints(&self) -> &[(u32, u32)] {
        &self.breakpoints
    }
}

pub fn open_transport(
    req: &DebugAttachRequest,
    plan: &DebugTransportPlan,
) -> Result<Box<dyn DebugTransport>, DebugError> {
    match &plan.kind {
        TransportKind::StLinkNative => {
            #[cfg(target_os = "windows")]
            {
                Ok(Box::new(crate::stlink_transport::StLinkTransport::open(
                    req,
                )?))
            }
            #[cfg(not(target_os = "windows"))]
            {
                Err(DebugError::TransportUnavailable {
                    transport: "native ST-LINK".into(),
                    install_hint: "the native ST-LINK transport is Windows-only; choose probe-rs"
                        .into(),
                })
            }
        }
        TransportKind::ProbeRs { target } => Ok(Box::new(
            crate::probe_rs_transport::ProbeRsTransport::open(req, target)?,
        )),
        TransportKind::OpenOcd { executable, .. } => Err(DebugError::Unsupported(format!(
            "OpenOCD transport at {} is not wired for this chip yet; \
             no verified target config has been recorded",
            executable.display()
        ))),
    }
}

/// Deterministic selection with a human-readable rationale.
pub fn plan_transport(
    req: &DebugAttachRequest,
    env: &TransportEnvironment,
) -> Result<DebugTransportPlan, DebugError> {
    let chip = req.chip.trim();
    if chip.is_empty() {
        return Err(DebugError::UnsupportedChip {
            chip: "<empty>".into(),
        });
    }

    let is_stm32 = req.family.to_ascii_uppercase().contains("STM32")
        || chip.to_ascii_uppercase().starts_with("STM32");

    match req.preference {
        DebugTransportPreference::NativeStLink => {
            if !is_stm32 {
                return Err(DebugError::UnsupportedChip { chip: chip.into() });
            }
            Ok(DebugTransportPlan {
                kind: TransportKind::StLinkNative,
                rationale: "user requested the native ST-LINK/SWD transport".into(),
            })
        }
        DebugTransportPreference::ProbeRs => {
            let target = probe_rs_target_for(chip)
                .ok_or_else(|| DebugError::UnsupportedChip { chip: chip.into() })?;
            Ok(DebugTransportPlan {
                kind: TransportKind::ProbeRs {
                    target: target.clone(),
                },
                rationale: format!("probe-rs has a built-in target for {target}"),
            })
        }
        DebugTransportPreference::OpenOcd => openocd_plan(chip, env),
        DebugTransportPreference::Auto => {
            if let Some(target) = probe_rs_target_for(chip) {
                return Ok(DebugTransportPlan {
                    kind: TransportKind::ProbeRs {
                        target: target.clone(),
                    },
                    rationale: format!("probe-rs has a built-in target for {target}"),
                });
            }
            if is_stm32 {
                return Ok(DebugTransportPlan {
                    kind: TransportKind::StLinkNative,
                    rationale: "Fallback to native ST-LINK transport when probe-rs lacks target"
                        .into(),
                });
            }
            openocd_plan(chip, env)
        }
    }
}

fn openocd_plan(chip: &str, env: &TransportEnvironment) -> Result<DebugTransportPlan, DebugError> {
    let Some(executable) = env.openocd.clone() else {
        return Err(DebugError::TransportUnavailable {
            transport: "OpenOCD".into(),
            install_hint: openocd_install_hint(chip),
        });
    };

    match openocd_config_for(chip) {
        Some(config) => Ok(DebugTransportPlan {
            kind: TransportKind::OpenOcd {
                executable,
                config: config.into(),
            },
            rationale: format!("probe-rs has no target for {chip}; using installed OpenOCD"),
        }),
        None => Err(DebugError::TransportUnavailable {
            transport: "OpenOCD".into(),
            install_hint: format!(
                "OpenOCD was found at {}, but no verified target config is recorded for {chip} yet. \
                 probe-rs has no built-in target either. Add and hardware-verify the OpenOCD config \
                 before enabling debug for this part.",
                executable.display()
            ),
        }),
    }
}

/// Configs are only listed after they are verified against a real board.
/// Intentionally empty until Step 3/2 work proves one.
fn openocd_config_for(_chip: &str) -> Option<&'static str> {
    None
}

fn openocd_install_hint(chip: &str) -> String {
    let upper = chip.to_ascii_uppercase();
    let extra = if upper.starts_with("ESP32")
        && !upper.contains("-C")
        && !upper.contains("C3")
        && !upper.contains("C6")
    {
        " Classic ESP32 uses Xtensa: upstream OpenOCD may not include Xtensa support, so \
         Espressif's OpenOCD distribution is usually required."
    } else {
        ""
    };
    format!(
        "OpenOCD is not installed. Install it from https://openocd.org/ \
         (Windows binaries are also published by xPack), then reopen the debug session.{extra}"
    )
}

fn probe_rs_target_for(chip: &str) -> Option<String> {
    static REGISTRY: OnceLock<probe_rs::config::Registry> = OnceLock::new();
    let registry = REGISTRY.get_or_init(probe_rs::config::Registry::from_builtin_families);

    // Enumerate concrete package names instead of relying on probe-rs's
    // wildcard lookup: names like `nRF52832` are ambiguous there (xxAA/xxAB).
    let packages: Vec<String> = registry
        .families()
        .iter()
        .flat_map(|family| family.variants.iter())
        .flat_map(|variant| variant.package_variants().cloned())
        .collect();

    if let Some(exact) = packages
        .iter()
        .find(|package| package.eq_ignore_ascii_case(chip))
    {
        return Some(exact.clone());
    }

    if let Some(alias) = probe_rs_alias(chip) {
        if let Some(found) = packages
            .iter()
            .find(|package| package.eq_ignore_ascii_case(alias))
        {
            return Some(found.clone());
        }
    }

    let wanted = chip.to_ascii_lowercase();
    let mut prefixes: Vec<&String> = packages
        .iter()
        .filter(|package| package.to_ascii_lowercase().starts_with(&wanted))
        .collect();
    prefixes.sort_by_key(|package| package.len());
    prefixes.dedup();

    if prefixes.len() == 1 {
        Some(prefixes[0].clone())
    } else if !prefixes.is_empty() && !prefixes.iter().any(|p| p.contains("_xx")) {
        // Multiple package suffixes (e.g. STM32F401RETx / STM32F401REYx) share the same silicon.
        Some(prefixes[0].clone())
    } else {
        // Refuse to guess between e.g. nRF52832_xxAA and _xxAB.
        None
    }
}

/// Marketing names whose probe-rs package name differs. A mismatch is still
/// rejected by probe-rs chip detection at attach time; this never bypasses it.
fn probe_rs_alias(chip: &str) -> Option<&'static str> {
    match chip.to_ascii_uppercase().as_str() {
        "MIMXRT1062" => Some("MIMXRT1060"),
        "NRF52805" => Some("nRF52805_xxAA"),
        "NRF52810" => Some("nRF52810_xxAA"),
        "NRF52811" => Some("nRF52811_xxAA"),
        "NRF52832" => Some("nRF52832_xxAA"),
        "NRF52833" => Some("nRF52833_xxAA"),
        "NRF52840" => Some("nRF52840_xxAA"),
        "NRF5340" => Some("nRF5340_xxAA"),
        _ => None,
    }
}

fn find_openocd() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("OPENOCD") {
        let candidate = PathBuf::from(path);
        if candidate.is_file() {
            return Some(candidate);
        }
    }

    let executable = if cfg!(windows) {
        "openocd.exe"
    } else {
        "openocd"
    };

    let path_var = std::env::var_os("PATH")?;
    std::env::split_paths(&path_var)
        .map(|dir| dir.join(executable))
        .find(|candidate| candidate.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(chip: &str, family: &str) -> DebugAttachRequest {
        DebugAttachRequest {
            chip: chip.into(),
            family: family.into(),
            probe_selector: None,
            protocol: DebugInterface::Swd,
            speed_khz: 4_000,
            connect_under_reset: false,
            reset_type: ResetType::Software,
            preference: DebugTransportPreference::Auto,
        }
    }

    #[test]
    fn stm32_auto_selects_probe_rs() {
        let plan = plan_transport(
            &request("STM32F030R8", "STM32F0"),
            &TransportEnvironment::default(),
        )
        .expect("plan");
        match plan.kind {
            TransportKind::ProbeRs { target } => {
                assert!(
                    target.to_ascii_uppercase().starts_with("STM32F030R8"),
                    "{target}"
                );
            }
            other => panic!("expected probe-rs, got {other:?}"),
        }
    }

    #[test]
    fn cortex_m0_through_m7_and_m33_resolve_to_probe_rs() {
        for (chip, family) in [
            ("STM32F030R8", "STM32F0"), // Cortex-M0
            ("RP2040", "RP2040"),       // Cortex-M0+
            ("STM32F103C8", "STM32F1"), // Cortex-M3
            ("STM32F401RE", "STM32F4"), // Cortex-M4
            ("nRF52840", "nRF52"),      // Cortex-M4F
            ("STM32H743ZI", "STM32H7"), // Cortex-M7
            ("MIMXRT1062", "NXP"),      // Cortex-M7
            ("nRF5340", "nRF53"),       // Cortex-M33
            ("STM32U575RI", "STM32U5"), // Cortex-M33
        ] {
            let plan = plan_transport(&request(chip, family), &TransportEnvironment::default())
                .unwrap_or_else(|e| panic!("failed to plan {chip}: {e}"));
            assert!(
                matches!(plan.kind, TransportKind::ProbeRs { .. }),
                "{chip} ({family}) should route via probe-rs, got {:?}",
                plan.kind
            );
        }
    }

    #[test]
    fn stm32_can_explicitly_use_probe_rs() {
        let mut req = request("STM32F030R8", "STM32F0");
        req.preference = DebugTransportPreference::ProbeRs;
        let plan = plan_transport(&req, &TransportEnvironment::default()).expect("plan");
        match plan.kind {
            TransportKind::ProbeRs { target } => {
                assert!(
                    target.to_ascii_uppercase().starts_with("STM32F030R8"),
                    "{target}"
                )
            }
            other => panic!("expected probe-rs, got {other:?}"),
        }
    }

    #[test]
    fn probe_rs_covers_the_audited_arm_families() {
        // Target-database coverage, not hardware evidence.
        for (chip, family) in [
            ("MIMXRT1170", "NXP"),
            ("MIMXRT1062", "NXP"),
            ("LPC55S69JBD100", "NXP"),
            ("MCXA153", "NXP"),
            ("MCXN947", "NXP"),
            ("nRF52840", "Nordic"),
            ("nRF52832", "Nordic"),
            ("nRF5340", "Nordic"),
            ("ATSAMD21G18A", "Microchip"),
            ("ATSAME54P20A", "Microchip"),
            ("R7FA4M1AB", "Renesas"),
            ("MSP432P401R", "TI"),
            ("CC2652R", "TI"),
        ] {
            let plan = plan_transport(&request(chip, family), &TransportEnvironment::default())
                .unwrap_or_else(|e| panic!("{chip} should plan: {e}"));
            match plan.kind {
                TransportKind::ProbeRs { target } => {
                    if chip == "MIMXRT1062" {
                        assert_eq!(target, "MIMXRT1060");
                    } else {
                        assert!(
                            target
                                .to_ascii_lowercase()
                                .starts_with(&chip.to_ascii_lowercase()),
                            "{chip} resolved to {target}"
                        );
                    }
                }
                other => panic!("{chip} selected {other:?}"),
            }
        }
    }

    #[test]
    fn unsupported_chip_without_openocd_is_blocked_with_install_hint() {
        for (chip, family) in [
            ("LPC1768", "NXP"),
            ("ESP32", "ESP32"),
            ("ESP32-C3", "ESP32"),
            ("ESP32-C6", "ESP32"),
        ] {
            let err = plan_transport(&request(chip, family), &TransportEnvironment::default())
                .expect_err("must block");
            match err {
                DebugError::TransportUnavailable {
                    transport,
                    install_hint,
                } => {
                    assert_eq!(transport, "OpenOCD");
                    assert!(install_hint.contains("openocd.org"), "{install_hint}");
                }
                other => panic!("{chip}: expected blocked, got {other:?}"),
            }
        }
    }

    #[test]
    fn installed_openocd_without_verified_config_is_still_blocked() {
        let env = TransportEnvironment::with_openocd(Some(PathBuf::from("C:/tools/openocd.exe")));
        let err = plan_transport(&request("ESP32-C3", "ESP32"), &env).expect_err("must block");
        assert!(
            err.to_string().contains("no verified target config"),
            "{err}"
        );
    }

    #[test]
    fn empty_chip_is_rejected() {
        assert!(plan_transport(&request("  ", "NXP"), &TransportEnvironment::default()).is_err());
    }
}
