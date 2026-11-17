use crate::theme::MatteBlackTheme;
use core_project::ProjectConfig;
use egui::{RichText, Ui};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub enum ProjectExplorerAction {
    OpenFile(PathBuf),
    CreateFile(String),
    CreateFolder(String),
    OpenFolder(PathBuf),
    Refresh,
}

pub struct ProjectExplorerViewState<'a> {
    pub project: &'a mut Option<ProjectConfig>,
    pub expanded_dirs: &'a mut HashSet<PathBuf>,
    pub selected_path: &'a mut Option<PathBuf>,
    pub new_item_name: &'a mut String,
    pub show_new_file_input: &'a mut bool,
    pub show_new_folder_input: &'a mut bool,
}

pub struct ProjectExplorerView;

impl ProjectExplorerView {
    pub fn render(
        ui: &mut Ui,
        state: &mut ProjectExplorerViewState,
    ) -> Option<ProjectExplorerAction> {
        let mut action = None;

        ui.vertical(|ui| {
            // Header bar
            ui.horizontal(|ui| {
                ui.label(RichText::new("📁 PROJECT EXPLORER").color(MatteBlackTheme::TEXT_1).strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("🔄").on_hover_text("Refresh file tree").clicked() {
                        action = Some(ProjectExplorerAction::Refresh);
                    }
                    if ui.button("📄+").on_hover_text("New File").clicked() {
                        *state.show_new_file_input = !*state.show_new_file_input;
                        *state.show_new_folder_input = false;
                    }
                    if ui.button("📁+").on_hover_text("New Folder").clicked() {
                        *state.show_new_folder_input = !*state.show_new_folder_input;
                        *state.show_new_file_input = false;
                    }
                });
            });

            ui.separator();

            // Quick Create Inputs
            if *state.show_new_file_input {
                ui.horizontal(|ui| {
                    ui.label("File:");
                    ui.add(egui::TextEdit::singleline(state.new_item_name).hint_text("filename.c"));
                    if ui.button("Create").clicked() && !state.new_item_name.is_empty() {
                        action = Some(ProjectExplorerAction::CreateFile(state.new_item_name.clone()));
                        state.new_item_name.clear();
                        *state.show_new_file_input = false;
                    }
                    if ui.button("✖").clicked() {
                        *state.show_new_file_input = false;
                    }
                });
                ui.separator();
            }

            if *state.show_new_folder_input {
                ui.horizontal(|ui| {
                    ui.label("Folder:");
                    ui.add(egui::TextEdit::singleline(state.new_item_name).hint_text("folder_name"));
                    if ui.button("Create").clicked() && !state.new_item_name.is_empty() {
                        action = Some(ProjectExplorerAction::CreateFolder(state.new_item_name.clone()));
                        state.new_item_name.clear();
                        *state.show_new_folder_input = false;
                    }
                    if ui.button("✖").clicked() {
                        *state.show_new_folder_input = false;
                    }
                });
                ui.separator();
            }

            let Some(cfg) = state.project.as_ref() else {
                ui.vertical_centered(|ui| {
                    ui.add_space(24.0);
                    ui.colored_label(MatteBlackTheme::TEXT_1, "No project open in workbench.");
                    ui.colored_label(MatteBlackTheme::TEXT_2, "Create a project via File ▸ New Embedded Project\nor open an existing workspace folder.");
                });
                return;
            };

            // Project identity bar
            ui.horizontal(|ui| {
                ui.colored_label(MatteBlackTheme::ACCENT, "📦");
                ui.colored_label(MatteBlackTheme::TEXT_1, RichText::new(&cfg.name).strong());
                ui.colored_label(MatteBlackTheme::TEXT_3, format!("[{}]", cfg.active_config));
            });

            ui.colored_label(
                MatteBlackTheme::TEXT_3,
                format!(
                    "{} ({}) • Flash: {} KB | RAM: {} KB",
                    cfg.target.part_number,
                    cfg.target.core,
                    cfg.target.flash_bytes / 1024,
                    cfg.target.ram_bytes / 1024,
                ),
            );

            ui.add_space(4.0);
            ui.separator();

            // Locate root directory
            let root_dir = if let Some(ref dir) = cfg.project_dir {
                dir.as_std_path().to_path_buf()
            } else {
                PathBuf::from("projects").join(&cfg.name)
            };

            if !root_dir.exists() {
                ui.vertical_centered(|ui| {
                    ui.add_space(16.0);
                    ui.colored_label(
                        MatteBlackTheme::WARN,
                        format!("Project directory '{}' does not exist on disk.", root_dir.display()),
                    );
                    ui.add_space(8.0);
                    if ui.button("✨ Initialize Project Files on Disk").clicked() {
                        let _ = std::fs::create_dir_all(&root_dir);
                        action = Some(ProjectExplorerAction::Refresh);
                    }
                });
                return;
            }

            // Real recursive file tree
            egui::ScrollArea::both().show(ui, |ui| {
                render_dir_node(
                    ui,
                    &root_dir,
                    &root_dir,
                    state.expanded_dirs,
                    state.selected_path,
                    &mut action,
                    0,
                );
            });
        });

