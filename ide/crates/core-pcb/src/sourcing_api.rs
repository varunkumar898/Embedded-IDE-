//! Live Component Sourcing APIs (Octopart / Nexar, Digi-Key, Mouser Electronics).
//!
//! Stores user-provided API keys locally and queries supplier REST/GraphQL endpoints
//! via system `curl` without bundling heavy TLS crates.

use crate::unified_component::{ComponentSource, UnifiedComponent};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SourcingProvider {
    Octopart,
    DigiKey,
    Mouser,
}

impl SourcingProvider {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Octopart => "Octopart (Nexar)",
            Self::DigiKey => "Digi-Key",
            Self::Mouser => "Mouser Electronics",
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct SourcingCredentials {
    pub octopart_token: String,
    pub digikey_client_id: String,
    pub digikey_client_secret: String,
    pub mouser_api_key: String,
}

impl SourcingCredentials {
    pub fn config_path() -> PathBuf {
        if let Ok(appdata) = std::env::var("APPDATA") {
            let dir = PathBuf::from(appdata).join("EmbeddedIDE");
            let _ = std::fs::create_dir_all(&dir);
            return dir.join("sourcing_api_keys.json");
        }
        std::env::temp_dir().join("embedded_ide_sourcing_api_keys.json")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        if let Ok(content) = std::fs::read_to_string(&path) {
            if let Ok(creds) = serde_json::from_str::<Self>(&content) {
                return creds;
            }
        }
        Self::default()
    }

    pub fn save(&self) -> Result<(), String> {
        let path = Self::config_path();
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(&path, json).map_err(|e| format!("Failed to save API keys: {}", e))
    }

