//! Engineering requirements with ID, description, acceptance limit, lifecycle
//! status, a simple block diagram, and trace links to stable component IDs and
//! known verification checks.
//!
//! The model is persisted as TOML (`requirements.toml`) and is deliberately
//! independent from the schematic renderer so it can be validated and tested in
//! isolation.

use crate::traceability::CheckRef;
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::HashSet;
use std::fmt;
use std::path::Path;
use thiserror::Error;

/// Stable identity of a schematic component across all project sheets.
///
/// Component IDs are only unique within one sheet, so every persisted link and
/// cross-sheet reference uses both the sheet ID and the component ID.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ComponentKey {
    pub sheet_id: String,
    pub component_id: usize,
}

impl ComponentKey {
    pub fn new(sheet_id: impl Into<String>, component_id: usize) -> Self {
        Self {
            sheet_id: sheet_id.into(),
            component_id,
        }
    }
}

impl fmt::Display for ComponentKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}#{}", self.sheet_id, self.component_id)
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum RawComponentKey {
    Key(ComponentKey),
    LegacyId(usize),
    Text(String),
}

fn parse_component_key(raw: RawComponentKey) -> Result<ComponentKey, String> {
    match raw {
        RawComponentKey::Key(key) => Ok(key),
        RawComponentKey::LegacyId(component_id) => Ok(ComponentKey::new("sheet_1", component_id)),
        RawComponentKey::Text(text) => {
            let trimmed = text.trim();
            if let Ok(component_id) = trimmed.parse::<usize>() {
                return Ok(ComponentKey::new("sheet_1", component_id));
            }
            let mut parts = trimmed.rsplitn(2, ['#', ':']);
            let id_text = parts.next().unwrap_or("");
            let sheet_id = parts.next().unwrap_or("sheet_1").trim();
            let component_id = id_text
                .trim()
                .parse::<usize>()
                .map_err(|_| format!("invalid component link '{text}'"))?;
            let sheet_id = if sheet_id.is_empty() {
                "sheet_1"
            } else {
                sheet_id
            };
            Ok(ComponentKey::new(sheet_id, component_id))
        }
    }
}

fn deserialize_component_keys<'de, D>(deserializer: D) -> Result<Vec<ComponentKey>, D::Error>
where
    D: Deserializer<'de>,
{
    let raw = Vec::<RawComponentKey>::deserialize(deserializer)?;
    raw.into_iter()
        .map(parse_component_key)
        .collect::<Result<Vec<_>, _>>()
        .map_err(serde::de::Error::custom)
}

/// Lifecycle state of a requirement (not the result of running a check).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RequirementStatus {
    #[default]
    #[serde(alias = "Draft", alias = "DRAFT")]
    Draft,
    #[serde(alias = "Approved", alias = "APPROVED")]
    Approved,
    #[serde(alias = "Implemented", alias = "IMPLEMENTED")]
    Implemented,
    #[serde(alias = "Verified", alias = "VERIFIED")]
    Verified,
    #[serde(alias = "Deferred", alias = "DEFERRED")]
    Deferred,
}

impl RequirementStatus {
    pub const ALL: [Self; 5] = [
        Self::Draft,
        Self::Approved,
        Self::Implemented,
        Self::Verified,
        Self::Deferred,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Draft => "Draft",
            Self::Approved => "Approved",
            Self::Implemented => "Implemented",
            Self::Verified => "Verified",
            Self::Deferred => "Deferred",
        }
    }
}

impl std::fmt::Display for RequirementStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