        action
    }
}

fn render_dir_node(
    ui: &mut Ui,
    dir: &Path,
    _root_dir: &Path,
    expanded_dirs: &mut HashSet<PathBuf>,
    selected_path: &mut Option<PathBuf>,
    action: &mut Option<ProjectExplorerAction>,
    depth: usize,
) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };

    let mut dirs = Vec::new();
    let mut files = Vec::new();

    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();

        // Skip noisy cache / VCS folders
        if name == ".git" || name == "target" && depth == 0 || name == "incremental" {
            continue;
        }

        if path.is_dir() {
            dirs.push((name, path));
        } else {
            files.push((name, path));
        }
    }

    dirs.sort_by(|a, b| a.0.cmp(&b.0));
    files.sort_by(|a, b| a.0.cmp(&b.0));

    let indent = (depth as f32) * 14.0;

    // Render directories
    for (name, path) in dirs {
        let is_expanded = expanded_dirs.contains(&path);

        ui.horizontal(|ui| {
            if indent > 0.0 {
                ui.add_space(indent);
            }

            let toggle_icon = if is_expanded { "▼" } else { "▶" };
            if ui.small_button(toggle_icon).clicked() {
                if is_expanded {
                    expanded_dirs.remove(&path);
                } else {
                    expanded_dirs.insert(path.clone());
                }
            }

            let dir_label = RichText::new(format!("📁 {}", name)).color(MatteBlackTheme::TEXT_1);
            if ui.selectable_label(selected_path.as_ref() == Some(&path), dir_label).clicked() {
                *selected_path = Some(path.clone());
                if is_expanded {
                    expanded_dirs.remove(&path);
                } else {
                    expanded_dirs.insert(path.clone());
                }
            }
        });

        if is_expanded {
            render_dir_node(
                ui,
                &path,
                _root_dir,
                expanded_dirs,
                selected_path,
                action,
                depth + 1,
            );
        }
    }

    // Render files
    for (name, path) in files {
        let icon = file_icon_for(&name);
        let is_selected = selected_path.as_ref() == Some(&path);

        ui.horizontal(|ui| {
            if indent > 0.0 {
                ui.add_space(indent + 16.0);
            } else {
                ui.add_space(16.0);
            }

            let file_label = RichText::new(format!("{} {}", icon, name)).color(if is_selected {
                MatteBlackTheme::ACCENT
            } else {
                MatteBlackTheme::TEXT_1
            });

            if ui.selectable_label(is_selected, file_label).clicked() {
                *selected_path = Some(path.clone());
                *action = Some(ProjectExplorerAction::OpenFile(path.clone()));
            }
        });
    }
}

fn file_icon_for(filename: &str) -> &'static str {
    if filename.ends_with(".c") || filename.ends_with(".cpp") || filename.ends_with(".cc") {
        "🔵"
    } else if filename.ends_with(".h") || filename.ends_with(".hpp") {
        "🟨"
    } else if filename.ends_with(".rs") {
        "🦀"
    } else if filename.ends_with(".s") || filename.ends_with(".S") || filename.ends_with(".asm") {
        "⚡"
    } else if filename.ends_with(".ld") || filename.ends_with(".x") || filename == "CMakeLists.txt" {
        "📜"
    } else if filename.ends_with(".toml") || filename.ends_with(".json") || filename.ends_with(".ioc") {
        "⚙"
    } else if filename.ends_with(".map") || filename.ends_with(".elf") || filename.ends_with(".bin") || filename.ends_with(".hex") {
        "📦"
    } else if filename.ends_with(".su") {
        "📊"
    } else {
        "📄"
    }
}
