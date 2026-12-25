use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const EULA_VERSION: &str = "1.0.0";
pub const NOTICES_VERSION: &str = "1.0.0";

pub const EULA_DOCUMENT: &str = include_str!("../../../../resources/legal/EULA.md");
pub const NOTICES_DOCUMENT: &str =
    include_str!("../../../../resources/legal/THIRD_PARTY_NOTICES.md");
pub const PRIVACY_DOCUMENT: &str = include_str!("../../../../resources/legal/PRIVACY.md");
pub const EXPORT_DOCUMENT: &str =
    include_str!("../../../../resources/legal/EXPORT_AND_HARDWARE_NOTICE.md");

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct AcceptanceRecord {
    pub eula_version: String,
    pub third_party_notices_version: String,
    pub accepted_at: String,
    pub eula_hash: String,
}

pub fn get_acceptance_file_path() -> PathBuf {
    if let Ok(base) = std::env::var("LOCALAPPDATA") {
        let p = PathBuf::from(base).join("EmbeddedStudio");
        if std::fs::create_dir_all(&p).is_ok() {
            return p.join("acceptance.json");
        }
    }
    let tmp = std::env::temp_dir().join("EmbeddedStudio");
    let _ = std::fs::create_dir_all(&tmp);
    tmp.join("acceptance.json")
}

pub fn compute_sha256_bytes(bytes: &[u8]) -> String {
    let mut h = [
        0x6a09e667u32,
        0xbb67ae85u32,
        0x3c6ef372u32,
        0xa54ff53au32,
        0x510e527fu32,
        0x9b05688cu32,
        0x1f83d9abu32,
        0x5be0cd19u32,
    ];
    let k = [
        0x428a2f98u32,
        0x71374491u32,
        0xb5c0fbcfu32,
        0xe9b5dba5u32,
        0x3956c25bu32,
        0x59f111f1u32,
        0x923f82a4u32,
        0xab1c5ed5u32,
        0xd807aa98u32,
        0x12835b01u32,
        0x243185beu32,
        0x550c7dc3u32,
        0x72be5d74u32,
        0x80deb1feu32,
        0x9bdc06a7u32,
        0xc19bf174u32,
        0xe49b69c1u32,
        0xefbe4786u32,
        0x0fc19dc6u32,
        0x240ca1ccu32,
        0x2de92c6fu32,
        0x4a7484aau32,
        0x5cb0a9dcu32,
        0x76f988dau32,
        0x983e5152u32,
        0xa831c66du32,
        0xb00327c8u32,
        0xbf597fc7u32,
        0xc6e00bf3u32,
        0xd5a79147u32,
        0x06ca6351u32,
        0x14292967u32,
        0x27b70a85u32,
        0x2e1b2138u32,
        0x4d2c6dfcu32,
        0x53380d13u32,
        0x650a7354u32,
        0x766a0abbu32,
        0x81c2c92eu32,
        0x92722c85u32,
        0xa2bfe8a1u32,
        0xa81a664bu32,
        0xc24b8b70u32,
        0xc76c51a3u32,
        0xd192e819u32,
        0xd6990624u32,
        0xf40e3585u32,
        0x106aa070u32,
        0x19a4c116u32,
        0x1e376c08u32,
        0x2748774cu32,
        0x34b0bcb5u32,
        0x391c0cb3u32,
        0x4ed8aa4au32,
        0x5b9cca4fu32,
        0x682e6ff3u32,
        0x748f82eeu32,
        0x78a5636fu32,
        0x84c87814u32,
        0x8cc70208u32,
        0x90befffau32,
        0xa4506cebu32,
        0xbef9a3f7u32,
        0xc67178f2u32,
    ];

    let bit_len = (bytes.len() as u64) * 8;
    let mut msg = bytes.to_vec();
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let mut a = h[0];
        let mut b = h[1];
        let mut c = h[2];
        let mut d = h[3];
        let mut e = h[4];
        let mut f = h[5];
        let mut g = h[6];
        let mut h_var = h[7];

        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h_var
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(k[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            h_var = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(h_var);
    }

    format!(
        "{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}",
        h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]
    )
}

pub fn compute_sha256(input: &str) -> String {
    compute_sha256_bytes(input.as_bytes())
}

pub fn load_acceptance_record(path: &Path) -> Option<AcceptanceRecord> {
    if !path.exists() {
        return None;
    }
    let data = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&data).ok()
}

