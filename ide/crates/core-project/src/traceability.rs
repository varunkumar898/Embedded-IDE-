//! Requirements traceability: stable component-ID links, a catalog of real
//! checks/tests (ERC rules and known-answer validation cases), and per-design
//! revision check run status.
//!
//! Linked check status is explicitly separate from requirement lifecycle
//! status. A check starts as `not run`, becomes `passed` or `failed` when it is
//! actually executed, and resets to `not run` whenever the design revision
//! changes.

use crate::requirements::{Requirement, RequirementPlan};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::fmt;

/// Where a check comes from. Only real catalogued checks can resolve.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckKind {
    ErcRule,
    ValidationCase,
    FirmwareTest,
}

impl CheckKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::ErcRule => "ERC",
            Self::ValidationCase => "Validation",
            Self::FirmwareTest => "Firmware Test",
        }
    }
}

/// A structured reference to a check. Free-form text is never a `CheckRef`, so
/// arbitrary strings cannot be mistaken for verified checks.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct CheckRef {
    pub kind: CheckKind,
    pub id: String,
}

impl CheckRef {
    pub fn new(kind: CheckKind, id: impl Into<String>) -> Self {
        Self {
            kind,
            id: id.into().trim().to_string(),
        }
    }

    pub fn erc(id: impl Into<String>) -> Self {
        Self::new(CheckKind::ErcRule, id)
    }

    pub fn validation(case_name: impl Into<String>) -> Self {
        Self::new(CheckKind::ValidationCase, case_name)
    }

    pub fn firmware_test(id: impl Into<String>) -> Self {
        Self::new(CheckKind::FirmwareTest, id)
    }

    pub fn key(&self) -> String {
        format!("{}:{}", self.kind.label(), self.id)
    }
}

impl fmt::Display for CheckRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.key())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckDescriptor {
    pub reference: CheckRef,
    pub title: String,
    pub description: String,
}

/// Catalog of checks that actually exist in this build. ERC rules come from
/// the electrical rules engine and validation cases from
/// `CircuitValidator::run_all()`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CheckCatalog {
    descriptors: Vec<CheckDescriptor>,
}

impl CheckCatalog {
    pub fn builtin() -> Self {
        let mut catalog = Self::default();
        for (id, title, description) in [
            (
                "ERC-001",
                "Output Conflict",
                "Two or more output/power-output pins drive the same net.",
            ),
            (
                "ERC-002",
                "Unpowered IC",
                "An IC has no supply pin connected to a valid power source.",
            ),
            (
                "ERC-003",
                "Unconnected Required Pin",
                "A required IC pin is not connected to any net.",
            ),
            (
                "ERC-004",
                "NoConnect Pin Wired",
                "A pin marked NoConnect is wired to another pin.",
            ),
            (
                "ERC-005",
                "Unused MCU I/O",
                "An MCU I/O pin is left unconnected (warning).",
            ),
            (
                "ERC-006",
                "Missing Ground Reference",
                "No ground reference exists in the schematic.",
            ),
            (
                "ERC-007",
                "Duplicate Reference Designator",
                "Two components share the same reference designator.",
            ),
            (
                "ERC-008",
                "Missing Footprint",
                "A real component has no footprint assignment.",
            ),
            (
                "ERC-009",
                "Missing Decoupling",
                "A supply net has fewer decoupling capacitors than connected supply pins (warning).",
            ),
            (
                "ERC-010",
                "Missing Pull-Up",
                "An open-collector/open-drain or I2C net has no pull-up resistor to a supply rail (warning).",
            ),
        ] {
            catalog.add(CheckDescriptor {
                reference: CheckRef::erc(id),
                title: title.into(),
                description: description.into(),
            });
        }
        for (case_name, description) in [
            (
                "Voltage Divider",
                "Textbook voltage divider operating point.",
            ),
            ("RC Low-Pass Filter", "RC low-pass filter cutoff frequency."),
            (
                "LED + Series Resistor",
                "LED forward current with series resistor.",
            ),
            (
                "RC Transient Time Constant",
                "RC charging curve time constant.",
            ),
            (
                "Current Probe (Ammeter)",
                "Ideal current probe measuring divider current.",
            ),
            (
                "Resistor Parameter Edit",
                "Edited resistor value reflected in simulation.",
            ),
        ] {
            catalog.add(CheckDescriptor {
                reference: CheckRef::validation(case_name),
                title: case_name.into(),
                description: description.into(),
            });
        }
        catalog
    }

    pub fn add(&mut self, descriptor: CheckDescriptor) {
        if !self.contains(&descriptor.reference) {
            self.descriptors.push(descriptor);
        }
    }

