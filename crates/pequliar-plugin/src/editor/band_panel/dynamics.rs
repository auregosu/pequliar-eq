// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The part of the band panel for bands whose gain follows the sound.

use egui::{
    Align2, Button, FontId, Rect, Response, RichText, Sense, Stroke, Ui, UiBuilder, pos2, vec2,
};
use nice_plug::context::gui::GuiContext;
use pequliar_dsp::LinearPhase;

use super::{
    detector::detector_button,
    thresholds::{self, Heard},
};
use crate::{
    Task,
    audio::LONGEST_WITH_DYNAMICS,
    choices::CurveChoice,
    editor::{
        App,
        graph::each,
        skin::{colors, framed},
        widgets::{
            Icon, Quantity, colored_button,
            icons::{HasIcon, beside},
            knob,
        },
    },
    params::BandParams,
    shared::{Listen, ListenSource},
};

pub const WIDTH: f32 = 190.0;
const BUTTON_WIDTH: f32 = 70.0;

impl App {
    /// `main` is the index of the main band.
    pub fn dynamics(&mut self, ui: &mut Ui, area: Rect, main: usize, host: &GuiContext) {
        let bands = self.graph.selected.in_dynamics_panel(&self.params);
        let Some(shown) = bands.first().copied() else {
            return;
        };
        let set = &mut self.editing.setter(host);
        let is_possible = self.params.allows_dynamics();

        let line = Stroke::new(1.0, colors().border);
        ui.painter()
            .vline(area.left(), area.y_range().shrink(12.0), line);
        let mut area = area;
        area.min.x += 8.0;
        area.max.x -= 14.0;

        let is_on = bands.iter().all(|band| band.dynamics.on.value());
        let color = if is_on && is_possible && shown.on.value() {
            colors().band(main)
        } else {
            colors().text_dim
        };
        let at = |x: f32, y: f32, width: f32, height: f32| {
            Rect::from_min_size(area.min + vec2(x, y), vec2(width, height))
        };
        inside(ui, at(0.0, 5.0, 20.0, 20.0), |ui| {
            let hint = if is_on {
                "Turn the dynamics off"
            } else {
                "Turn the dynamics on"
            };
            if colored_button(ui, Icon::Power, color, hint).clicked() {
                for band in &bands {
                    set.set(&band.dynamics.on, !is_on);
                }
            }
        });
        if !is_possible {
            let place = at(26.0, 7.0, area.width() - 26.0, 30.0);
            too_long(ui, place, self.shared.sample_rate().into());
        }
        ui.add_enabled_ui(is_possible, |ui| {
            if is_possible {
                ui.painter().text(
                    pos2(area.left() + 24.0, area.top() + 15.0),
                    Align2::LEFT_CENTER,
                    "Threshold",
                    FontId::proportional(11.0),
                    colors().text_dim,
                );
                let heard = |band: &BandParams| {
                    let is_heard = band.is_active() && band.dynamics.on.value();
                    let activity = &self.shared.activity[self.params.index_of(band)];
                    is_heard.then(|| Heard {
                        level: activity.level(),
                        thresholds: activity.thresholds(),
                    })
                };
                let numbers = at(76.0, 6.0, area.width() - 76.0, 18.0);
                thresholds::numbers(ui, set, &bands, heard, numbers);
                let slider = at(2.0, 26.0, area.width() - 4.0, 10.0);
                thresholds::slider(ui, set, &bands, heard, color, slider);
            }

            // The names are as low as those of the large knobs.
            let small = vec2(46.0, 30.0);
            let knobs = Rect::from_min_max(pos2(area.left(), area.bottom() - 70.0), area.max);
            inside(ui, knobs, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    let attacks = each(&bands, |band| &band.dynamics.attack);
                    let releases = each(&bands, |band| &band.dynamics.release);
                    let quantity = Quantity::Time;
                    knob(ui, set, &attacks, quantity, "Attack", color, small);
                    knob(ui, set, &releases, quantity, "Release", color, small);
                });
            });
        });

        let buttons = Rect::from_min_max(
            pos2(area.right() - BUTTON_WIDTH, area.bottom() - 66.0),
            area.max,
        );
        inside(ui, buttons, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.spacing_mut().button_padding = vec2(2.0, 0.0);
            ui.spacing_mut().interact_size.y = 0.0;
            if detector_button(ui, set, &bands, &self.shared).clicked() {
                self.executor.execute_gui(Task::AskForRouting);
            }
            let curve = shown.dynamics.curve.value();
            let (name, other) = match curve {
                CurveChoice::Linear => ("Linear", CurveChoice::Smooth),
                CurveChoice::Smooth => ("Smooth", CurveChoice::Linear),
            };
            let hint = "How the gain moves between the thresholds. Linear: every dB of the level \
                        moves it equally far. Smooth: it starts and stops gently, and moves \
                        faster in the middle.";
            let button = small_button(ui, curve.icon(), name, false, false);
            if button.on_hover_text(hint).clicked() {
                for band in &bands {
                    set.set(&band.dynamics.curve, other);
                }
            }
            // egui forgets a click that takes long, but not a drag.
            let button = small_button(ui, Some(Icon::Listen), "Listen", false, false);
            let button = button.interact(Sense::drag());
            let hint = "Hold to hear the sound that the band reacts to";
            if button.on_hover_text(hint).is_pointer_button_down_on() {
                self.graph.heard_detector = Some(Listen {
                    range: shown.detected_range(&shown.target()),
                    source: ListenSource::Detector(self.params.index_of(shown)),
                });
            }
        });
    }
}

/// Says why nothing happens.
fn too_long(ui: &Ui, area: Rect, sample_rate: f64) {
    // The menu for the length also shows more samples at higher sample rates.
    let longest = LinearPhase::length_of(LONGEST_WITH_DYNAMICS, sample_rate);
    let text = format!("Not possible with more than {longest} samples");
    let font = FontId::proportional(11.0);
    let text = ui
        .painter()
        .layout(text, font, colors().warning, area.width());
    ui.painter().galley(area.min, text, colors().warning);
}

pub fn small_button(
    ui: &mut Ui,
    icon: Option<Icon>,
    name: &str,
    is_on: bool,
    is_warning: bool,
) -> Response {
    let color = match (is_warning, is_on) {
        (true, _) => colors().warning,
        (false, true) => colors().accent,
        (false, false) => colors().text,
    };
    let atoms = beside(ui.ctx(), icon, RichText::new(name).size(11.0), color);
    framed(ui, is_on, |ui| {
        // Unlike a minimum size, this puts the text in the middle.
        ui.add_sized([BUTTON_WIDTH, 18.0], Button::new(atoms).selected(is_on))
    })
}

fn inside(ui: &mut Ui, area: Rect, contents: impl FnOnce(&mut Ui)) {
    ui.scope_builder(UiBuilder::new().max_rect(area), contents);
}
