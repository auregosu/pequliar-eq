// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! The bottom of the window: what the spectrum shows, and the output.

use egui::{Align, Layout, RichText, Ui};
use nice_plug::context::gui::GuiContext;

use super::{App, controls::toggle, spectrum::Source, state::UiState, theme};
use crate::choices::Sound;

impl App {
    /// `source` is what the spectrum shows now, and `auxiliary` are the sounds from
    /// other tracks that it could show.
    pub fn footer(
        &mut self,
        ui: &mut Ui,
        state: &mut UiState,
        (source, auxiliary): (Source, &[Sound]),
        host: &GuiContext,
    ) {
        ui.label(RichText::new("Spectrum").color(theme::DIM));
        self.source_menu(ui, &mut state.analyzer, source, auxiliary);
        ui.toggle_value(&mut self.freeze, "Freeze");

        let set = &mut self.editing.setter(host);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add_space(14.0); // The resize corner
            toggle(ui, set, &[&self.params.bypass], "Bypass");
            self.output.show(ui, set, &self.params, &self.shared);
        });
    }
}