    pub fn contains(&self, reference: &CheckRef) -> bool {
        self.descriptors.iter().any(|d| &d.reference == reference)
    }

    pub fn get(&self, reference: &CheckRef) -> Option<&CheckDescriptor> {
        self.descriptors.iter().find(|d| &d.reference == reference)
    }

    pub fn descriptors(&self) -> &[CheckDescriptor] {
        &self.descriptors
    }

    pub fn erc_descriptors(&self) -> impl Iterator<Item = &CheckDescriptor> {
        self.descriptors
            .iter()
            .filter(|d| d.reference.kind == CheckKind::ErcRule)
    }

    pub fn validation_descriptors(&self) -> impl Iterator<Item = &CheckDescriptor> {
        self.descriptors
            .iter()
            .filter(|d| d.reference.kind == CheckKind::ValidationCase)
    }

    /// Parse a user-entered check name into a catalog reference. Arbitrary
    /// text that is not in the catalog is rejected.
    pub fn resolve_text(&self, text: &str) -> Option<&CheckRef> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return None;
        }
        let lower = trimmed.to_ascii_lowercase();
        self.descriptors.iter().map(|d| &d.reference).find(|r| {
            r.id.eq_ignore_ascii_case(trimmed)
                || r.key().eq_ignore_ascii_case(trimmed)
                || match r.kind {
                    CheckKind::ErcRule => lower == format!("erc-{}", r.id),
                    CheckKind::ValidationCase => lower == r.id.to_ascii_lowercase(),
                    CheckKind::FirmwareTest => false,
                }
        })
    }
}

/// Result of actually executing a linked check in the current design revision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckRunStatus {
    #[default]
    NotRun,
    Passed,
    Failed,
}

impl CheckRunStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::NotRun => "not run",
            Self::Passed => "passed",
            Self::Failed => "failed",
        }
    }

    pub fn is_run(self) -> bool {
        !matches!(self, Self::NotRun)
    }
}

impl fmt::Display for CheckRunStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// Snapshot of a schematic component used for link resolution. Only the stable
/// `id` is persisted in links; `ref_des` is read fresh at display time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesignComponent {
    pub id: usize,
    pub ref_des: String,
    pub kind_name: String,
}

impl DesignComponent {
    pub fn label(&self) -> String {
        if self.kind_name.trim().is_empty() {
            self.ref_des.clone()
        } else {
            format!("{} ({})", self.ref_des, self.kind_name)
        }
    }
}

/// Per-design-revision check run state.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TraceabilityState {
    design_revision: Option<String>,
    runs: BTreeMap<CheckRef, CheckRunStatus>,
}

