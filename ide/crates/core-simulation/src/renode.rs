use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenodeStatus {
    Available(PathBuf),
    Missing { reason: String },
}

impl RenodeStatus {
    pub fn detect() -> Self {
        let candidates = [
            PathBuf::from("toolchains/renode/bin/Renode.exe"),
            PathBuf::from("toolchains/renode/Renode.exe"),
            PathBuf::from(r"C:\Program Files\Renode\bin\Renode.exe"),
            PathBuf::from(r"C:\Program Files (x86)\Renode\bin\Renode.exe"),
        ];
        for c in &candidates {
            if c.exists() {
                return Self::Available(c.clone());
            }
        }
        if let Ok(p) = which::which("renode").or_else(|_| which::which("Renode")) {
            return Self::Available(p);
        }
        Self::Missing {
            reason: "Renode not found in PATH, toolchains/renode/, or C:\\Program Files\\Renode\\bin\\Renode.exe. Install Renode from https://renode.io/ to enable Firmware-in-the-Loop simulation.".into(),
        }
    }

    pub fn is_available(&self) -> bool {
        matches!(self, Self::Available(_))
    }
}

/// Generates a minimal `.resc` script for STM32F401RE loading the given ELF binary,
/// enabling real-time GPIO Port A (PA5) logging and a TCP UART bridge on port 3456 for USART2.
pub fn generate_stm32f401_resc(elf_path: &Path) -> String {
    let elf_str = elf_path.to_string_lossy().replace('\\', "/");
    format!(
        "using sysbus\n\
         mach create \"stm32f401re\"\n\
         machine LoadPlatformDescription @platforms/cpus/stm32f4.repl\n\
         logLevel 0 sysbus.gpioPortA\n\
         emulation CreateServerSocketTerminal 3456 \"uart_term\"\n\
         connector Connect sysbus.usart2 uart_term\n\
         sysbus LoadELF @{}\n\
         start\n",
        elf_str
    )
}

/// Parses a Renode console line for PA5 / Pin 5 GPIO state changes.
pub fn parse_pa5_gpio_state(line: &str) -> Option<bool> {
    let lower = line.to_lowercase();
    if (lower.contains("gpioporta") || lower.contains("pa5")) && lower.contains("5") {
        if lower.contains("true")
            || lower.contains("high")
            || lower.contains("-> 1")
            || lower.contains("state: 1")
        {
            return Some(true);
        }
        if lower.contains("false")
            || lower.contains("low")
            || lower.contains("-> 0")
            || lower.contains("state: 0")
        {
            return Some(false);
        }
    }
    None
}

/// Launches Renode in headless/console mode with the generated `.resc` script.
pub fn launch_renode_script(renode_bin: &Path, resc_path: &Path) -> Result<Child, String> {
    Command::new(renode_bin)
        .arg("--disable-xwt")
        .arg("--plain")
        .arg(resc_path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to launch Renode ({}): {}", renode_bin.display(), e))
}

/// Sends a monitor/peripheral command line to a running Renode process via stdin.
pub fn send_renode_command(stdin: &mut std::process::ChildStdin, cmd: &str) -> Result<(), String> {
    use std::io::Write;
    writeln!(stdin, "{}", cmd).map_err(|e| format!("Failed to write to Renode stdin: {}", e))?;
    stdin
        .flush()
        .map_err(|e| format!("Failed to flush Renode stdin: {}", e))
}