    pub fn has_any_key(&self) -> bool {
        !self.octopart_token.trim().is_empty()
            || (!self.digikey_client_id.trim().is_empty()
                && !self.digikey_client_secret.trim().is_empty())
            || !self.mouser_api_key.trim().is_empty()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SourcedPart {
    pub part_number: String,
    pub vendor: String,
    pub manufacturer: String,
    pub description: String,
    pub unit_cost: Option<f64>,
    pub currency: String,
    pub stock: Option<u64>,
    pub package_footprint: String,
    pub datasheet_url: String,
    pub product_url: String,
}

impl SourcedPart {
    pub fn cost_display(&self) -> String {
        match self.unit_cost {
            Some(c) => format!("${:.4}", c),
            None => "N/A".into(),
        }
    }

    pub fn stock_status(&self) -> (String, Option<bool>) {
        match self.stock {
            Some(0) => ("Out of Stock".into(), Some(false)),
            Some(n) => (format!("In Stock ({})", n), Some(true)),
            None => ("Stock Unknown".into(), None),
        }
    }

    pub fn to_unified_component(&self) -> UnifiedComponent {
        let fp = if self.package_footprint.trim().is_empty() {
            "Package_SO:SOIC-8_3.9x4.9mm_P1.27mm".to_string()
        } else {
            self.package_footprint.clone()
        };
        let (stock_str, _) = self.stock_status();
        UnifiedComponent {
            id: format!("api:{}:{}", self.vendor, self.part_number),
            name: self.part_number.clone(),
            description: format!(
                "{} | Vendor: {} | Rate: {} | {} | Model: {}",
                self.description,
                self.vendor,
                self.cost_display(),
                stock_str,
                self.manufacturer
            ),
            category: format!("Online ({})", self.vendor),
            ref_prefix: "U".into(),
            default_value: self.part_number.clone(),
            default_footprint: fp.clone(),
            package: fp,
            package_height_mm: 1.5,
            manufacturer: self.manufacturer.clone(),
            mpn: self.part_number.clone(),
            datasheet_url: self.datasheet_url.clone(),
            pin_count: 8,
            sim_kind_tag: "Microcontroller".into(),
            spice_model: None,
            source: ComponentSource::CuratedLibrary,
        }
    }
}

fn run_curl(args: &[&str]) -> Result<String, String> {
    let mut cmd = Command::new("curl");
    cmd.args(["-sS", "--max-time", "15"]);
    cmd.args(args);
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let output = cmd
        .output()
        .map_err(|e| format!("Failed to invoke curl: {}", e))?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        return Err(format!("HTTP request failed: {}", err.trim()));
    }
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

pub fn search_mouser(api_key: &str, query: &str) -> Result<Vec<SourcedPart>, String> {
    let key = api_key.trim();
    if key.is_empty() {
        return Err("Mouser API key is empty".into());
    }
    let url = format!(
        "https://api.mouser.com/api/v1/search/keyword?apiKey={}",
        key
    );
    let body = serde_json::json!({
        "SearchByKeywordRequest": {
            "keyword": query,
            "records": 20,
            "startingRecord": 0,
            "searchOptions": "",
            "searchWithYourSignUpLanguage": ""
        }
    })
    .to_string();
    let resp = run_curl(&[
        "-X",
        "POST",
        "-H",
        "Content-Type: application/json",
        "-d",
        &body,
        &url,
    ])?;
    parse_mouser_response(&resp)
}

pub fn parse_mouser_response(json_str: &str) -> Result<Vec<SourcedPart>, String> {
    let v: serde_json::Value =
        serde_json::from_str(json_str).map_err(|e| format!("Mouser JSON parse error: {}", e))?;
    if let Some(errs) = v.get("Errors").and_then(|e| e.as_array()) {
        if let Some(first) = errs.first() {
            if let Some(msg) = first.get("Message").and_then(|m| m.as_str()) {
                if !msg.is_empty() {
                    return Err(format!("Mouser API error: {}", msg));
                }
            }
        }
    }
    let parts = v
        .get("SearchResults")
        .and_then(|s| s.get("Parts"))
        .and_then(|p| p.as_array())
        .cloned()
        .unwrap_or_default();
    let mut out = Vec::new();
    for p in parts {
        let mpn = p
            .get("ManufacturerPartNumber")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        if mpn.is_empty() {
            continue;
        }
        let unit_cost = p
            .get("PriceBreaks")
            .and_then(|pb| pb.as_array())
            .and_then(|arr| arr.first())
            .and_then(|item| item.get("Price"))
            .and_then(|pr| pr.as_str())
            .and_then(|s| {
                s.trim_start_matches('$')
                    .replace(',', "")
                    .parse::<f64>()
                    .ok()
            });
        let stock = p
            .get("AvailabilityInStock")
            .and_then(|s| s.as_str())
            .and_then(|s| s.replace(',', "").parse::<u64>().ok());
        out.push(SourcedPart {
            part_number: mpn,
            vendor: "Mouser Electronics".into(),
            manufacturer: p
                .get("Manufacturer")
                .and_then(|x| x.as_str())
                .unwrap_or("Unknown")
                .to_string(),
            description: p
                .get("Description")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string(),
            unit_cost,
            currency: "USD".into(),
            stock,
            package_footprint: String::new(),
            datasheet_url: p
                .get("DataSheetUrl")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string(),
            product_url: p
                .get("ProductDetailUrl")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string(),
        });
    }
    Ok(out)
}

pub fn search_digikey(
    client_id: &str,
    client_secret: &str,
    query: &str,
) -> Result<Vec<SourcedPart>, String> {
    let cid = client_id.trim();
    let csec = client_secret.trim();
    if cid.is_empty() || csec.is_empty() {
        return Err("Digi-Key Client ID and Secret are required".into());
    }
    let token_form = format!(
        "client_id={}&client_secret={}&grant_type=client_credentials",
        cid, csec
    );
    let tok_resp = run_curl(&[
        "-X",
        "POST",
        "-H",
        "Content-Type: application/x-www-form-urlencoded",
        "-d",
        &token_form,
        "https://api.digikey.com/v1/oauth2/token",
    ])?;
    let tok_v: serde_json::Value = serde_json::from_str(&tok_resp)
        .map_err(|e| format!("Digi-Key OAuth parse error: {}", e))?;
    let access_token = tok_v
        .get("access_token")
        .and_then(|t| t.as_str())
        .ok_or_else(|| format!("Digi-Key OAuth failed: {}", tok_resp))?;

    let auth_header = format!("Authorization: Bearer {}", access_token);
    let cid_header = format!("X-DIGIKEY-Client-Id: {}", cid);
    let body = serde_json::json!({ "Keywords": query, "Limit": 20 }).to_string();
    let resp = run_curl(&[
        "-X",
        "POST",
        "-H",
        "Content-Type: application/json",
        "-H",
        &auth_header,
        "-H",
        &cid_header,
        "-d",
        &body,
        "https://api.digikey.com/products/v4/search/keyword",
    ])?;
    parse_digikey_response(&resp)
}

pub fn parse_digikey_response(json_str: &str) -> Result<Vec<SourcedPart>, String> {
    let v: serde_json::Value =
        serde_json::from_str(json_str).map_err(|e| format!("Digi-Key JSON parse error: {}", e))?;
    if let Some(msg) = v
        .get("Message")
        .or_else(|| v.get("detail"))
        .or_else(|| v.get("error_description"))
        .and_then(|m| m.as_str())
    {
        if !msg.is_empty() {
            return Err(format!("Digi-Key API error: {}", msg));
        }
    }
    let products = v
        .get("Products")
        .and_then(|p| p.as_array())
        .cloned()
        .unwrap_or_default();
    let mut out = Vec::new();
    for p in products {
        let mpn = p
            .get("ManufacturerProductNumber")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        if mpn.is_empty() {
            continue;
        }
        out.push(SourcedPart {
            part_number: mpn,
            vendor: "Digi-Key".into(),
            manufacturer: p
                .get("Manufacturer")
                .and_then(|m| m.get("Name"))
                .and_then(|n| n.as_str())
                .unwrap_or("Unknown")
                .to_string(),
            description: p
                .get("Description")
                .and_then(|d| d.get("ProductDescription"))
                .and_then(|n| n.as_str())
                .unwrap_or("")
                .to_string(),
            unit_cost: p.get("UnitPrice").and_then(|c| c.as_f64()),
            currency: "USD".into(),
            stock: p.get("QuantityAvailable").and_then(|q| q.as_u64()),
            package_footprint: String::new(),
            datasheet_url: p
                .get("DatasheetUrl")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string(),
            product_url: p
                .get("ProductUrl")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string(),
        });
    }
    Ok(out)
}

pub fn search_octopart(token: &str, query: &str) -> Result<Vec<SourcedPart>, String> {
    let tok = token.trim();
    if tok.is_empty() {
        return Err("Octopart / Nexar token is empty".into());
    }
    let auth_header = format!("Authorization: Bearer {}", tok);
    let gql = serde_json::json!({
        "query": "query Search($q: String!) { supSearchMpn(q: $q, limit: 20) { results { part { mpn shortDescription manufacturer { name } bestDatasheet { url } medianPrice1000 { price currency } } } } }",
        "variables": { "q": query }
    })
    .to_string();
    let resp = run_curl(&[
        "-X",
        "POST",
        "-H",
        "Content-Type: application/json",
        "-H",
        &auth_header,
        "-d",
        &gql,
        "https://api.nexar.com/graphql",
    ])?;
    parse_octopart_response(&resp)
}

pub fn parse_octopart_response(json_str: &str) -> Result<Vec<SourcedPart>, String> {
    let v: serde_json::Value =
        serde_json::from_str(json_str).map_err(|e| format!("Octopart JSON parse error: {}", e))?;
    if let Some(errs) = v.get("errors").and_then(|e| e.as_array()) {
        if let Some(msg) = errs
            .first()
            .and_then(|e| e.get("message"))
            .and_then(|m| m.as_str())
        {
            if !msg.is_empty() {
                return Err(format!("Octopart API error: {}", msg));
            }
        }
    }
    let results = v
        .get("data")
        .and_then(|d| d.get("supSearchMpn"))
        .and_then(|s| s.get("results"))
        .and_then(|r| r.as_array())
        .cloned()
        .unwrap_or_default();
    let mut out = Vec::new();
    for r in results {
        if let Some(p) = r.get("part") {
            let mpn = p
                .get("mpn")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
            if mpn.is_empty() {
                continue;
            }
            out.push(SourcedPart {
                part_number: mpn,
                vendor: "Octopart / Nexar".into(),
                manufacturer: p
                    .get("manufacturer")
                    .and_then(|m| m.get("name"))
                    .and_then(|n| n.as_str())
                    .unwrap_or("Unknown")
                    .to_string(),
                description: p
                    .get("shortDescription")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_string(),
                unit_cost: p
                    .get("medianPrice1000")
                    .and_then(|m| m.get("price"))
                    .and_then(|pr| pr.as_f64()),
                currency: "USD".into(),
                stock: None,
                package_footprint: String::new(),
                datasheet_url: p
                    .get("bestDatasheet")
                    .and_then(|b| b.get("url"))
                    .and_then(|u| u.as_str())
                    .unwrap_or("")
                    .to_string(),
                product_url: String::new(),
            });
        }
    }
    Ok(out)
}

/// Query all configured suppliers (Octopart, Digi-Key, Mouser) for `query`.
pub fn search_all_enabled(
    creds: &SourcingCredentials,
    query: &str,
) -> (Vec<SourcedPart>, Vec<String>) {
    let mut parts = Vec::new();
    let mut notes = Vec::new();
    if query.trim().is_empty() {
        return (
            parts,
            vec!["Enter a part number or keyword to search.".into()],
        );
    }
    if !creds.has_any_key() {
        return (
            parts,
            vec!["No supplier API keys configured. Click 'Supplier API Keys' to add Octopart, Digi-Key, or Mouser keys.".into()],
        );
    }
    if !creds.octopart_token.trim().is_empty() {
        match search_octopart(&creds.octopart_token, query) {
            Ok(mut res) => {
                notes.push(format!("Octopart: {} parts", res.len()));
                parts.append(&mut res);
            }
            Err(e) => notes.push(format!("Octopart error: {}", e)),
        }
    }
    if !creds.digikey_client_id.trim().is_empty() && !creds.digikey_client_secret.trim().is_empty()
    {
        match search_digikey(
            &creds.digikey_client_id,
            &creds.digikey_client_secret,
            query,
        ) {
            Ok(mut res) => {
                notes.push(format!("Digi-Key: {} parts", res.len()));
                parts.append(&mut res);
            }
            Err(e) => notes.push(format!("Digi-Key error: {}", e)),
        }
    }
    if !creds.mouser_api_key.trim().is_empty() {
        match search_mouser(&creds.mouser_api_key, query) {
            Ok(mut res) => {
                notes.push(format!("Mouser: {} parts", res.len()));
                parts.append(&mut res);
            }
            Err(e) => notes.push(format!("Mouser error: {}", e)),
        }
    }
    (parts, notes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_mouser_response() {
        let sample = r#"{
            "SearchResults": {
                "Parts": [{
                    "ManufacturerPartNumber": "STM32F030R8T6",
                    "Manufacturer": "STMicroelectronics",
                    "Description": "ARM Cortex-M0 64KB Flash",
                    "AvailabilityInStock": "1,250",
                    "DataSheetUrl": "https://example.com/ds.pdf",
                    "ProductDetailUrl": "https://mouser.com/p/1",
                    "PriceBreaks": [{"Price": "$1.42"}]
                }]
            }
        }"#;
        let parts = parse_mouser_response(sample).unwrap();
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].part_number, "STM32F030R8T6");
        assert_eq!(parts[0].vendor, "Mouser Electronics");
        assert_eq!(parts[0].unit_cost, Some(1.42));
        assert_eq!(parts[0].stock, Some(1250));
    }

