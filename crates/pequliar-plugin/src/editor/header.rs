// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! The top of the window: undo, versions and the range of the graph.

use egui::{Align, Button, Layout, RichText, Ui};
use nice_plug::context::gui::GuiContext;

use super::{App, state::UiState, theme};

impl App {
    pub fn header(&mut self, ui: &mut Ui, state: &mut UiState, host: &GuiContext) {
        ui.label(
            RichText::new("PEQULIAR EQ")
                .size(16.0)
                .strong()
                .color(theme::CURVE),
        );
        ui.add_space(18.0);

        if ui
            .add_enabled(self.editing.can_undo(), Button::new("Undo"))
            .clicked()
        {
            self.editing.undo(host);
        }
        if ui
            .add_enabled(self.editing.can_redo(), Button::new("Redo"))
            .clicked()
        {
            self.editing.redo(host);
        }
        ui.add_space(12.0);

        for (name, is_b) in [("A", false), ("B", true)] {
            let button = Button::selectable(state.b_is_active == is_b, name);
            let hint = "Switch between two versions of the EQ";
            if ui.add(button).on_hover_text(hint).clicked() && state.b_is_active != is_b {
                // A version that was never touched starts as a copy.
                let current = self.editing.save();
                if let Some(other) = state.other_version.replace(current) {
                    self.editing.load(&other, host);
                }
                state.b_is_active = is_b;
            }
        }
        let copy_to = if state.b_is_active {
            "Copy to A"
        } else {
            "Copy to B"
        };
        if ui.button(copy_to).clicked() {
            state.other_version = Some(self.editing.save());
        }

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            for range in [30.0, 12.0, 6.0, 3.0] {
                ui.selectable_value(&mut state.gain_range, range, format!("{range}"));
            }
            ui.label(RichText::new("Range ± dB").color(theme::DIM));
        });
    }
}
