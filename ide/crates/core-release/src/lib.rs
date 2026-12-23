//! `core-release`: Firmware A/B image headers, reproducible builds,
//! factory provisioning logs, TOML production-test runner, and CycloneDX SBOM.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Pure-Rust FIPS 180-4 SHA-256 digest in lowercase hex (zero external crate dependency).
pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut msg = data.to_vec();
    let bit_len = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes(chunk[i * 4..i * 4 + 4].try_into().unwrap());
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (idx, v) in [a, b, c, d, e, f, g, hh].iter().enumerate() {
            h[idx] = h[idx].wrapping_add(*v);
        }
    }
    h.iter().map(|w| format!("{w:08x}")).collect()
}

pub const IMAGE_MAGIC: u32 = 0x454D_4249; // "EMBI"

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BootSlot {
    SlotA,
    SlotB,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FirmwareImageHeader {
    pub magic: u32,
    pub version: String,
    pub git_hash: String,
    pub source_date_epoch: u64,
    pub slot: BootSlot,
    pub payload_size: u64,
    pub payload_sha256: String,
    pub ed25519_sig_hex: Option<String>,
}

impl FirmwareImageHeader {
    pub fn build(
        version: &str,
        git_hash: &str,
        source_date_epoch: u64,
        slot: BootSlot,
        payload: &[u8],
        ed25519_sig_hex: Option<String>,
    ) -> Self {
        let payload_sha256 = sha256_hex(payload);
        Self {
            magic: IMAGE_MAGIC,
            version: version.to_string(),
            git_hash: git_hash.to_string(),
            source_date_epoch,
            slot,
            payload_size: payload.len() as u64,
            payload_sha256,
            ed25519_sig_hex,
        }
    }

    pub fn verify_payload_hash(&self, payload: &[u8]) -> bool {
        if self.magic != IMAGE_MAGIC || self.payload_size != payload.len() as u64 {
            return false;
        }
        sha256_hex(payload) == self.payload_sha256
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProvisioningRecord {
    pub unit_serial: String,
    pub mcu_uid_hex: String,
    pub firmware_version: String,
    pub firmware_sha256: String,
    pub passed: bool,
    pub timestamp_utc: String,
}

pub fn export_provisioning_csv(records: &[ProvisioningRecord]) -> String {
    let mut out = String::from(
        "unit_serial,mcu_uid_hex,firmware_version,firmware_sha256,passed,timestamp_utc\n",
    );
    for r in records {
        out.push_str(&format!(
            "{},{},{},{},{},{}\n",
            r.unit_serial,
            r.mcu_uid_hex,
            r.firmware_version,
            r.firmware_sha256,
            r.passed,
            r.timestamp_utc
        ));
    }
    out
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProductionTestStep {
    pub id: String,
    pub command: String,
    pub expected_substring: Option<String>,
    pub min_value: Option<f64>,
    pub max_value: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProductionTestPlan {
    pub name: String,
    pub steps: Vec<ProductionTestStep>,
}

impl ProductionTestPlan {
    pub fn from_toml(toml_str: &str) -> Result<Self, String> {
        toml::from_str(toml_str).map_err(|e| format!("Invalid production test TOML: {e}"))
    }
}

/// Evaluate a single numeric or string step response from target test firmware.
pub fn evaluate_step_response(step: &ProductionTestStep, response: &str) -> bool {
    if let Some(sub) = &step.expected_substring {
        if !response.contains(sub.as_str()) {
            return false;
        }
    }
    if step.min_value.is_some() || step.max_value.is_some() {
        let Ok(val) = response.trim().parse::<f64>() else {
            return false;
        };
        if let Some(lo) = step.min_value {
            if val < lo {
                return false;
            }
        }
        if let Some(hi) = step.max_value {
            if val > hi {
                return false;
            }
        }
    }
    true
}

/// Generate a minimal CycloneDX 1.5 JSON SBOM for Cargo + C dependencies.
pub fn generate_cyclonedx_sbom(
    app_name: &str,
    version: &str,
    components: &BTreeMap<String, String>,
) -> String {
    let comps: Vec<serde_json::Value> = components
        .iter()
        .map(|(name, ver)| {
            serde_json::json!({
                "type": "library",
                "name": name,
                "version": ver
            })
        })
        .collect();
    serde_json::to_string_pretty(&serde_json::json!({
        "bomFormat": "CycloneDX",
        "specVersion": "1.5",
        "version": 1,
        "metadata": {
            "component": {
                "type": "application",
                "name": app_name,
                "version": version
            }
        },
        "components": comps
    }))
    .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ab_header_hash_and_production_step_eval() {
        let payload = b"STM32_FIRMWARE_IMAGE_V1";
        let hdr = FirmwareImageHeader::build(
            "1.0.0",
            "deadbeef",
            1_700_000_000,
            BootSlot::SlotA,
            payload,
            None,
        );
        assert!(hdr.verify_payload_hash(payload));
        assert!(!hdr.verify_payload_hash(b"TAMPERED"));

        let plan = ProductionTestPlan::from_toml(
            "name = \"BluePill\"\n[[steps]]\nid = \"VDD\"\ncommand = \"ADC_VDD\"\nmin_value = 3.15\nmax_value = 3.45\n",
        )
        .unwrap();
        assert!(evaluate_step_response(&plan.steps[0], "3.30"));
        assert!(!evaluate_step_response(&plan.steps[0], "2.80"));
    }
}