impl TraceabilityState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn design_revision(&self) -> Option<&str> {
        self.design_revision.as_deref()
    }

    /// Bind recorded results to the current design revision. Returns `true`
    /// when the revision changed, in which case all recorded statuses are
    /// cleared back to `not run`.
    pub fn sync_design_revision(&mut self, revision: &str) -> bool {
        match &self.design_revision {
            Some(current) if current == revision => false,
            Some(_) => {
                self.design_revision = Some(revision.to_string());
                self.runs.clear();
                true
            }
            None => {
                self.design_revision = Some(revision.to_string());
                false
            }
        }
    }

    pub fn record(&mut self, check: CheckRef, passed: bool) {
        self.runs.insert(
            check,
            if passed {
                CheckRunStatus::Passed
            } else {
                CheckRunStatus::Failed
            },
        );
    }

    pub fn record_validation_result(&mut self, case_name: &str, passed: bool) -> CheckRef {
        let reference = CheckRef::validation(case_name);
        self.record(reference.clone(), passed);
        reference
    }

    /// Record a full ERC run. Every catalogued ERC rule is marked `passed`
    /// unless its id appears in `failed_rule_ids`; rules never included in the
    /// run are not marked passed.
    pub fn record_erc_run<'a, I>(&mut self, catalog: &CheckCatalog, failed_rule_ids: I)
    where
        I: IntoIterator<Item = &'a str>,
    {
        let failed: HashSet<&str> = failed_rule_ids.into_iter().collect();
        for descriptor in catalog.erc_descriptors() {
            let passed = !failed.contains(descriptor.reference.id.as_str());
            self.record(descriptor.reference.clone(), passed);
        }
    }

    pub fn status_of(&self, check: &CheckRef) -> CheckRunStatus {
        self.runs.get(check).copied().unwrap_or_default()
    }

    pub fn recorded_runs(&self) -> &BTreeMap<CheckRef, CheckRunStatus> {
        &self.runs
    }

    pub fn clear(&mut self) {
        self.runs.clear();
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedComponentLink {
    pub component_id: usize,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedCheckLink {
    pub reference: CheckRef,
    pub title: String,
    pub status: CheckRunStatus,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DanglingKind {
    Component(usize),
    Check(CheckRef),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DanglingLink {
    pub requirement_id: String,
    pub kind: DanglingKind,
}

/// Traceability view of one requirement, with links resolved against the
/// current design and check catalog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequirementTrace {
    pub requirement: Requirement,
    pub components: Vec<ResolvedComponentLink>,
    pub checks: Vec<ResolvedCheckLink>,
    /// True when the requirement has no component and no check links at all.
    pub unlinked: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TraceabilityReport {
    pub traces: Vec<RequirementTrace>,
    pub dangling_links: Vec<DanglingLink>,
    pub unlinked_requirements: Vec<String>,
    /// Requirements that are linked but have at least one unresolved link.
    pub incomplete_requirements: Vec<String>,
}

impl TraceabilityReport {
    pub fn dangling_component_ids(&self) -> Vec<(String, usize)> {
        self.dangling_links
            .iter()
            .filter_map(|d| match &d.kind {
                DanglingKind::Component(id) => Some((d.requirement_id.clone(), *id)),
                DanglingKind::Check(_) => None,
            })
            .collect()
    }

    pub fn dangling_checks(&self) -> Vec<(String, CheckRef)> {
        self.dangling_links
            .iter()
            .filter_map(|d| match &d.kind {
                DanglingKind::Check(check) => Some((d.requirement_id.clone(), check.clone())),
                DanglingKind::Component(_) => None,
            })
            .collect()
    }

    pub fn trace_for(&self, requirement_id: &str) -> Option<&RequirementTrace> {
        self.traces
            .iter()
            .find(|t| t.requirement.id == requirement_id)
    }
}

/// Resolve a requirement plan against the current design components, check
/// catalog, and run state. Links are resolved by stable component ID, so
/// renaming a component's reference designator updates only the display label.
pub fn build_report(
    plan: &RequirementPlan,
    design: &[DesignComponent],
    catalog: &CheckCatalog,
    state: &TraceabilityState,
) -> TraceabilityReport {
    let by_id: BTreeMap<usize, &DesignComponent> = design.iter().map(|c| (c.id, c)).collect();
    let mut report = TraceabilityReport::default();

    for requirement in &plan.requirements {
        let mut resolved_components = Vec::new();
        let mut seen_components = HashSet::new();
        for component_id in &requirement.linked_components {
            if !seen_components.insert(*component_id) {
                continue;
            }
            match by_id.get(component_id) {
                Some(component) => resolved_components.push(ResolvedComponentLink {
                    component_id: *component_id,
                    label: component.label(),
                }),
                None => report.dangling_links.push(DanglingLink {
                    requirement_id: requirement.id.clone(),
                    kind: DanglingKind::Component(*component_id),
                }),
            }
        }

        let mut resolved_checks = Vec::new();
        let mut seen_checks = HashSet::new();
        for reference in &requirement.linked_checks {
            if !seen_checks.insert(reference.clone()) {
                continue;
            }
            match catalog.get(reference) {
                Some(descriptor) => resolved_checks.push(ResolvedCheckLink {
                    reference: reference.clone(),
                    title: descriptor.title.clone(),
                    status: state.status_of(reference),
                }),
                None => report.dangling_links.push(DanglingLink {
                    requirement_id: requirement.id.clone(),
                    kind: DanglingKind::Check(reference.clone()),
                }),
            }
        }

        let unlinked =
            requirement.linked_components.is_empty() && requirement.linked_checks.is_empty();
        if unlinked {
            report.unlinked_requirements.push(requirement.id.clone());
        } else {
            let has_dangling = resolved_components.len() != requirement.linked_components.len()
                || resolved_checks.len() != requirement.linked_checks.len();
            if has_dangling {
                report.incomplete_requirements.push(requirement.id.clone());
            }
        }

        report.traces.push(RequirementTrace {
            requirement: requirement.clone(),
            components: resolved_components,
            checks: resolved_checks,
            unlinked,
        });
    }

    report
}

/// Deterministic fingerprint over serialized design state (schematic sheets
/// and PCB board). Pass the JSON serialization of each design part.
pub fn design_revision_fingerprint(parts: &[String]) -> String {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::hash::DefaultHasher::new();
    for part in parts {
        part.hash(&mut hasher);
    }
    format!("{:016x}", hasher.finish())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::requirements::{Requirement, RequirementStatus};

    fn design_with_resistor(ref_des: &str) -> Vec<DesignComponent> {
        vec![DesignComponent {
            id: 7,
            ref_des: ref_des.into(),
            kind_name: "Resistor".into(),
        }]
    }

    fn plan_linking(component_id: usize, checks: Vec<CheckRef>) -> RequirementPlan {
        let mut plan = RequirementPlan::new("Trace Test");
        let mut req = Requirement::new("REQ-001", "Divider output", "3.3 V +/- 2%");
        req.link_component(component_id);
        for check in checks {
            req.link_check(check);
        }
        plan.add_requirement(req).unwrap();
        plan
    }

    #[test]
    fn builtin_catalog_contains_only_real_checks() {
        let catalog = CheckCatalog::builtin();
        assert_eq!(catalog.erc_descriptors().count(), 10);
        assert_eq!(catalog.validation_descriptors().count(), 6);
        assert!(catalog.contains(&CheckRef::erc("ERC-001")));
        assert!(catalog.contains(&CheckRef::erc("ERC-010")));
        assert!(!catalog.contains(&CheckRef::erc("ERC-011")));
        assert!(catalog.contains(&CheckRef::validation("Voltage Divider")));
        assert!(!catalog.contains(&CheckRef::validation("Circuit Works")));
        assert!(!catalog.contains(&CheckRef::firmware_test("test_anything")));

        assert_eq!(catalog.resolve_text("ERC-008").unwrap().id, "ERC-008");
        assert_eq!(
            catalog.resolve_text("voltage divider").unwrap().kind,
            CheckKind::ValidationCase
        );
        assert!(catalog.resolve_text("this is not a real check").is_none());
        assert!(catalog.resolve_text("  ").is_none());
    }

    #[test]
    fn component_links_use_stable_id_and_survive_ref_des_rename() {
        let catalog = CheckCatalog::builtin();
        let state = TraceabilityState::new();
        let plan = plan_linking(7, vec![CheckRef::erc("ERC-008")]);

        let before = build_report(&plan, &design_with_resistor("R1"), &catalog, &state);
        let trace = before.trace_for("REQ-001").unwrap();
        assert_eq!(trace.components[0].component_id, 7);
        assert_eq!(trace.components[0].label, "R1 (Resistor)");
        assert!(before.dangling_links.is_empty());
        assert!(!trace.unlinked);

        let after = build_report(&plan, &design_with_resistor("R5"), &catalog, &state);
        let trace = after.trace_for("REQ-001").unwrap();
        assert_eq!(trace.components[0].component_id, 7);
        assert_eq!(trace.components[0].label, "R5 (Resistor)");
        assert!(after.dangling_links.is_empty());
        assert_eq!(
            plan.requirement("REQ-001").unwrap().linked_components,
            vec![7]
        );

        let removed = build_report(&plan, &[], &catalog, &state);
        assert_eq!(
            removed.dangling_component_ids(),
            vec![("REQ-001".into(), 7)]
        );
        assert_eq!(removed.incomplete_requirements, vec!["REQ-001".to_string()]);
        assert!(removed.unlinked_requirements.is_empty());
    }

    #[test]
    fn unknown_check_links_are_reported_dangling_and_never_pass() {
        let catalog = CheckCatalog::builtin();
        let state = TraceabilityState::new();
        let plan = plan_linking(
            7,
            vec![
                CheckRef::validation("Not A Real Case"),
                CheckRef::erc("ERC-999"),
            ],
        );
        let report = build_report(&plan, &design_with_resistor("R1"), &catalog, &state);
        assert_eq!(report.dangling_checks().len(), 2);
        let trace = report.trace_for("REQ-001").unwrap();
        assert!(trace.checks.is_empty());
        assert_eq!(report.incomplete_requirements, vec!["REQ-001".to_string()]);
        assert!(!report.unlinked_requirements.contains(&"REQ-001".into()));
    }

    #[test]
    fn unlinked_requirements_are_reported_separately() {
        let catalog = CheckCatalog::builtin();
        let state = TraceabilityState::new();
        let mut plan = RequirementPlan::new("Unlinked");
        plan.add_requirement(Requirement::new("REQ-001", "Needs link", "> 0"))
            .unwrap();
        let report = build_report(&plan, &design_with_resistor("R1"), &catalog, &state);
        assert_eq!(report.unlinked_requirements, vec!["REQ-001".to_string()]);
        assert!(report.dangling_links.is_empty());
        assert!(report.trace_for("REQ-001").unwrap().unlinked);
    }

    #[test]
    fn check_status_starts_not_run_and_is_independent_of_requirement_status() {
        let catalog = CheckCatalog::builtin();
        let mut state = TraceabilityState::new();
        let mut plan = plan_linking(7, vec![CheckRef::erc("ERC-008")]);
        plan.requirement_mut("REQ-001").unwrap().status = RequirementStatus::Verified;

        let report = build_report(&plan, &design_with_resistor("R1"), &catalog, &state);
        let check = &report.traces[0].checks[0];
        assert_eq!(check.status, CheckRunStatus::NotRun);
        assert_eq!(check.status.label(), "not run");
        assert!(!check.status.is_run());

        state.record(CheckRef::erc("ERC-008"), true);
        let report = build_report(&plan, &design_with_resistor("R1"), &catalog, &state);
        assert_eq!(report.traces[0].checks[0].status, CheckRunStatus::Passed);
        assert_eq!(report.traces[0].checks[0].status.label(), "passed");

        state.record(CheckRef::erc("ERC-008"), false);
        assert_eq!(
            state.status_of(&CheckRef::erc("ERC-008")),
            CheckRunStatus::Failed
        );
        assert_eq!(CheckRunStatus::Failed.to_string(), "failed");
        assert_eq!(
            state.status_of(&CheckRef::erc("ERC-001")),
            CheckRunStatus::NotRun
        );
    }

    #[test]
    fn design_revision_change_resets_recorded_check_status() {
        let mut state = TraceabilityState::new();
        assert!(!state.sync_design_revision("rev-a"));
        state.record(CheckRef::erc("ERC-008"), true);
        state.record(CheckRef::validation("Voltage Divider"), false);
        assert_eq!(
            state.status_of(&CheckRef::erc("ERC-008")),
            CheckRunStatus::Passed
        );
        assert_eq!(state.recorded_runs().len(), 2);

        // Unchanged design keeps run results.
        assert!(!state.sync_design_revision("rev-a"));
        assert_eq!(
            state.status_of(&CheckRef::erc("ERC-008")),
            CheckRunStatus::Passed
        );
        assert_eq!(state.recorded_runs().len(), 2);

        // Any design change invalidates all previous results.
        assert!(state.sync_design_revision("rev-b"));
        assert_eq!(
            state.status_of(&CheckRef::erc("ERC-008")),
            CheckRunStatus::NotRun
        );
        assert_eq!(
            state.status_of(&CheckRef::validation("Voltage Divider")),
            CheckRunStatus::NotRun
        );
        assert!(state.recorded_runs().is_empty());
        assert_eq!(state.design_revision(), Some("rev-b"));
    }

    #[test]
    fn erc_run_records_pass_for_clean_rules_and_fail_for_findings() {
        let catalog = CheckCatalog::builtin();
        let mut state = TraceabilityState::new();
        state.record_erc_run(&catalog, std::iter::once("ERC-008"));
        assert_eq!(
            state.status_of(&CheckRef::erc("ERC-001")),
            CheckRunStatus::Passed
        );
        assert_eq!(
            state.status_of(&CheckRef::erc("ERC-008")),
            CheckRunStatus::Failed
        );
        assert_eq!(
            state.status_of(&CheckRef::erc("ERC-010")),
            CheckRunStatus::Passed
        );
        assert_eq!(
            state.status_of(&CheckRef::validation("Voltage Divider")),
            CheckRunStatus::NotRun
        );

        let mut state = TraceabilityState::new();
        state.record_erc_run(&catalog, Vec::<&str>::new());
        assert_eq!(state.recorded_runs().len(), 10);
        assert!(state
            .recorded_runs()
            .values()
            .all(|s| *s == CheckRunStatus::Passed));

        let mut state = TraceabilityState::new();
        let reference = state.record_validation_result("Voltage Divider", true);
        assert_eq!(reference, CheckRef::validation("Voltage Divider"));
        assert_eq!(state.status_of(&reference), CheckRunStatus::Passed);
    }

    #[test]
    fn design_revision_fingerprint_changes_with_design_content() {
        let a = design_revision_fingerprint(&[String::from("{\"components\":[]}")]);
        let b = design_revision_fingerprint(&[String::from("{\"components\":[]}")]);
        let c = design_revision_fingerprint(&[String::from("{\"components\":[1]}")]);
        assert_eq!(a, b);
        assert_ne!(a, c);
        let d = design_revision_fingerprint(&[
            String::from("{\"components\":[1]}"),
            String::from("board"),
        ]);
        assert_ne!(c, d);
    }
}