impl std::str::FromStr for RequirementStatus {
    type Err = RequirementError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().as_str() {
            "draft" => Ok(Self::Draft),
            "approved" => Ok(Self::Approved),
            "implemented" => Ok(Self::Implemented),
            "verified" => Ok(Self::Verified),
            "deferred" => Ok(Self::Deferred),
            other => Err(RequirementError::InvalidStatus(other.to_string())),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockNode {
    pub id: String,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockConnection {
    pub from: String,
    pub to: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// A small, explicit block diagram made of labelled blocks and directed links.
/// It is intentionally simple (no coordinates) so it round-trips cleanly in
/// TOML and renders as deterministic text in the UI and tests.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct BlockDiagram {
    #[serde(default)]
    pub blocks: Vec<BlockNode>,
    #[serde(default)]
    pub connections: Vec<BlockConnection>,
}

impl BlockDiagram {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_empty(&self) -> bool {
        self.blocks.is_empty()
    }

    pub fn add_block(
        &mut self,
        id: impl Into<String>,
        label: impl Into<String>,
    ) -> Result<(), RequirementError> {
        let id = id.into().trim().to_string();
        let label = label.into().trim().to_string();
        if id.is_empty() {
            return Err(RequirementError::InvalidDiagram(
                "block id must not be empty".into(),
            ));
        }
        if label.is_empty() {
            return Err(RequirementError::InvalidDiagram(format!(
                "block '{id}' must have a label"
            )));
        }
        if self.blocks.iter().any(|b| b.id == id) {
            return Err(RequirementError::InvalidDiagram(format!(
                "duplicate block id '{id}'"
            )));
        }
        self.blocks.push(BlockNode { id, label });
        Ok(())
    }

    pub fn connect(
        &mut self,
        from: impl Into<String>,
        to: impl Into<String>,
        label: Option<String>,
    ) -> Result<(), RequirementError> {
        let from = from.into().trim().to_string();
        let to = to.into().trim().to_string();
        if !self.blocks.iter().any(|b| b.id == from) {
            return Err(RequirementError::InvalidDiagram(format!(
                "connection source block '{from}' does not exist"
            )));
        }
        if !self.blocks.iter().any(|b| b.id == to) {
            return Err(RequirementError::InvalidDiagram(format!(
                "connection target block '{to}' does not exist"
            )));
        }
        let label = label
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        self.connections.push(BlockConnection { from, to, label });
        Ok(())
    }

    pub fn remove_block(&mut self, id: &str) {
        self.blocks.retain(|b| b.id != id);
        self.connections.retain(|c| c.from != id && c.to != id);
    }

    pub fn validate(&self) -> Result<(), RequirementError> {
        let mut ids = HashSet::new();
        for block in &self.blocks {
            if block.id.trim().is_empty() {
                return Err(RequirementError::InvalidDiagram(
                    "block id must not be empty".into(),
                ));
            }
            if block.label.trim().is_empty() {
                return Err(RequirementError::InvalidDiagram(format!(
                    "block '{}' must have a label",
                    block.id
                )));
            }
            if !ids.insert(block.id.as_str()) {
                return Err(RequirementError::InvalidDiagram(format!(
                    "duplicate block id '{}'",
                    block.id
                )));
            }
        }
        for connection in &self.connections {
            if !ids.contains(connection.from.as_str()) {
                return Err(RequirementError::InvalidDiagram(format!(
                    "connection source block '{}' does not exist",
                    connection.from
                )));
            }
            if !ids.contains(connection.to.as_str()) {
                return Err(RequirementError::InvalidDiagram(format!(
                    "connection target block '{}' does not exist",
                    connection.to
                )));
            }
        }
        Ok(())
    }

    /// Deterministic ASCII representation used by the requirements panel and
    /// by tests; blocks that are not part of a connection still appear.
    pub fn render_ascii(&self) -> String {
        if self.blocks.is_empty() {
            return "(no block diagram)".into();
        }
        let label_of = |id: &str| -> String {
            self.blocks
                .iter()
                .find(|b| b.id == id)
                .map(|b| b.label.clone())
                .unwrap_or_else(|| id.to_string())
        };
        let mut lines = Vec::new();
        let mut connected_blocks = HashSet::new();
        for connection in &self.connections {
            connected_blocks.insert(connection.from.as_str());
            connected_blocks.insert(connection.to.as_str());
            let edge = match connection.label.as_deref() {
                Some(label) if !label.is_empty() => format!(" --({label})--> "),
                _ => " --> ".into(),
            };
            lines.push(format!(
                "[{}]{}[{}]",
                label_of(&connection.from),
                edge,
                label_of(&connection.to)
            ));
        }
        for block in &self.blocks {
            if !connected_blocks.contains(block.id.as_str()) {
                lines.push(format!("[{}]", block.label));
            }
        }
        lines.join("\n")
    }
}

/// One engineering requirement.
///
/// `linked_components` contains stable sheet-scoped component keys
/// (`sheet_id` + `SchematicComponent::id`), not reference designators, so
/// renaming `R1` to `R5` does not break a link and components with the same
/// numeric ID on different sheets remain distinct. `linked_checks` contains
/// structured `CheckRef`s from the real check/test catalog; arbitrary free
/// text is not accepted as a verified check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Requirement {
    pub id: String,
    pub description: String,
    /// Measurable acceptance limit / criterion, e.g. `<= 100 mA @ 3.3 V`.
    pub limit: String,
    #[serde(default)]
    pub status: RequirementStatus,
    #[serde(default)]
    pub block_diagram: BlockDiagram,
    #[serde(default, deserialize_with = "deserialize_component_keys")]
    pub linked_components: Vec<ComponentKey>,
    #[serde(default)]
    pub linked_checks: Vec<CheckRef>,
}

impl Requirement {
    pub fn new(
        id: impl Into<String>,
        description: impl Into<String>,
        limit: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into().trim().to_string(),
            description: description.into().trim().to_string(),
            limit: limit.into().trim().to_string(),
            status: RequirementStatus::Draft,
            block_diagram: BlockDiagram::default(),
            linked_components: Vec::new(),
            linked_checks: Vec::new(),
        }
    }

    pub fn with_status(mut self, status: RequirementStatus) -> Self {
        self.status = status;
        self
    }

    pub fn with_block_diagram(mut self, block_diagram: BlockDiagram) -> Self {
        self.block_diagram = block_diagram;
        self
    }

    /// Link a stable sheet-scoped component key. Returns `true` when a new
    /// link was added.
    pub fn link_component(&mut self, key: ComponentKey) -> bool {
        if self.linked_components.contains(&key) {
            return false;
        }
        self.linked_components.push(key);
        true
    }

    pub fn unlink_component(&mut self, key: &ComponentKey) -> bool {
        let before = self.linked_components.len();
        self.linked_components.retain(|linked| linked != key);
        self.linked_components.len() != before
    }

    /// Link a structured check/test reference. Returns `true` when added.
    pub fn link_check(&mut self, check: CheckRef) -> bool {
        if self.linked_checks.contains(&check) {
            return false;
        }
        self.linked_checks.push(check);
        true
    }

    pub fn unlink_check(&mut self, check: &CheckRef) -> bool {
        let before = self.linked_checks.len();
        self.linked_checks.retain(|c| c != check);
        self.linked_checks.len() != before
    }

    pub fn validate(&self) -> Result<(), RequirementError> {
        let id = self.id.trim();
        if id.is_empty() {
            return Err(RequirementError::EmptyId);
        }
        if self.description.trim().is_empty() {
            return Err(RequirementError::EmptyDescription(id.to_string()));
        }
        if self.limit.trim().is_empty() {
            return Err(RequirementError::EmptyLimit(id.to_string()));
        }
        self.block_diagram.validate()?;
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct RequirementPlan {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub requirements: Vec<Requirement>,
}

impl RequirementPlan {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            requirements: Vec::new(),
        }
    }

    pub fn validate(&self) -> Result<(), RequirementError> {
        let mut ids = HashSet::new();
        for requirement in &self.requirements {
            requirement.validate()?;
            let id = requirement.id.trim();
            if !ids.insert(id.to_string()) {
                return Err(RequirementError::DuplicateId(id.to_string()));
            }
        }
        Ok(())
    }

    pub fn add_requirement(&mut self, requirement: Requirement) -> Result<(), RequirementError> {
        requirement.validate()?;
        let id = requirement.id.trim();
        if self.requirements.iter().any(|r| r.id.trim() == id) {
            return Err(RequirementError::DuplicateId(id.to_string()));
        }
        self.requirements.push(requirement);
        Ok(())
    }

    pub fn remove_requirement(&mut self, id: &str) -> Option<Requirement> {
        let idx = self.requirements.iter().position(|r| r.id == id)?;
        Some(self.requirements.remove(idx))
    }

    pub fn requirement(&self, id: &str) -> Option<&Requirement> {
        self.requirements.iter().find(|r| r.id == id)
    }

    pub fn requirement_mut(&mut self, id: &str) -> Option<&mut Requirement> {
        self.requirements.iter_mut().find(|r| r.id == id)
    }

    pub fn link_component(&mut self, requirement_id: &str, key: ComponentKey) -> bool {
        self.requirement_mut(requirement_id)
            .map(|r| r.link_component(key))
            .unwrap_or(false)
    }

    pub fn unlink_component(&mut self, requirement_id: &str, key: &ComponentKey) -> bool {
        self.requirement_mut(requirement_id)
            .map(|r| r.unlink_component(key))
            .unwrap_or(false)
    }

    pub fn link_check(&mut self, requirement_id: &str, check: CheckRef) -> bool {
        self.requirement_mut(requirement_id)
            .map(|r| r.link_check(check))
            .unwrap_or(false)
    }

    pub fn unlink_check(&mut self, requirement_id: &str, check: &CheckRef) -> bool {
        self.requirement_mut(requirement_id)
            .map(|r| r.unlink_check(check))
            .unwrap_or(false)
    }

    /// Suggest the next free `REQ-NNN` identifier.
    pub fn suggest_next_id(&self) -> String {
        let max = self
            .requirements
            .iter()
            .filter_map(|r| r.id.trim().strip_prefix("REQ-"))
            .filter_map(|suffix| suffix.parse::<u32>().ok())
            .max()
            .unwrap_or(0);
        format!("REQ-{:03}", max + 1)
    }

    pub fn to_toml_string(&self) -> Result<String, RequirementError> {
        self.validate()?;
        toml::to_string_pretty(self).map_err(|e| RequirementError::Serialize(e.to_string()))
    }

    pub fn from_toml_str(text: &str) -> Result<Self, RequirementError> {
        let plan: Self =
            toml::from_str(text).map_err(|e| RequirementError::Parse(e.to_string()))?;
        plan.validate()?;
        Ok(plan)
    }

    pub fn save_to_path(&self, path: &Path) -> Result<(), RequirementError> {
        let text = self.to_toml_string()?;
        std::fs::write(path, text).map_err(|e| RequirementError::Io(e.to_string()))
    }

    pub fn load_from_path(path: &Path) -> Result<Self, RequirementError> {
        let text =
            std::fs::read_to_string(path).map_err(|e| RequirementError::Io(e.to_string()))?;
        Self::from_toml_str(&text)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum RequirementError {
    #[error("requirement id must not be empty")]
    EmptyId,
    #[error("duplicate requirement id '{0}'")]
    DuplicateId(String),
    #[error("requirement '{0}' must have a description")]
    EmptyDescription(String),
    #[error("requirement '{0}' must have an acceptance limit")]
    EmptyLimit(String),
    #[error("invalid block diagram: {0}")]
    InvalidDiagram(String),
    #[error("unknown requirement status '{0}'")]
    InvalidStatus(String),
    #[error("failed to parse requirements TOML: {0}")]
    Parse(String),
    #[error("failed to serialize requirements TOML: {0}")]
    Serialize(String),
    #[error("requirements file I/O error: {0}")]
    Io(String),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::traceability::CheckRef;

    fn sample_diagram() -> BlockDiagram {
        let mut diagram = BlockDiagram::new();
        diagram.add_block("sensor", "Sensor").unwrap();
        diagram.add_block("mcu", "STM32F401").unwrap();
        diagram
            .connect("sensor", "mcu", Some("I2C1".into()))
            .unwrap();
        diagram
    }

    #[test]
    fn toml_roundtrip_preserves_requirement_fields_and_links() {
        let mut req = Requirement::new(
            "REQ-001",
            "Measure supply current in low-power mode",
            "<= 15 mA @ 3.3 V, 25 C",
        )
        .with_status(RequirementStatus::Approved)
        .with_block_diagram(sample_diagram());
        req.link_component(ComponentKey::new("sheet_1", 7));
        req.link_component(ComponentKey::new("sheet_1", 11));
        assert!(
            !req.link_component(ComponentKey::new("sheet_1", 7)),
            "duplicate component link ignored"
        );
        req.link_check(CheckRef::erc("ERC-008"));
        req.link_check(CheckRef::validation("Voltage Divider"));
        assert!(!req.link_check(CheckRef::erc("ERC-008")));

        let mut plan = RequirementPlan::new("Sensor Node Requirements");
        plan.add_requirement(req).unwrap();

        let toml_text = plan.to_toml_string().unwrap();
        assert!(toml_text.contains("REQ-001"));
        assert!(toml_text.contains("I2C1"));
        assert!(toml_text.contains("ERC-008"));

        let parsed = RequirementPlan::from_toml_str(&toml_text).unwrap();
        assert_eq!(parsed, plan);
        let parsed_req = parsed.requirement("REQ-001").unwrap();
        assert_eq!(parsed_req.status, RequirementStatus::Approved);
        assert_eq!(parsed_req.limit, "<= 15 mA @ 3.3 V, 25 C");
        assert_eq!(
            parsed_req.linked_components,
            vec![
                ComponentKey::new("sheet_1", 7),
                ComponentKey::new("sheet_1", 11)
            ]
        );
        assert_eq!(
            parsed_req.linked_checks,
            vec![
                CheckRef::erc("ERC-008"),
                CheckRef::validation("Voltage Divider")
            ]
        );
        assert_eq!(
            parsed_req.block_diagram.render_ascii(),
            "[Sensor] --(I2C1)--> [STM32F401]"
        );
    }

    #[test]
    fn rejects_empty_duplicate_and_invalid_requirement_data() {
        let mut plan = RequirementPlan::new("Validation");
        assert_eq!(
            plan.add_requirement(Requirement::new("", "desc", "limit")),
            Err(RequirementError::EmptyId)
        );
        assert_eq!(
            plan.add_requirement(Requirement::new("REQ-1", " ", "limit")),
            Err(RequirementError::EmptyDescription("REQ-1".into()))
        );
        assert_eq!(
            plan.add_requirement(Requirement::new("REQ-1", "desc", "  ")),
            Err(RequirementError::EmptyLimit("REQ-1".into()))
        );
        plan.add_requirement(Requirement::new("REQ-1", "first", "<= 1 V"))
            .unwrap();
        assert_eq!(
            plan.add_requirement(Requirement::new("REQ-1", "second", "<= 2 V")),
            Err(RequirementError::DuplicateId("REQ-1".into()))
        );
        assert_eq!(
            "bogus".parse::<RequirementStatus>(),
            Err(RequirementError::InvalidStatus("bogus".into()))
        );
        assert_eq!(
            "approved".parse::<RequirementStatus>().unwrap(),
            RequirementStatus::Approved
        );
    }

    #[test]
    fn block_diagram_validates_nodes_and_connections() {
        let mut diagram = BlockDiagram::new();
        assert!(diagram.add_block("", "No id").is_err());
        assert!(diagram.add_block("a", "  ").is_err());
        diagram.add_block("a", "Block A").unwrap();
        assert!(diagram.add_block("a", "Duplicate").is_err());
        assert!(diagram.connect("a", "missing", None).is_err());
        diagram.add_block("b", "Block B").unwrap();
        diagram.connect("a", "b", None).unwrap();
        assert_eq!(diagram.render_ascii(), "[Block A] --> [Block B]");

        let mut bad = sample_diagram();
        bad.connections[0].to = "missing".into();
        assert!(bad.validate().is_err());
        assert!(RequirementPlan::from_toml_str(
            "title = \"Bad\"\n[[requirements]]\nid = \"REQ-1\"\ndescription = \"x\"\nlimit = \"y\"\nstatus = \"invalid\"\n"
        )
        .is_err());
    }

    #[test]
    fn unconnected_blocks_render_and_remove_cleans_links() {
        let mut diagram = BlockDiagram::new();
        diagram.add_block("a", "Power").unwrap();
        diagram.add_block("b", "MCU").unwrap();
        diagram.add_block("c", "Debug").unwrap();
        diagram.connect("a", "b", Some("3V3".into())).unwrap();
        assert_eq!(diagram.render_ascii(), "[Power] --(3V3)--> [MCU]\n[Debug]");
        diagram.remove_block("a");
        assert_eq!(diagram.connections.len(), 0);
        assert_eq!(diagram.blocks.len(), 2);
        assert_eq!(BlockDiagram::new().render_ascii(), "(no block diagram)");
    }

    #[test]
    fn plan_link_helpers_and_persistence_to_disk() {
        let mut plan = RequirementPlan::new("Persisted Plan");
        plan.add_requirement(Requirement::new("REQ-001", "Reset timing", ">= 100 us"))
            .unwrap();
        assert_eq!(plan.suggest_next_id(), "REQ-002");
        let key = ComponentKey::new("sheet_2", 42);
        assert!(plan.link_component("REQ-001", key.clone()));
        assert!(!plan.link_component("REQ-001", key.clone()));
        assert!(plan.link_check("REQ-001", CheckRef::erc("ERC-006")));
        assert!(!plan.unlink_component("REQ-001", &ComponentKey::new("sheet_1", 42)));
        assert!(plan.unlink_check("REQ-001", &CheckRef::erc("ERC-006")));
        assert!(!plan.unlink_check("missing", &CheckRef::erc("ERC-006")));

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("requirements.toml");
        plan.save_to_path(&path).unwrap();
        let loaded = RequirementPlan::load_from_path(&path).unwrap();
        assert_eq!(loaded, plan);
        assert_eq!(
            loaded.requirement("REQ-001").unwrap().linked_components,
            vec![key]
        );
        assert!(RequirementPlan::load_from_path(&dir.path().join("nope.toml")).is_err());

        // Legacy numeric links resolve onto the default sheet.
        let legacy = RequirementPlan::from_toml_str(
            "title = \"Legacy\"\n[[requirements]]\nid = \"REQ-001\"\ndescription = \"d\"\nlimit = \"l\"\nlinked_components = [7]\n",
        )
        .unwrap();
        assert_eq!(
            legacy.requirement("REQ-001").unwrap().linked_components,
            vec![ComponentKey::new("sheet_1", 7)]
        );

        plan.remove_requirement("REQ-001");
        assert!(plan.requirements.is_empty());
        assert_eq!(plan.suggest_next_id(), "REQ-001");
    }

    #[test]
    fn requirement_status_display_and_serde_aliases() {
        #[derive(Serialize, Deserialize)]
        struct Wrapper {
            status: RequirementStatus,
        }
        for status in RequirementStatus::ALL {
            let text = toml::to_string(&Wrapper { status }).unwrap();
            let parsed: Wrapper = toml::from_str(&text).unwrap();
            assert_eq!(parsed.status, status);
            assert_eq!(status.to_string(), status.label());
        }
        let parsed: Wrapper = toml::from_str("status = \"Approved\"").unwrap();
        assert_eq!(parsed.status, RequirementStatus::Approved);
        let parsed: Wrapper = toml::from_str("status = \"VERIFIED\"").unwrap();
        assert_eq!(parsed.status, RequirementStatus::Verified);
    }
}
