// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Menus, and the choices in them.

use egui::{ComboBox, IntoAtoms, Popup, Response, Ui};
use nice_plug::params::{EnumParam, Param, enums::Enum};

use super::icons::{HasIcon, arrow, beside};
use crate::editor::{
    edit::Setter,
    skin::{colors, framed},
};

/// Opens a menu with a right click.
///
/// If the menu is already open somewhere else, egui would only close it. With
/// another id for every other click, the old menu fades out while the new one
/// appears where the user clicked.
pub fn context_menu(response: &Response, contents: impl FnOnce(&mut Ui)) {
    let id = response.id.with("context menu");
    let mut is_second = response.ctx.data(|data| data.get_temp(id)).unwrap_or(false);
    if response.secondary_clicked() {
        is_second = !is_second;
        response
            .ctx
            .data_mut(|data| data.insert_temp(id, is_second));
    }
    Popup::context_menu(response)
        .id(id.with(is_second))
        .show(contents);
}

/// A menu that shows the current choice.
pub fn dropdown<'a>(id: &str, width: f32) -> ComboBox<'a> {
    ComboBox::from_id_salt(id)
        .width(width)
        .icon(|ui, area, visuals, _| arrow(ui.painter(), area.center(), visuals.text_color()))
}

pub fn choice<T: Enum + PartialEq + HasIcon + 'static>(
    ui: &mut Ui,
    set: &mut Setter,
    params: &[&EnumParam<T>],
    name: &str,
    width: f32,
) {
    let shown = if is_same(params) {
        let icon = params[0].value().icon();
        beside(ui.ctx(), icon, params[0].to_string(), colors().text)
    } else {
        "Mixed".into_atoms()
    };
    let menu = dropdown(params[0].name(), width)
        .selected_text(shown)
        .height(300.0);
    let response = framed(ui, false, |ui| {
        menu.show_ui(ui, |ui| choices(ui, set, params)).response
    });
    response.on_hover_text(name);
}

/// All choices of a parameter below each other, for in a menu.
pub fn choices<T: Enum + PartialEq + HasIcon + 'static>(
    ui: &mut Ui,
    set: &mut Setter,
    params: &[&EnumParam<T>],
) {
    let current = is_same(params).then(|| params[0].value().to_index());
    for (index, name) in T::variants().iter().enumerate() {
        let choice = T::from_index(index);
        let is_current = current == Some(index);
        let color = if is_current {
            colors().accent
        } else {
            colors().text
        };
        let atoms = beside(ui.ctx(), choice.icon(), *name, color);
        if ui.selectable_label(is_current, atoms).clicked() {
            for param in params {
                set.set(*param, T::from_index(index));
            }
            ui.close();
        }
    }
}

fn is_same<T: Enum + PartialEq + 'static>(params: &[&EnumParam<T>]) -> bool {
    params
        .iter()
        .all(|param| param.value() == params[0].value())
}