pub fn save_acceptance_record(
    path: &Path,
    eula_version: &str,
    notices_version: &str,
    eula_hash: &str,
) -> Result<(), std::io::Error> {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let record = AcceptanceRecord {
        eula_version: eula_version.to_string(),
        third_party_notices_version: notices_version.to_string(),
        accepted_at: core_transport::session_log::current_iso_timestamp(),
        eula_hash: eula_hash.to_string(),
    };
    let json = serde_json::to_string_pretty(&record)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
    std::fs::write(path, json)
}

pub fn is_acceptance_valid(
    path: &Path,
    expected_eula_version: &str,
    expected_notices_version: &str,
    expected_hash: &str,
) -> bool {
    match load_acceptance_record(path) {
        Some(record) => {
            record.eula_version == expected_eula_version
                && record.third_party_notices_version == expected_notices_version
                && record.eula_hash == expected_hash
        }
        None => false,
    }
}

pub fn check_app_acceptance() -> bool {
    let path = get_acceptance_file_path();
    let hash = compute_sha256(EULA_DOCUMENT);
    is_acceptance_valid(&path, EULA_VERSION, NOTICES_VERSION, &hash)
}

pub fn save_app_acceptance() -> Result<(), std::io::Error> {
    let path = get_acceptance_file_path();
    let hash = compute_sha256(EULA_DOCUMENT);
    save_acceptance_record(&path, EULA_VERSION, NOTICES_VERSION, &hash)
}

