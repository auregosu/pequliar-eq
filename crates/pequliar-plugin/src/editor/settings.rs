// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The menu with the settings of the graph, and with the skin.

use egui::{
    Align, Align2, FontId, Id, Layout, OpenUrl, Popup, PopupCloseBehavior, RectAlign, RichText,
    Sense, Ui, vec2,
};

use super::{
    SAMPLE_RATES,
    analyzer::{SMOOTHING_WIDTHS, WINDOW_SIZES},
    assets,
    skin::{self, colors},
    state::{AnalyzerSettings, ChosenRate},
    widgets::{Icon, icon_button},
};

/// The button for the menu. It is at the right end of the header, so the menu opens
/// below it and to the left.
pub fn settings(ui: &mut Ui, analyzer: &mut AnalyzerSettings, project_rate: f32) {
    let button = icon_button(ui, Icon::Settings, "Settings");
    let skins = Id::unique("skins");
    if button.clicked() {
        // Not for every frame, because this reads a folder on the disk.
        ui.data_mut(|data| data.insert_temp(skins, assets::skins()));
    }
    // It stays open, so that the user can try one choice after another.
    let menu = Popup::menu(&button)
        .align(RectAlign::BOTTOM_END)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside);
    menu.show(|ui| {
        ui.set_min_width(360.0);
        row(ui, "Level range", "dB", |ui| {
            for range in [60.0, 90.0, 120.0] {
                ui.selectable_value(&mut analyzer.range, range, range.to_string());
            }
        });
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
        row(ui, "Smoothing", "octave", |ui| {
            for (width, name) in SMOOTHING_WIDTHS {
                ui.selectable_value(&mut analyzer.smoothing, width, name);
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
        ui.add_space(8.0);
        let skins: Vec<String> = ui.data(|data| data.get_temp(skins)).unwrap_or_default();
        skin_choice(ui, &skins);
    });
}

/// This is for all projects, while the settings above belong to one.
fn skin_choice(ui: &mut Ui, skins: &[String]) {
    let current = skin::current();
    row(ui, "Skin", "", |ui| {
        // Someone can have so many that they need several lines.
        let layout = Layout::left_to_right(Align::Center).with_main_wrap(true);
        ui.allocate_ui_with_layout(vec2(300.0, 20.0), layout, |ui| {
            for name in skins {
                let choice = ui.selectable_label(*name == current.name, shown_name(name));
                if choice.on_hover_text("For all projects").clicked() {
                    skin::choose(name);
                }
            }
            let hint = "Open the folder for your own skins";
            if icon_button(ui, Icon::Folder, hint).clicked()
                && let Ok(folder) = assets::create_own_folder()
            {
                ui.open_url(OpenUrl::new_tab(folder.display()));
                // The list has to be read again after the user has added a skin, and that
                // happens when the menu opens.
                ui.close();
            }
        });
    });
    if let Some(problem) = &current.problem {
        // The menu would stretch every line of a longer text to its full width.
        ui.with_layout(Layout::top_down(Align::Min), |ui| {
            ui.label(RichText::new(problem).color(colors().warning));
        });
    }
}

/// The name of a folder, but starting with a capital letter.
fn shown_name(folder: &str) -> String {
    let mut letters = folder.chars();
    let first = letters.next().map(char::to_uppercase);
    first.into_iter().flatten().chain(letters).collect()
}

/// A name, the choices and their unit.
fn row(ui: &mut Ui, name: &str, unit: &str, choices: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        let (area, _) = ui.allocate_exact_size(vec2(110.0, 20.0), Sense::hover());
        ui.painter().text(
            area.left_center(),
            Align2::LEFT_CENTER,
            name,
            FontId::proportional(12.0),
            colors().text_dim,
        );
        choices(ui);
        ui.label(RichText::new(unit).color(colors().text_dim));
    });
}
