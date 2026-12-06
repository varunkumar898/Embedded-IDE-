//! `core-project`: Project model, targets, build configurations, and template generation for Embedded IDE.

pub mod config;
pub mod generator;
pub mod importer;
pub mod studio_project;
pub mod validation;

pub use config::{
    BuildConfig, Framework, Language, OptimizationLevel, ProbeBackendKind, ProbeConfig,
    ProjectConfig, ProjectError, TargetMcu, TargetVendor, WorkspaceMode,
};
pub use generator::{generate_project, generate_project_with_linker, ProjectTemplateOptions};
pub use importer::import_project;
pub use studio_project::{
    DocumentKind, ProjectVariant, SchematicSheetRef, SourceDocumentsManifest, StudioProject,
    VariantAction, VariantModification,
};
pub use validation::{TargetMismatch, TargetValidator};
