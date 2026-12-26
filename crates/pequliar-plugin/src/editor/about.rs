// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The logo, and the small window behind it that says what this plugin is.

use egui::{
    Button, Color32, Label, OpenUrl, Popup, PopupCloseBehavior, Response, RichText, Sense, Ui,
    Vec2, vec2,
};
use nice_plug::prelude::Plugin;

use super::{App, assets, skin::colors, widgets::Icon};
use crate::{
    Pequliar, Task, manual,
    updates::{self, Update},
};

const WIDTH: f32 = 250.0;
const LICENSE: &str = "https://www.gnu.org/licenses/gpl-3.0.html";

impl App {
    /// A click on the logo opens the window.
    pub fn about(&self, ui: &mut Ui) {
        let logo = logo(ui, vec2(160.0, 28.0)).on_hover_text("About this plugin");
        let is_open = Popup::is_id_open(ui.ctx(), Popup::default_response_id(&logo));
        if logo.clicked() && !is_open && updates::start() {
            self.executor.execute_background(Task::LookForUpdate);
        }
        Popup::menu(&logo)
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
            .gap(6.0)
            .show(|ui| {
                ui.set_width(WIDTH);
                ui.spacing_mut().item_spacing.y = 6.0;
                contents(ui);
            });
    }
}

fn contents(ui: &mut Ui) {
    let line = |text: String| RichText::new(text).color(colors().text_dim);
    ui.horizontal(|ui| {
        ui.label(RichText::new(Pequliar::NAME).size(16.0));
        ui.label(line(Pequliar::VERSION.to_owned()));
    });
    ui.label("Thanks for using this plugin!");
    ui.label(line(format!(
        "Made by {} and a clanker friend",
        Pequliar::VENDOR
    )));
    ui.separator();
    let hint = format!("Works offline. It is also at {}", manual::WIKI);
    if button(ui, Icon::External, "Manual", &hint).clicked() {
        open(ui, &manual::unpack());
    }
    link(ui, Icon::External, "Source code", updates::SOURCE);
    link(ui, Icon::External, "License: GNU GPL 3 or later", LICENSE);
    match updates::current() {
        Update::Newer(version) => {
            let text = format!("Download version {version}");
            link(ui, Icon::Update, &text, updates::DOWNLOADS);
        }
        Update::UpToDate => note(ui, Icon::UpToDate, "No updates available"),
        Update::Failed => note(ui, Icon::Update, "Couldn't look for updates"),
        Update::Unknown | Update::Looking(_) => note(ui, Icon::Update, "Looking for updates..."),
    }
}

fn link(ui: &mut Ui, icon: Icon, text: &str, address: &str) {
    if button(ui, icon, text, address).clicked() {
        open(ui, address);
    }
}

fn button(ui: &mut Ui, icon: Icon, text: &str, hint: &str) -> Response {
    let atoms = icon.with(ui.ctx(), text, colors().accent);
    ui.button(atoms).on_hover_text(hint)
}

/// Opens a page in the browser.
fn open(ui: &Ui, address: &str) {
    ui.open_url(OpenUrl::new_tab(address));
}

/// Looks like a link, but does nothing.
fn note(ui: &mut Ui, icon: Icon, text: &str) {
    let atoms = icon.with(ui.ctx(), text, colors().text_dim);
    let button = Button::new(atoms).fill(Color32::TRANSPARENT);
    ui.add(button.sense(Sense::hover()));
}

/// The logo in this size at most, or the name of the plugin while there is no logo.
fn logo(ui: &mut Ui, largest: Vec2) -> Response {
    const FILE: &str = "logo";

    let Some(size) = assets::size(ui.ctx(), FILE) else {
        let name = RichText::new("PEQULIAR EQ")
            .size(16.0)
            .color(colors().accent);
        return ui.add(Label::new(name).sense(Sense::click()));
    };
    let size = size * (largest / size).min_elem();
    let (area, response) = ui.allocate_exact_size(size, Sense::click());
    assets::draw(ui.painter(), FILE, area);
    response
}
