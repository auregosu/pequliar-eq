// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The bottom of the window: what the spectrum shows, and the output.

use egui::{Align, Layout, Ui};
use nice_plug::context::gui::GuiContext;

use super::{
    App,
    state::UiState,
    widgets::{Icon, icon_switch, icons, pressed_button, toggle},
};
use crate::choices::Sound;

impl App {
    /// `auxiliary` are the sounds from other tracks that the spectrum could show.
    pub fn footer(
        &mut self,
        ui: &mut Ui,
        state: &mut UiState,
        auxiliary: &[Sound],
        host: &GuiContext,
    ) {
        icons::label(ui, Icon::Spectrum, "The spectrum of the sound");
        self.source_menu(ui, &mut state.analyzer, auxiliary);
        icon_switch(
            ui,
            &mut self.analyzer.is_frozen,
            Icon::Freeze,
            "Freeze the spectrum",
        );
        let phase = pressed_button(ui, state.show_phase, Icon::Phase, "Phase");
        if phase.clicked() {
            state.show_phase = !state.show_phase;
        }
        phase.on_hover_text("How far the bands turn the phase of each frequency");

        let set = &mut self.editing.setter(host);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add_space(14.0); // The resize corner
            toggle(ui, set, &[&self.params.bypass], Icon::Power, "Bypass");
            self.output.show(ui, set, &self.params, &self.shared);
        });
    }
}