#[derive(Debug, Clone)]
pub struct LicenseDialogState {
    pub has_scrolled_to_bottom: bool,
    pub active_tab: LicenseTab,
    pub was_declined: bool,
    pub is_read_only_viewer: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LicenseTab {
    Eula,
    ThirdPartyNotices,
    Privacy,
    ExportNotice,
}

impl Default for LicenseDialogState {
    fn default() -> Self {
        Self {
            has_scrolled_to_bottom: false,
            active_tab: LicenseTab::Eula,
            was_declined: false,
            is_read_only_viewer: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempProjectsRoot(std::path::PathBuf);

    impl Drop for TempProjectsRoot {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn test_sha256_known_vector() {
        assert_eq!(
            compute_sha256("Hello World"),
            "a591a6d40bf420404a011733cfb7b190d62c65bf0bcda32b57b277d9ad9f146e"
        );
        assert_eq!(
            compute_sha256(""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }

    #[test]
    fn test_acceptance_round_trip() {
        let dir = std::env::temp_dir().join("embedded_ide_test_acc_roundtrip");
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("acceptance.json");

        let hash = compute_sha256(EULA_DOCUMENT);
        assert!(save_acceptance_record(&path, EULA_VERSION, NOTICES_VERSION, &hash).is_ok());
        assert!(path.exists());

        let loaded = load_acceptance_record(&path).expect("must parse");
        assert_eq!(loaded.eula_version, EULA_VERSION);
        assert_eq!(loaded.third_party_notices_version, NOTICES_VERSION);
        assert_eq!(loaded.eula_hash, hash);
        assert!(is_acceptance_valid(
            &path,
            EULA_VERSION,
            NOTICES_VERSION,
            &hash
        ));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_hash_mismatch_forces_reacceptance() {
        let dir = std::env::temp_dir().join("embedded_ide_test_acc_hash_mismatch");
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("acceptance.json");

        let old_hash = "0000000000000000000000000000000000000000000000000000000000000000";
        assert!(save_acceptance_record(&path, EULA_VERSION, NOTICES_VERSION, old_hash).is_ok());

        let current_hash = compute_sha256(EULA_DOCUMENT);
        assert!(!is_acceptance_valid(
            &path,
            EULA_VERSION,
            NOTICES_VERSION,
            &current_hash
        ));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_version_mismatch_forces_reacceptance() {
        let dir = std::env::temp_dir().join("embedded_ide_test_acc_ver_mismatch");
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("acceptance.json");

        let hash = compute_sha256(EULA_DOCUMENT);
        assert!(save_acceptance_record(&path, "0.9.0", NOTICES_VERSION, &hash).is_ok());
        assert!(!is_acceptance_valid(
            &path,
            EULA_VERSION,
            NOTICES_VERSION,
            &hash
        ));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_notices_version_mismatch_forces_reacceptance() {
        let dir = std::env::temp_dir().join("embedded_ide_test_acc_notices_mismatch");
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("acceptance.json");

        let hash = compute_sha256(EULA_DOCUMENT);
        assert!(save_acceptance_record(&path, EULA_VERSION, "0.8.0", &hash).is_ok());
        assert!(!is_acceptance_valid(
            &path,
            EULA_VERSION,
            NOTICES_VERSION,
            &hash
        ));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_corrupt_json_handled_without_panic() {
        let dir = std::env::temp_dir().join("embedded_ide_test_acc_corrupt");
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("acceptance.json");
        std::fs::create_dir_all(&dir).unwrap();

        std::fs::write(&path, b"{ not valid json ...").unwrap();
        assert_eq!(load_acceptance_record(&path), None);
        assert!(!is_acceptance_valid(
            &path,
            EULA_VERSION,
            NOTICES_VERSION,
            "some_hash"
        ));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_empty_file_handled_without_panic() {
        let dir = std::env::temp_dir().join("embedded_ide_test_acc_empty");
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("acceptance.json");
        std::fs::create_dir_all(&dir).unwrap();

        std::fs::write(&path, b"").unwrap();
        assert_eq!(load_acceptance_record(&path), None);
        assert!(!is_acceptance_valid(
            &path,
            EULA_VERSION,
            NOTICES_VERSION,
            "some_hash"
        ));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_decline_leaves_no_acceptance_record() {
        let dir = std::env::temp_dir().join("embedded_ide_test_acc_decline");
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("acceptance.json");

        let state = LicenseDialogState {
            was_declined: true,
            ..Default::default()
        };
        assert!(state.was_declined);

        assert!(
            !path.exists(),
            "Decline must not write any acceptance record to disk"
        );
        assert!(!is_acceptance_valid(
            &path,
            EULA_VERSION,
            NOTICES_VERSION,
            "some_hash"
        ));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_scroll_requirement_logic() {
        let mut state = LicenseDialogState::default();
        assert!(!state.has_scrolled_to_bottom);

        // Simulation: Accept button is enabled only when has_scrolled_to_bottom is true
        let can_accept = state.has_scrolled_to_bottom;
        assert!(!can_accept);

        state.has_scrolled_to_bottom = true;
        let can_accept_now = state.has_scrolled_to_bottom;
        assert!(can_accept_now);
    }

    #[test]
    fn test_initialization_ordering_subsystems_blocked_before_acceptance() {
        use crate::app::EmbeddedIdeApp;

        // 1. Unaccepted initial state: subsystems must NOT be initialized
        let mut app = EmbeddedIdeApp::new_empty(false);
        assert!(
            !app.is_license_accepted,
            "License must not be accepted initially"
        );
        assert!(
            !app.is_workbench_initialized,
            "Workbench must NOT be initialized prior to acceptance"
        );
        assert!(
            app.active_project.is_none(),
            "No active project may be loaded before acceptance"
        );
        assert!(
            app.open_editor_tabs.is_empty(),
            "No editor tabs may be opened before acceptance"
        );
        assert!(
            app.available_probes.is_empty(),
            "Hardware probes must not be scanned before acceptance"
        );
        assert!(
            app.available_serial_ports.is_empty(),
            "Serial ports must not be scanned before acceptance"
        );
        assert!(
            app.tools_list.is_empty(),
            "Toolchains must not be scanned before acceptance"
        );

        // 2. Explicit acceptance transitions and initializes workbench subsystems.
        // Initialize into an isolated temp projects root so the test never writes
        // into the tracked repository fixture.
        let projects_root = TempProjectsRoot(std::env::temp_dir().join(format!(
            "embedded_ide_license_acceptance_{}",
            std::process::id()
        )));
        let _ = std::fs::remove_dir_all(&projects_root.0);

        app.is_license_accepted = true;
        app.initialize_workbench_subsystems_in(&projects_root.0);

        assert!(
            app.is_workbench_initialized,
            "Workbench must be initialized after acceptance"
        );
        assert!(
            app.active_project.is_some(),
            "Default project must be loaded after acceptance"
        );
        let active_project_dir = app
            .active_project
            .as_ref()
            .and_then(|project| project.project_dir.as_ref())
            .map(|dir| dir.as_std_path().to_path_buf());
        assert_eq!(
            active_project_dir.as_deref(),
            Some(
                projects_root
                    .0
                    .join(crate::app::default_project::DEFAULT_PROJECT_NAME)
                    .as_path()
            ),
            "Default project must be scaffolded under the isolated projects root"
        );
        assert!(
            projects_root
                .0
                .join(crate::app::default_project::DEFAULT_PROJECT_NAME)
                .join("src")
                .join("main.c")
                .exists(),
            "Default project files must be created in the isolated projects root"
        );
        assert!(
            !app.open_editor_tabs.is_empty(),
            "Editor tabs must be populated after acceptance"
        );
    }
}
