//! `core-project`: Project model, targets, build configurations, and template generation for Embedded IDE.

pub mod config;
pub mod generator;
pub mod importer;

pub use config::{
    BuildConfig, Framework, Language, OptimizationLevel, ProbeBackendKind, ProbeConfig,
    ProjectConfig, TargetMcu, TargetVendor,
};
pub use generator::{generate_project, ProjectTemplateOptions};
pub use importer::import_project;
