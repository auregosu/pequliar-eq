// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The top of the window: undo, versions, the phase and the settings of the graph.

use egui::{Align, Align2, Layout, Rect, Response, Sense, TextStyle, Ui, vec2};
use nice_plug::{context::gui::GuiContext, prelude::Enum};
use pequliar_dsp::LinearPhase;

use super::{
    App,
    keyboard::COMMAND,
    settings::settings,
    skin::{colors, framed},
    state::UiState,
    widgets::{Icon, choice, dropdown, icon_button},
};
use crate::choices::FilterLength;

impl App {
    pub fn header(&mut self, ui: &mut Ui, state: &mut UiState, host: &GuiContext) {
        self.about(ui);
        ui.add_space(8.0);

        ui.add_enabled_ui(self.editing.can_undo(), |ui| {
            if icon_button(ui, Icon::Undo, format!("Undo ({COMMAND}+Z)")).clicked() {
                self.editing.undo(host);
            }
        });
        let keys = if cfg!(target_os = "windows") {
            "Ctrl+Y".to_owned()
        } else {
            format!("Shift+{COMMAND}+Z")
        };
        ui.add_enabled_ui(self.editing.can_redo(), |ui| {
            if icon_button(ui, Icon::Redo, format!("Redo ({keys})")).clicked() {
                self.editing.redo(host);
            }
        });
        ui.add_space(8.0);

        if version_switch(ui, state.b_is_active).clicked() {
            self.switch_version(state, host);
        }
        let hint = if state.b_is_active {
            "Copy this version to A"
        } else {
            "Copy this version to B"
        };
        if icon_button(ui, Icon::Copy, hint).clicked() {
            state.other_version = Some(self.editing.save());
            self.shared.copy_version();
        }

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            settings(ui, &mut state.analyzer, self.shared.project_rate());
            let name = |range| format!("±{range} dB");
            let shown = Icon::Range.with(ui.ctx(), name(state.gain_range), colors().text);
            let menu = dropdown("gain range", 88.0).selected_text(shown);
            let range = framed(ui, false, |ui| {
                let menu = menu.show_ui(ui, |ui| {
                    for range in [3.0, 6.0, 12.0, 30.0] {
                        ui.selectable_value(&mut state.gain_range, range, name(range));
                    }
                });
                menu.response
            });
            range.on_hover_text("How many dB the graph shows");
            self.phase(ui, host);
        });
    }

    /// Changes from version A to B, or back.
    pub fn switch_version(&mut self, state: &mut UiState, host: &GuiContext) {
        state.b_is_active = !state.b_is_active;
        self.shared.set_version(state.version());
        // A version that was never touched starts as a copy.
        let current = self.editing.save();
        if let Some(other) = state.other_version.replace(current) {
            self.editing.load(&other, host);
        }
    }

    /// How the bands are run, from right to left.
    fn phase(&mut self, ui: &mut Ui, host: &GuiContext) {
        let set = &mut self.editing.setter(host);
        if self.params.linear_length().is_some() {
            let rate = f64::from(self.shared.sample_rate());
            // A higher sample rate needs more samples for the same filter.
            let name = |length: FilterLength| {
                let samples = LinearPhase::length_of(length.samples(), rate);
                format!("{samples} samples")
            };
            let delay = |length: FilterLength| {
                let samples = LinearPhase::latency_of(length.samples(), rate);
                format!("{:.0} ms delay", samples as f64 / rate * 1_000.0)
            };
            let param = &self.params.filter_length;
            let current = param.value();
            let hint = format!(
                "The length of the filter, with {}. A longer one is more exact at low \
                 frequencies, but it delays the sound more.",
                delay(current)
            );
            let menu = dropdown("filter length", 116.0).selected_text(name(current));
            let length = framed(ui, false, |ui| {
                let menu = menu.show_ui(ui, |ui| {
                    for index in 0..FilterLength::variants().len() {
                        let length = FilterLength::from_index(index);
                        let text = format!("{}, {}", name(length), delay(length));
                        if ui.selectable_label(length == current, text).clicked() {
                            set.set(param, length);
                            ui.close();
                        }
                    }
                });
                menu.response
            });
            length.on_hover_text(hint);
        }
        let hint = "Linear phase changes only the level of each frequency and not its phase, but \
                    it delays the sound";
        choice(ui, set, &[&self.params.phase], hint, 124.0);
    }
}

/// One button for both versions of the EQ. The one in use stands out.
fn version_switch(ui: &mut Ui, b_is_active: bool) -> Response {
    const SIDE: f32 = 24.0;

    let (area, response) = ui.allocate_exact_size(vec2(2.0 * SIDE, 20.0), Sense::click());
    let widget = ui.style().interact(&response);
    ui.painter().rect_filled(area, 4.0, widget.weak_bg_fill);
    let font = TextStyle::Button.resolve(ui.style());
    for (index, name) in ["A", "B"].into_iter().enumerate() {
        let is_active = b_is_active == (index == 1);
        let corner = area.min + vec2(index as f32 * SIDE, 0.0);
        let side = Rect::from_min_size(corner, vec2(SIDE, area.height()));
        let color = if is_active {
            let fill = ui.visuals().selection.bg_fill;
            ui.painter().rect_filled(side, 4.0, fill);
            colors().accent
        } else {
            colors().text_dim
        };
        let painter = ui.painter();
        painter.text(
            side.center(),
            Align2::CENTER_CENTER,
            name,
            font.clone(),
            color,
        );
    }
    response.on_hover_text("Switch between two versions of the EQ (Tab)")
}
