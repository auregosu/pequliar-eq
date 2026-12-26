// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Buttons, with an icon, with text or with both.

use egui::{Button, Color32, Response, Sense, Ui, Vec2, WidgetText};
use nice_plug::params::BoolParam;

use super::icons::{Icon, LARGE};
use crate::editor::{
    edit::Setter,
    skin::{colors, framed},
};

/// How large the button around it is.
const BUTTON: Vec2 = Vec2::splat(22.0);

/// A button without text. The hint says what it does.
pub fn icon_button(ui: &mut Ui, icon: Icon, hint: impl Into<WidgetText>) -> Response {
    colored_button(ui, icon, colors().text, hint)
}

/// The same with an icon in another color, for one that also shows a state.
pub fn colored_button(
    ui: &mut Ui,
    icon: Icon,
    color: Color32,
    hint: impl Into<WidgetText>,
) -> Response {
    button(ui, icon, color, Color32::TRANSPARENT, hint)
}

/// The same for one that stays pressed while something is on.
pub fn icon_switch(
    ui: &mut Ui,
    is_on: &mut bool,
    icon: Icon,
    hint: impl Into<WidgetText>,
) -> Response {
    let (color, fill) = if *is_on {
        (colors().accent, ui.visuals().selection.bg_fill)
    } else {
        (colors().text, Color32::TRANSPARENT)
    };
    let response = button(ui, icon, color, fill, hint);
    if response.clicked() {
        *is_on = !*is_on;
    }
    response
}

/// `fill` is the background while the mouse is somewhere else.
fn button(
    ui: &mut Ui,
    icon: Icon,
    color: Color32,
    fill: Color32,
    hint: impl Into<WidgetText>,
) -> Response {
    let (area, response) = ui.allocate_exact_size(BUTTON, Sense::click());
    let widgets = &ui.visuals().widgets;
    let fill = if response.is_pointer_button_down_on() {
        widgets.active.weak_bg_fill
    } else if response.hovered() {
        widgets.hovered.weak_bg_fill
    } else {
        fill
    };
    let corners = widgets.inactive.corner_radius;
    ui.painter().rect_filled(area, corners, fill);
    icon.draw(ui.painter(), area.center(), LARGE, color);
    response.on_hover_text(hint)
}

/// A button or a line of a menu that stays pressed while something is on.
pub fn pressed_button(ui: &mut Ui, is_on: bool, icon: Icon, name: &str) -> Response {
    let color = if is_on {
        colors().accent
    } else {
        colors().text
    };
    let atoms = icon.with(ui.ctx(), name, color);
    framed(ui, is_on, |ui| ui.add(Button::selectable(is_on, atoms)))
}

/// Turns the bands on, or off if all of them are on.
pub fn toggle(
    ui: &mut Ui,
    set: &mut Setter,
    params: &[&BoolParam],
    icon: Icon,
    name: &str,
) -> Response {
    let on = params.iter().all(|param| param.value());
    let response = pressed_button(ui, on, icon, name);
    if response.clicked() {
        for param in params {
            set.set(*param, !on);
        }
    }
    response
}

/// A line of a menu that does something. It is grey while that is not possible.
pub fn entry(ui: &mut Ui, is_possible: bool, icon: Icon, name: &str) -> Response {
    let atoms = icon.with(ui.ctx(), name, colors().text);
    ui.add_enabled(is_possible, Button::new(atoms))
}
