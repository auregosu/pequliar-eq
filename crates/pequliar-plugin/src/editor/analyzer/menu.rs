// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the spectrum shows: the menu, and a button for each of the two sounds.

use egui::{Button, Color32, RichText, Ui, vec2};

use super::Source;
use crate::{
    Task,
    choices::Sound,
    editor::{
        App,
        skin::{colors, framed},
        state::AnalyzerSettings,
        tracks::{NAME_LENGTH, cut, track_names},
        widgets::dropdown,
    },
};

/// The buttons have less space for a name than the menu.
const BUTTON_LETTERS: usize = 12;
/// Long names of tracks shouldn't push the rest of the lower bar away.
const MENU_WIDTH: f32 = 112.0;

impl App {
    /// `auxiliary` are the sounds from other tracks that the graph could show.
    pub fn source_menu(
        &mut self,
        ui: &mut Ui,
        settings: &mut AnalyzerSettings,
        auxiliary: &[Sound],
    ) {
        let source = self.analyzer.source();
        let routing = self.shared.routing().clone();
        let routing = routing.as_ref();
        let names = |source| match source {
            Source::LeftAndRight => ["Left", "Right"].map(str::to_owned),
            Source::MidAndSide => ["Mid", "Side"].map(str::to_owned),
            Source::Tracks(sound) => track_names(sound, auxiliary, routing, &self.track_name),
            _ => ["Before", "After"].map(str::to_owned),
        };

        let shown = settings.shown(source);
        for (index, (shown, name)) in shown.into_iter().zip(names(source)).enumerate() {
            // Each button has the color of its spectrum.
            let (fill, text) = if *shown {
                (colors().spectra()[index].gamma_multiply(0.4), colors().text)
            } else {
                (Color32::TRANSPARENT, colors().text_dim)
            };
            let button = Button::new(RichText::new(cut(&name, BUTTON_LETTERS)).color(text))
                .fill(fill)
                .min_size(vec2(56.0, 0.0));
            let response = framed(ui, false, |ui| ui.add(button));
            if response.clicked() {
                *shown = !*shown;
            }
            if matches!(source, Source::Tracks(_)) {
                response.on_hover_text(name);
            }
        }

        let name = |source| match source {
            Source::Full => "Full".to_owned(),
            Source::Left => "Left".to_owned(),
            Source::Right => "Right".to_owned(),
            Source::Side => "Side".to_owned(),
            Source::LeftAndRight | Source::MidAndSide | Source::Tracks(_) => names(source)
                .map(|name| cut(&name, NAME_LENGTH))
                .join(" + "),
        };
        // A frozen picture can't show another part of the sound.
        let size = vec2(MENU_WIDTH, ui.spacing().interact_size.y);
        let layout = *ui.layout();
        ui.allocate_ui_with_layout(size, layout, |ui| {
            if self.analyzer.is_frozen {
                ui.disable();
            }
            let menu = dropdown("source", MENU_WIDTH)
                .selected_text(name(source))
                .truncate()
                // Enough for all choices without scrolling.
                .height(400.0);
            let response = framed(ui, false, |ui| {
                let menu = menu.show_ui(ui, |ui| {
                    let mut choice = |ui: &mut Ui, choice: Source| {
                        if ui
                            .selectable_label(source == choice, name(choice))
                            .clicked()
                        {
                            settings.source = choice;
                        }
                    };
                    for own in Source::OWN {
                        choice(ui, own);
                    }
                    if !auxiliary.is_empty() {
                        ui.separator();
                    }
                    for sound in auxiliary {
                        choice(ui, Source::Tracks(*sound));
                    }
                });
                menu.response
            });
            if response.clicked() {
                // The user may have renamed one of the other tracks.
                self.executor.execute_gui(Task::AskForRouting);
            }
            response.on_hover_text(
                "What the spectrum shows. This doesn't change the sound. Other tracks are here \
                 while a dynamic band reacts to them.",
            );
        });
    }
}
