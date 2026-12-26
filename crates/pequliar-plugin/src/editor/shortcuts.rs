// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the keys do. To add one, let [`App::captured_keys`] know about it, and act on it in
//! [`App::shortcuts`].

use egui::{Event, FocusDirection, Key, Modifiers, Ui};
use keyboard_types::{Key as SystemKey, NamedKey};
use nice_plug::context::gui::GuiContext;
use nice_plug_egui::KeyCapture;

use super::{App, keyboard::command_held, state::UiState};

impl App {
    /// The keys that the DAW doesn't get. It should have most of them, so that the space bar
    /// still plays.
    pub fn captured_keys(&self, ui: &Ui) -> KeyCapture {
        if ui.text_edit_focused() {
            return KeyCapture::CaptureAll;
        }
        let mut keys = vec![SystemKey::Named(NamedKey::Tab)];
        if !self.graph.selected.is_empty() {
            keys.push(NamedKey::Delete.into());
            if cfg!(target_os = "macos") {
                keys.push(NamedKey::Backspace.into());
            }
        }
        if command_held(ui) {
            // With Shift, the last one can be a capital letter.
            let letters = ["c", "v", "y", "z", "Z"];
            keys.extend(letters.map(|key| SystemKey::Character(key.into())));
        }
        KeyCapture::CaptureKeys(keys)
    }

    /// Call this in every frame, before anything is drawn.
    pub fn shortcuts(&mut self, ui: &Ui, state: &mut UiState, host: &GuiContext) {
        // egui would use Tab and the arrow keys to go from button to button.
        ui.memory_mut(|memory| memory.move_focus(FocusDirection::None));
        // While typing a number, all keys belong to the text.
        if ui.text_edit_focused() {
            return;
        }

        let set = &mut self.editing.setter(host);
        let selected = &mut self.graph.selected;
        // The delete key of a Mac is what others call backspace.
        if pressed(ui, Key::Delete).is_some()
            || cfg!(target_os = "macos") && pressed(ui, Key::Backspace).is_some()
        {
            selected.delete(&self.params, set);
        }

        let with_command = |key| pressed(ui, key).filter(|modifiers| modifiers.command);
        if with_command(Key::C).is_some() {
            selected.copy(&self.params);
        }
        if with_command(Key::V).is_some() {
            selected.paste(&self.params, set);
        }
        // A drag that is still going on would change everything again.
        if ui.input(|input| input.pointer.any_down()) {
            return;
        }
        if pressed(ui, Key::Tab).is_some_and(|modifiers| modifiers.is_none()) {
            self.switch_version(state, host);
        }
        // On Windows, egui-baseview 0.9 doesn't recognize letters with Shift, so Ctrl+Y does
        // the same there.
        match with_command(Key::Z) {
            Some(modifiers) if modifiers.shift => self.editing.redo(host),
            Some(_) => self.editing.undo(host),
            None if with_command(Key::Y).is_some() => self.editing.redo(host),
            None => {}
        }
    }
}

/// Whether the user has just pressed a key, and what else was held then.
///
/// Holding a key down doesn't count again, so that it can't paste many times. Windows and macOS
/// mark such a repeated press. X11 reports that the key went up and down again at the same
/// moment, so only the first event of a frame is looked at.
fn pressed(ui: &Ui, wanted: Key) -> Option<Modifiers> {
    ui.input(|input| {
        let first = input
            .events
            .iter()
            .find(|event| matches!(event, Event::Key { key, .. } if *key == wanted));
        match first {
            Some(Event::Key {
                pressed: true,
                repeat: false,
                modifiers,
                ..
            }) => Some(*modifiers),
            _ => None,
        }
    })
}
