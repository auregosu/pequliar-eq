// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! The bottom of the window: what the spectrum shows, and the output.

use egui::{Align, Align2, Button, Color32, ComboBox, FontId, Layout, RichText, Sense, Ui, vec2};
use nice_plug::context::gui::GuiContext;

use super::{
    App, SAMPLE_RATES,
    controls::{number, toggle},
    spectrum::{Source, WINDOW_SIZES},
    state::{ChosenRate, UiState},
    theme,
};

impl App {
    pub fn footer(&mut self, ui: &mut Ui, state: &mut UiState, host: &GuiContext) {
        ui.label(RichText::new("Spectrum").color(theme::DIM));
        let analyzer = &mut state.analyzer;
        let names = analyzer.source.spectrum_names();
        for ((shown, name), color) in analyzer.shown().into_iter().zip(names).zip(theme::SPECTRA) {
            // Each button has the color of its spectrum.
            let (fill, text) = if *shown {
                (color.gamma_multiply(0.4), theme::TEXT)
            } else {
                (Color32::TRANSPARENT, theme::DIM)
            };
            let button = Button::new(RichText::new(name).color(text))
                .fill(fill)
                .min_size(vec2(56.0, 0.0));
            if ui.add(button).clicked() {
                *shown = !*shown;
            }
        }
        // A frozen picture can't show another part of the sound.
        ui.add_enabled_ui(!self.freeze, |ui| {
            ComboBox::from_id_salt("source")
                .selected_text(analyzer.source.name())
                .width(96.0)
                .show_ui(ui, |ui| {
                    for source in Source::ALL {
                        ui.selectable_value(&mut analyzer.source, source, source.name());
                    }
                })
                .response
                .on_hover_text("What the spectrum shows. This doesn't change the sound.");
        });
        ui.toggle_value(&mut self.freeze, "Freeze");
        ui.menu_button("Settings", |ui| {
            ui.set_min_width(360.0);
            row(ui, "Level range", "dB", |ui| {
                for range in [60.0, 90.0, 120.0] {
                    ui.selectable_value(&mut analyzer.range, range, range.to_string());
                }
            });
            let project_rate = self.shared.project_rate();
            let mut rates = SAMPLE_RATES.to_vec();
            if !rates.contains(&project_rate) {
                rates.push(project_rate);
                rates.sort_by(f32::total_cmp);
            }
            row(ui, "Frequency range", "Hz sample rate", |ui| {
                for rate in rates {
                    let is_current = analyzer.graph_rate(project_rate) == rate;
                    let hint = format!("Shows frequencies up to {} kHz", rate / 2_000.0);
                    let choice = ui.selectable_label(is_current, rate.to_string());
                    if choice.on_hover_text(hint).clicked() {
                        analyzer.chosen_rate = Some(ChosenRate { rate, project_rate });
                    }
                }
            });
            row(ui, "FFT window size", "samples", |ui| {
                for size in WINDOW_SIZES {
                    ui.selectable_value(&mut analyzer.window_size, size, size.to_string());
                }
            });
            row(ui, "Fall rate", "dB per second", |ui| {
                for rate in [15.0, 40.0, 120.0] {
                    ui.selectable_value(&mut analyzer.fall_rate, rate, rate.to_string());
                }
            });
            row(ui, "Tilt", "dB per octave", |ui| {
                for tilt in [0.0, 3.0, 4.5, 6.0] {
                    ui.selectable_value(&mut analyzer.tilt, tilt, tilt.to_string());
                }
            });
        });

        let set = &mut self.editing.setter(host);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add_space(14.0); // The resize corner
            toggle(ui, set, &[&self.params.bypass], "Bypass");
            toggle(ui, set, &[&self.params.invert_phase], "Invert phase");
            number(ui, set, &self.params.output_gain);
            ui.label(RichText::new("Output").color(theme::DIM));
        });
    }
}

/// A line in the settings menu: a name, the choices and their unit.
fn row(ui: &mut Ui, name: &str, unit: &str, choices: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        let (area, _) = ui.allocate_exact_size(vec2(110.0, 20.0), Sense::hover());
        ui.painter().text(
            area.left_center(),
            Align2::LEFT_CENTER,
            name,
            FontId::proportional(12.0),
            theme::DIM,
        );
        choices(ui);
        ui.label(RichText::new(unit).color(theme::DIM));
    });
}
