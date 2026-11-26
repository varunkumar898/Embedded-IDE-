use crate::theme::MatteBlackTheme;
use core_project::ProjectConfig;
use egui::{Key, Modifiers, RichText, Ui};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Actions that the Project Explorer can emit to the parent app.
#[derive(Debug, Clone)]
pub enum ProjectExplorerAction {
    OpenFile(PathBuf),
    OpenFolder(PathBuf),
    CreateFile(String),   // (name) — create under selected dir or project src/
    CreateFolder(String), // (name) — create under selected dir or project root
    RenameItem(PathBuf, String), // (old_path, new_name)
    DeleteItem(PathBuf),  // path to delete
    MoveItem(PathBuf, PathBuf), // (source, target_dir)
    CopyExternalItem(PathBuf, PathBuf), // (source, target_dir)
    CopyPath(PathBuf),
    RevealInExplorer(PathBuf),
    Refresh,
}

/// View state passed down from the app.
pub struct ProjectExplorerViewState<'a> {
    pub project: &'a mut Option<ProjectConfig>,
    pub expanded_dirs: &'a mut HashSet<PathBuf>,
    pub selected_path: &'a mut Option<PathBuf>,
    // --- new_file input ---
    pub new_file_name: &'a mut String,
    pub show_new_file_input: &'a mut bool,
    // --- new_folder input (separate buffer — fixes the shared-string bug) ---
    pub new_folder_name: &'a mut String,
    pub show_new_folder_input: &'a mut bool,
    // --- inline rename ---
    pub renaming_path: &'a mut Option<PathBuf>,
    pub rename_input: &'a mut String,
    // --- pending delete confirmation ---
    pub pending_delete: &'a mut Option<PathBuf>,
}

// Legacy alias kept so existing callers that use `new_item_name` still compile.
// The app.rs side will be updated to use the two separate fields.
pub struct ProjectExplorerView;