    #[test]
    fn test_parse_digikey_response() {
        let sample = r#"{
            "Products": [{
                "ManufacturerProductNumber": "RC0603FR-0710KL",
                "Manufacturer": {"Name": "Yageo"},
                "Description": {"ProductDescription": "RES 10K OHM 1% 1/10W 0603"},
                "UnitPrice": 0.1,
                "QuantityAvailable": 50000,
                "DatasheetUrl": "https://example.com/yageo.pdf",
                "ProductUrl": "https://digikey.com/p/1"
            }]
        }"#;
        let parts = parse_digikey_response(sample).unwrap();
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].vendor, "Digi-Key");
        assert_eq!(parts[0].manufacturer, "Yageo");
        assert_eq!(parts[0].unit_cost, Some(0.1));
    }

    #[test]
    fn test_parse_octopart_response() {
        let sample = r#"{
            "data": {
                "supSearchMpn": {
                    "results": [{
                        "part": {
                            "mpn": "ESP32-WROOM-32E",
                            "shortDescription": "WiFi + BT Module",
                            "manufacturer": {"name": "Espressif Systems"},
                            "bestDatasheet": {"url": "https://example.com/esp.pdf"},
                            "medianPrice1000": {"price": 2.95, "currency": "USD"}
                        }
                    }]
                }
            }
        }"#;
        let parts = parse_octopart_response(sample).unwrap();
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].vendor, "Octopart / Nexar");
        assert_eq!(parts[0].unit_cost, Some(2.95));
    }
}
