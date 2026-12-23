// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! The settings of the selected bands, below the graph.

use egui::{Label, RichText, Ui};
use nice_plug::context::gui::GuiContext;
use pequliar_dsp::Shape;

use super::{
    App,
    controls::{Quantity, arrow, choice, knob, toggle},
    selection::each,
    theme,
};

impl App {
    pub fn band_panel(&mut self, ui: &mut Ui, host: &GuiContext) {
        let Some(main) = self.graph.selected.main() else {
            let hint = "Double-click the graph to add a band. Drag it to move it, scroll over it to \
                        change its Q, and right-click it for more.\n\
                        Drag over an empty space to select several bands.\n\
                        Hold Ctrl for finer steps, and Shift to hear only the frequencies under the \
                        mouse. Scroll to hear more or less of them.";
            ui.centered_and_justified(|ui| ui.label(RichText::new(hint).color(theme::DIM)));
            return;
        };

        // Go to another band only once this one is drawn.
        let mut step = None;
        let can_step = self.graph.selected.can_step(&self.params);
        let bands = self.graph.selected.bands(&self.params);
        let set = &mut self.editing.setter(host);
        let mut delete = false;
        let color = theme::band_color(main);

        ui.vertical(|ui| {
            ui.set_width(100.0);
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                let mut step_button = |ui: &mut Ui, forward: bool, hint: &str| {
                    ui.add_enabled_ui(can_step, |ui| {
                        if arrow(ui, forward, hint).clicked() {
                            step = Some(forward);
                        }
                    });
                };
                step_button(ui, false, "Previous band");
                // Always equally wide, so that the arrows stay under the mouse.
                let name = RichText::new(format!("Band {}", main + 1));
                let name = Label::new(name.strong().color(color));
                ui.add_sized([56.0, 20.0], name);
                step_button(ui, true, "Next band");
            });
            if bands.len() > 1 {
                let others = format!("+ {} more", bands.len() - 1);
                ui.label(RichText::new(others).size(11.0).color(theme::DIM));
            }
            ui.add_space(4.0);
            toggle(ui, set, &each(&bands, |band| &band.on), "On");
        });
        // Leave out bands that a control does nothing for, unless that is all
        // of them. Then the control is grey.
        let those_with = |uses: fn(Shape) -> bool| {
            let mut with = bands.clone();
            with.retain(|band| uses(band.filter_shape()));
            let any = !with.is_empty();
            (any, if any { with } else { bands.clone() })
        };
        ui.vertical(|ui| {
            ui.set_width(270.0);
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let shapes = each(&bands, |band| &band.shape);
                choice(ui, set, &shapes, "Shape", 120.0);
                let (any, with) = those_with(Shape::uses_slope);
                ui.add_enabled_ui(any, |ui| {
                    let slopes = each(&with, |band| &band.slope);
                    choice(ui, set, &slopes, "Slope", 110.0);
                });
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let placements = each(&bands, |band| &band.placement);
                choice(ui, set, &placements, "Placement", 120.0);
                delete = ui.button(self.graph.selected.delete_label()).clicked();
            });
            ui.add_space(4.0);
            self.graph
                .selected
                .invert_gain_button(ui, &self.params, set);
        });
        ui.add_space(12.0);
        let frequencies = each(&bands, |band| &band.frequency);
        let quantity = Quantity::Frequency;
        knob(ui, set, &frequencies, quantity, "Frequency", color);
        let (any, with) = those_with(Shape::uses_gain);
        ui.add_enabled_ui(any, |ui| {
            let gains = each(&with, |band| &band.gain);
            knob(ui, set, &gains, Quantity::Gain, "Gain", color);
        });
        let (any, with) = those_with(Shape::uses_q);
        ui.add_enabled_ui(any, |ui| {
            let qs = each(&with, |band| &band.q);
            knob(ui, set, &qs, Quantity::Q, "Q", color);
        });
        if delete {
            self.delete_selected(host);
        }
        if let Some(forward) = step {
            self.graph.selected.step(&self.params, forward);
        }
    }
}
