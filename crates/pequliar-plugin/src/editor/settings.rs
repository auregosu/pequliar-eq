// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! The menu with the settings of the graph, and with the skin.

use egui::{
    Align, Align2, FontId, Layout, Popup, PopupCloseBehavior, RectAlign, RichText, Sense, Ui, vec2,
};

use super::{
    SAMPLE_RATES, assets,
    icons::{Icon, icon_button},
    skin::{self, colors},
    spectrum::WINDOW_SIZES,
    state::{AnalyzerSettings, ChosenRate},
};

/// The button for the menu. It is at the right end of the header, so the menu opens
/// below it and to the left.
pub fn settings(ui: &mut Ui, analyzer: &mut AnalyzerSettings, project_rate: f32) {
    let button = icon_button(ui, Icon::Settings, "Settings");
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
        skins(ui);
    });
}

/// This is for all projects, while the settings above belong to one.
fn skins(ui: &mut Ui) {
    let current = skin::current();
    row(ui, "Skin", "", |ui| {
        for name in assets::skins() {
            let choice = ui.selectable_label(name == current.name, shown_name(&name));
            if choice.on_hover_text("For all projects").clicked() {
                skin::choose(&name);
            }
        }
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