impl ProjectExplorerView {
    pub fn render(
        ui: &mut Ui,
        state: &mut ProjectExplorerViewState,
    ) -> Option<ProjectExplorerAction> {
        let mut action = None;

        // ── Handle keyboard shortcuts at the explorer panel level ──────────
        // F2 → start rename of selected item
        let f2 = ui.input(|i| i.key_pressed(Key::F2));
        // Delete key → confirm-delete selected item
        let del = ui.input(|i| i.key_pressed(Key::Delete));
        // Escape → cancel any active input
        let esc = ui.input(|i| i.key_pressed(Key::Escape));
        // Ctrl+N → new file
        let ctrl_n = ui.input(|i| i.modifiers == Modifiers::CTRL && i.key_pressed(Key::N));
        // Ctrl+Shift+N → new folder
        let ctrl_shift_n = ui.input(|i| {
            i.modifiers == (Modifiers::CTRL | Modifiers::SHIFT) && i.key_pressed(Key::N)
        });

        if esc {
            *state.show_new_file_input = false;
            *state.show_new_folder_input = false;
            *state.renaming_path = None;
            *state.pending_delete = None;
        }

        if f2 {
            if let Some(ref sel) = state.selected_path.clone() {
                // Start rename on selected item
                let name = sel
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                *state.renaming_path = Some(sel.clone());
                *state.rename_input = name;
                *state.show_new_file_input = false;
                *state.show_new_folder_input = false;
            }
        }

        if del {
            if let Some(ref sel) = state.selected_path.clone() {
                if state.renaming_path.is_none() {
                    *state.pending_delete = Some(sel.clone());
                }
            }
        }

        if ctrl_n {
            *state.show_new_file_input = true;
            *state.show_new_folder_input = false;
            *state.renaming_path = None;
        }

        if ctrl_shift_n {
            *state.show_new_folder_input = true;
            *state.show_new_file_input = false;
            *state.renaming_path = None;
        }

        ui.vertical(|ui| {
            // ── Header bar ───────────────────────────────────────────────────
            ui.horizontal(|ui| {
                ui.label(RichText::new("📁 PROJECT EXPLORER").color(MatteBlackTheme::TEXT_1).strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("🔄").on_hover_text("Refresh file tree (Ctrl+R)").clicked() {
                        action = Some(ProjectExplorerAction::Refresh);
                    }
                    if ui.button("📄+").on_hover_text("New File (Ctrl+N)").clicked() {
                        *state.show_new_file_input = !*state.show_new_file_input;
                        *state.show_new_folder_input = false;
                        *state.renaming_path = None;
                    }
                    if ui.button("📁+").on_hover_text("New Folder (Ctrl+Shift+N)").clicked() {
                        *state.show_new_folder_input = !*state.show_new_folder_input;
                        *state.show_new_file_input = false;
                        *state.renaming_path = None;
                    }
                });
            });

            ui.separator();

            // ── New File Input (separate buffer from folder) ─────────────────
            if *state.show_new_file_input {
                ui.horizontal(|ui| {
                    ui.label("📄 New file:");
                    let resp = ui.add(
                        egui::TextEdit::singleline(state.new_file_name)
                            .hint_text("filename.c")
                            .desired_width(140.0),
                    );
                    // Auto-focus the input when it first appears
                    resp.request_focus();

                    let commit = (resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
                        || ui.button("Create").clicked();
                    let cancel = ui.button("✖").clicked()
                        || (resp.lost_focus() && !ui.input(|i| i.key_pressed(Key::Enter)));

                    if commit && !state.new_file_name.is_empty() {
                        // Safety: reject path traversal
                        let name = state.new_file_name.clone();
                        if is_safe_name(&name) {
                            action = Some(ProjectExplorerAction::CreateFile(name));
                            state.new_file_name.clear();
                            *state.show_new_file_input = false;
                        } else {
                            // Show error inline — do not close
                            ui.colored_label(MatteBlackTheme::ERR, "⚠ Invalid name");
                        }
                    } else if cancel {
                        state.new_file_name.clear();
                        *state.show_new_file_input = false;
                    }
                });
                ui.separator();
            }

            // ── New Folder Input (separate buffer) ───────────────────────────
            if *state.show_new_folder_input {
                ui.horizontal(|ui| {
                    ui.label("📁 New folder:");
                    let resp = ui.add(
                        egui::TextEdit::singleline(state.new_folder_name)
                            .hint_text("folder_name")
                            .desired_width(140.0),
                    );
                    resp.request_focus();

                    let commit = (resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
                        || ui.button("Create").clicked();
                    let cancel = ui.button("✖").clicked()
                        || (resp.lost_focus() && !ui.input(|i| i.key_pressed(Key::Enter)));

                    if commit && !state.new_folder_name.is_empty() {
                        let name = state.new_folder_name.clone();
                        if is_safe_name(&name) {
                            action = Some(ProjectExplorerAction::CreateFolder(name));
                            state.new_folder_name.clear();
                            *state.show_new_folder_input = false;
                        } else {
                            ui.colored_label(MatteBlackTheme::ERR, "⚠ Invalid name");
                        }
                    } else if cancel {
                        state.new_folder_name.clear();
                        *state.show_new_folder_input = false;
                    }
                });
                ui.separator();
            }

            // ── Delete Confirmation Dialog ────────────────────────────────────
            if let Some(ref del_path) = state.pending_delete.clone() {
                let name = del_path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                ui.horizontal(|ui| {
                    ui.colored_label(MatteBlackTheme::ERR, format!("🗑 Delete '{}'?", name));
                    if ui.button("Yes, Delete").clicked() {
                        action = Some(ProjectExplorerAction::DeleteItem(del_path.clone()));
                        *state.pending_delete = None;
                        *state.selected_path = None;
                    }
                    if ui.button("Cancel").clicked() {
                        *state.pending_delete = None;
                    }
                });
                ui.separator();
            }

            // ── No project loaded ─────────────────────────────────────────────
            let Some(cfg) = state.project.as_ref() else {
                ui.vertical_centered(|ui| {
                    ui.add_space(24.0);
                    ui.colored_label(MatteBlackTheme::TEXT_1, "No project open in workbench.");
                    ui.colored_label(
                        MatteBlackTheme::TEXT_2,
                        "Create a project via File ▸ New Embedded Project\nor open an existing workspace folder.",
                    );
                });
                return;
            };

            // ── Project identity bar ──────────────────────────────────────────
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

            // ── Locate root directory ─────────────────────────────────────────
            // project_dir is used as-is; relative paths are supported (relative to CWD).
            let root_dir = if let Some(ref dir) = cfg.project_dir {
                let p = dir.as_std_path().to_path_buf();
                // If relative, canonicalize against CWD — robust when the folder moves.
                if p.is_relative() {
                    std::env::current_dir().unwrap_or_default().join(p)
                } else {
                    p
                }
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

            // ── Drag & Drop from Windows Explorer ──────────────────────────────
            let dropped_files = ui.ctx().input(|i| i.raw.dropped_files.clone());
            let has_hovered_files = ui.ctx().input(|i| !i.raw.hovered_files.is_empty());

            if has_hovered_files {
                ui.horizontal(|ui| {
                    ui.colored_label(MatteBlackTheme::ACCENT, "📥 Drop to copy into project folder");
                });
                ui.separator();
            }

            if !dropped_files.is_empty() {
                let target_dir = if let Some(ref sel) = state.selected_path {
                    if sel.is_dir() {
                        sel.clone()
                    } else {
                        sel.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| root_dir.clone())
                    }
                } else {
                    root_dir.clone()
                };

                for file in dropped_files {
                    if let Some(src) = file.path {
                        action = Some(ProjectExplorerAction::CopyExternalItem(src, target_dir.clone()));
                    }
                }
            }

            // ── Real recursive file tree ──────────────────────────────────────
            egui::ScrollArea::both().show(ui, |ui| {
                render_dir_node(
                    ui,
                    &root_dir,
                    &root_dir,
                    state.expanded_dirs,
                    state.selected_path,
                    state.renaming_path,
                    state.rename_input,
                    &mut action,
                    0,
                );
            });

            // Cleanup internal dnd if mouse released
            if ui.input(|i| i.pointer.any_released()) {
                ui.ctx().data_mut(|d| d.remove::<PathBuf>(egui::Id::new("dnd_tree_source")));
            }
        });

        action
    }
}

/// Returns true if the name is safe to create (no path traversal, no separator chars).
fn is_safe_name(name: &str) -> bool {
    !name.is_empty()
        && !name.contains("..")
        && !name.contains('/')
        && !name.contains('\\')
        && !name.starts_with('.')
}

#[allow(clippy::too_many_arguments)]
fn render_dir_node(
    ui: &mut Ui,
    dir: &Path,
    root_dir: &Path,
    expanded_dirs: &mut HashSet<PathBuf>,
    selected_path: &mut Option<PathBuf>,
    renaming_path: &mut Option<PathBuf>,
    rename_input: &mut String,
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
        if name == ".git"
            || (name == "target" && depth == 0)
            || name == "incremental"
            || name == "remote_cache"
        {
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

    // ── Directories ──────────────────────────────────────────────────────────
    for (name, path) in &dirs {
        let is_expanded = expanded_dirs.contains(path);
        let is_selected = selected_path.as_ref() == Some(path);

        let row = ui.horizontal(|ui| {
            if indent > 0.0 {
                ui.add_space(indent);
            }

            let toggle_icon = if is_expanded { "▼" } else { "▶" };
            if ui.small_button(toggle_icon).clicked() {
                if is_expanded {
                    expanded_dirs.remove(path);
                } else {
                    expanded_dirs.insert(path.clone());
                }
            }

            // Inline rename for directories
            if renaming_path.as_ref() == Some(path) {
                let resp = ui.add(egui::TextEdit::singleline(rename_input).desired_width(120.0));
                resp.request_focus();
                if resp.lost_focus() {
                    if ui.input(|i| i.key_pressed(Key::Enter)) && !rename_input.is_empty() {
                        let new_name = rename_input.clone();
                        if is_safe_name(&new_name) {
                            *action =
                                Some(ProjectExplorerAction::RenameItem(path.clone(), new_name));
                        }
                    }
                    *renaming_path = None;
                }
            } else {
                let dnd_src = ui
                    .ctx()
                    .data(|d| d.get_temp::<PathBuf>(egui::Id::new("dnd_tree_source")));
                let is_drop_target = dnd_src
                    .as_ref()
                    .map_or(false, |src| src != path && !path.starts_with(src));

                let dir_label = if is_selected {
                    RichText::new(format!("📁 {}", name))
                        .color(MatteBlackTheme::SELECTION_FG)
                        .strong()
                } else {
                    RichText::new(format!("📁 {}", name)).color(MatteBlackTheme::TEXT_1)
                };
                let resp = ui.selectable_label(is_selected, dir_label);
                if is_selected && ui.is_rect_visible(resp.rect) {
                    let indicator = egui::Rect::from_min_max(
                        resp.rect.left_top(),
                        egui::pos2(resp.rect.left() + 2.0, resp.rect.bottom()),
                    );
                    ui.painter().rect_filled(
                        indicator,
                        egui::CornerRadius::ZERO,
                        MatteBlackTheme::ACCENT,
                    );
                }

                // Drag source
                if resp.drag_started() {
                    ui.ctx().data_mut(|d| {
                        d.insert_temp(egui::Id::new("dnd_tree_source"), path.clone())
                    });
                }

                // Drop target highlight & action
                if is_drop_target && resp.hovered() {
                    ui.painter().rect_stroke(
                        resp.rect,
                        egui::CornerRadius::same(4),
                        egui::Stroke::new(2.0_f32, MatteBlackTheme::ACCENT),
                        egui::StrokeKind::Inside,
                    );
                    if ui.input(|i| i.pointer.any_released()) {
                        if let Some(src) = dnd_src {
                            *action = Some(ProjectExplorerAction::MoveItem(src, path.clone()));
                            ui.ctx().data_mut(|d| {
                                d.remove::<PathBuf>(egui::Id::new("dnd_tree_source"))
                            });
                        }
                    }
                }

                if resp.clicked() {
                    *selected_path = Some(path.clone());
                    if is_expanded {
                        expanded_dirs.remove(path);
                    } else {
                        expanded_dirs.insert(path.clone());
                    }
                }

                // Right-click context menu for directories
                resp.context_menu(|ui| {
                    if ui.button("📄  New File").clicked() {
                        *selected_path = Some(path.clone());
                        ui.close_menu();
                    }
                    if ui.button("📁  New Folder").clicked() {
                        *selected_path = Some(path.clone());
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button("✏  Rename (F2)").clicked() {
                        let n = path
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_default();
                        *renaming_path = Some(path.clone());
                        *rename_input = n;
                        ui.close_menu();
                    }
                    if ui.button("🗑  Delete").clicked() {
                        // Only allow deleting directories that are inside the project root
                        if path.starts_with(root_dir) {
                            *action = Some(ProjectExplorerAction::DeleteItem(path.clone()));
                        }
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button("📋  Copy Path").clicked() {
                        *action = Some(ProjectExplorerAction::CopyPath(path.clone()));
                        ui.close_menu();
                    }
                    if ui.button("📂  Reveal in Explorer").clicked() {
                        *action = Some(ProjectExplorerAction::RevealInExplorer(path.clone()));
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button("🔄  Refresh").clicked() {
                        *action = Some(ProjectExplorerAction::Refresh);
                        ui.close_menu();
                    }
                });
            }
        });
        let _ = row;

        if is_expanded {
            render_dir_node(
                ui,
                path,
                root_dir,
                expanded_dirs,
                selected_path,
                renaming_path,
                rename_input,
                action,
                depth + 1,
            );
        }
    }

    // ── Files ─────────────────────────────────────────────────────────────────
    for (name, path) in &files {
        let icon = file_icon_for(name);
        let is_selected = selected_path.as_ref() == Some(path);

        ui.horizontal(|ui| {
            if indent > 0.0 {
                ui.add_space(indent + 16.0);
            } else {
                ui.add_space(16.0);
            }

            // Inline rename for files
            if renaming_path.as_ref() == Some(path) {
                let resp = ui.add(egui::TextEdit::singleline(rename_input).desired_width(120.0));
                resp.request_focus();
                if resp.lost_focus() {
                    if ui.input(|i| i.key_pressed(Key::Enter)) && !rename_input.is_empty() {
                        let new_name = rename_input.clone();
                        if is_safe_name(&new_name) {
                            *action =
                                Some(ProjectExplorerAction::RenameItem(path.clone(), new_name));
                        }
                    }
                    *renaming_path = None;
                }
            } else {
                let file_label = if is_selected {
                    RichText::new(format!("{} {}", icon, name))
                        .color(MatteBlackTheme::SELECTION_FG)
                        .strong()
                } else {
                    RichText::new(format!("{} {}", icon, name)).color(MatteBlackTheme::TEXT_1)
                };

                let resp = ui.selectable_label(is_selected, file_label);
                if is_selected && ui.is_rect_visible(resp.rect) {
                    let indicator = egui::Rect::from_min_max(
                        resp.rect.left_top(),
                        egui::pos2(resp.rect.left() + 2.0, resp.rect.bottom()),
                    );
                    ui.painter().rect_filled(
                        indicator,
                        egui::CornerRadius::ZERO,
                        MatteBlackTheme::ACCENT,
                    );
                }
                if resp.drag_started() {
                    ui.ctx().data_mut(|d| {
                        d.insert_temp(egui::Id::new("dnd_tree_source"), path.clone())
                    });
                }
                if resp.clicked() {
                    *selected_path = Some(path.clone());
                    *action = Some(ProjectExplorerAction::OpenFile(path.clone()));
                }

                // Right-click context menu for files
                resp.context_menu(|ui| {
                    if ui.button("✏  Rename (F2)").clicked() {
                        let n = path
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_default();
                        *renaming_path = Some(path.clone());
                        *rename_input = n;
                        ui.close_menu();
                    }
                    if ui.button("🗑  Delete (Del)").clicked() {
                        if path.starts_with(root_dir) {
                            *action = Some(ProjectExplorerAction::DeleteItem(path.clone()));
                        }
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button("📋  Copy Path").clicked() {
                        *action = Some(ProjectExplorerAction::CopyPath(path.clone()));
                        ui.close_menu();
                    }
                    if ui.button("📂  Reveal in Explorer").clicked() {
                        *action = Some(ProjectExplorerAction::RevealInExplorer(path.clone()));
                        ui.close_menu();
                    }
                });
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
    } else if filename.ends_with(".ld") || filename.ends_with(".x") || filename == "CMakeLists.txt"
    {
        "📜"
    } else if filename.ends_with(".toml")
        || filename.ends_with(".json")
        || filename.ends_with(".ioc")
    {
        "⚙"
    } else if filename.ends_with(".map")
        || filename.ends_with(".elf")
        || filename.ends_with(".bin")
        || filename.ends_with(".hex")
    {
        "📦"
    } else if filename.ends_with(".su") {
        "📊"
    } else if filename.ends_with(".txt") || filename.ends_with(".md") {
        "📝"
    } else {
        "📄"
    }
}
