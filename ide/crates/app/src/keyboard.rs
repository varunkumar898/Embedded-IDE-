//! Configurable keyboard shortcut schemes for Embedded Studio.
//!
//! Provides a configurable keyboard scheme in Settings, with:
//! - "Default": Standard Embedded Studio hotkeys
//! - "KiCad": Exact matching KiCad 8/9 eeschema default hotkeys

use egui::Key;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum KeyboardScheme {
    #[default]
    Default,
    KiCad,
}

impl KeyboardScheme {
    pub fn display_name(&self) -> &'static str {
        match self {
            Self::Default => "Default (Embedded Studio)",
            Self::KiCad => "KiCad (eeschema / pcbnew compatible)",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchematicActionShortcuts {
    pub add_component: &'static str,
    pub add_wire: &'static str,
    pub rotate: &'static str,
    pub move_item: &'static str,
    pub delete_item: &'static str,
    pub flip_horizontal: &'static str,
    pub flip_vertical: &'static str,
    pub duplicate: &'static str,
    pub cancel: &'static str,
    pub run_simulation: &'static str,
}

impl SchematicActionShortcuts {
    pub fn for_scheme(scheme: KeyboardScheme) -> Self {
        match scheme {
            KeyboardScheme::Default => Self {
                add_component: "Shift+A",
                add_wire: "Shift+W",
                rotate: "R",
                move_item: "M",
                delete_item: "Del",
                flip_horizontal: "H",
                flip_vertical: "V",
                duplicate: "Ctrl+D",
                cancel: "Esc",
                run_simulation: "F5",
            },
            KeyboardScheme::KiCad => Self {
                add_component: "A",
                add_wire: "W",
                rotate: "R",
                move_item: "M",
                delete_item: "Del / Backspace",
                flip_horizontal: "X",
                flip_vertical: "Y",
                duplicate: "C",
                cancel: "Esc",
                run_simulation: "F8",
            },
        }
    }
}

pub struct ShortcutHandler;

impl ShortcutHandler {
    pub fn is_add_component_pressed(input: &egui::InputState, scheme: KeyboardScheme) -> bool {
        match scheme {
            KeyboardScheme::Default => input.modifiers.shift && input.key_pressed(Key::A),
            KeyboardScheme::KiCad => {
                !input.modifiers.ctrl && !input.modifiers.alt && input.key_pressed(Key::A)
            }
        }
    }

    pub fn is_add_wire_pressed(input: &egui::InputState, scheme: KeyboardScheme) -> bool {
        match scheme {
            KeyboardScheme::Default => input.modifiers.shift && input.key_pressed(Key::W),
            KeyboardScheme::KiCad => {
                !input.modifiers.ctrl && !input.modifiers.alt && input.key_pressed(Key::W)
            }
        }
    }

    pub fn is_rotate_pressed(input: &egui::InputState, _scheme: KeyboardScheme) -> bool {
        !input.modifiers.ctrl && !input.modifiers.alt && input.key_pressed(Key::R)
    }

    pub fn is_delete_pressed(input: &egui::InputState, _scheme: KeyboardScheme) -> bool {
        input.key_pressed(Key::Delete) || input.key_pressed(Key::Backspace)
    }

    pub fn is_flip_h_pressed(input: &egui::InputState, scheme: KeyboardScheme) -> bool {
        match scheme {
            KeyboardScheme::Default => input.key_pressed(Key::H),
            KeyboardScheme::KiCad => input.key_pressed(Key::X) || input.key_pressed(Key::H),
        }
    }

    pub fn is_flip_v_pressed(input: &egui::InputState, scheme: KeyboardScheme) -> bool {
        match scheme {
            KeyboardScheme::Default => input.key_pressed(Key::V),
            KeyboardScheme::KiCad => input.key_pressed(Key::Y) || input.key_pressed(Key::V),
        }
    }

    pub fn is_cancel_pressed(input: &egui::InputState) -> bool {
        input.key_pressed(Key::Escape)
    }

    pub fn is_run_simulation_pressed(input: &egui::InputState, scheme: KeyboardScheme) -> bool {
        match scheme {
            KeyboardScheme::Default => input.key_pressed(Key::F5),
            KeyboardScheme::KiCad => input.key_pressed(Key::F8) || input.key_pressed(Key::F5),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_kicad_shortcuts_match_published_defaults() {
        let kicad = SchematicActionShortcuts::for_scheme(KeyboardScheme::KiCad);
        // Assert exact KiCad 8/9 published default eeschema hotkeys
        assert_eq!(kicad.add_component, "A", "KiCad Add Symbol must be 'A'");
        assert_eq!(kicad.add_wire, "W", "KiCad Add Wire must be 'W'");
        assert_eq!(kicad.rotate, "R", "KiCad Rotate must be 'R'");
        assert_eq!(kicad.move_item, "M", "KiCad Move must be 'M'");
        assert_eq!(kicad.flip_horizontal, "X", "KiCad Mirror X must be 'X'");
        assert_eq!(kicad.flip_vertical, "Y", "KiCad Mirror Y must be 'Y'");
        assert_eq!(kicad.duplicate, "C", "KiCad Duplicate must be 'C'");
        assert_eq!(
            kicad.run_simulation, "F8",
            "KiCad Run Simulation must be 'F8'"
        );
    }

    #[test]
    fn test_default_shortcuts_intact() {
        let def = SchematicActionShortcuts::for_scheme(KeyboardScheme::Default);
        assert_eq!(def.add_component, "Shift+A");
        assert_eq!(def.add_wire, "Shift+W");
        assert_eq!(def.run_simulation, "F5");
    }
}
