// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Values that the user can drag, or type after a click.

use egui::{
    Align2, Direction, FontId, Id, Key, Layout, Rect, Sense, TextEdit, Ui, UiBuilder,
    text::{CCursor, CCursorRange},
    text_edit::TextEditState,
    vec2,
};
use nice_plug::params::{FloatParam, Param};

use super::movement::{Quantity, drag};
use crate::editor::{edit::Setter, skin::colors};

/// A value with its unit that can be dragged, or typed after a click.
pub fn typed_value(
    ui: &mut Ui,
    set: &mut Setter,
    params: &[&FloatParam],
    quantity: Quantity,
    area: Rect,
) {
    typed(ui, set, params, quantity, (12.5, true), area);
}

/// The same without the unit, and in any size.
pub fn typed_number(
    ui: &mut Ui,
    set: &mut Setter,
    params: &[&FloatParam],
    quantity: Quantity,
    font_size: f32,
    area: Rect,
) {
    typed(ui, set, params, quantity, (font_size, false), area);
}

fn typed(
    ui: &mut Ui,
    set: &mut Setter,
    params: &[&FloatParam],
    quantity: Quantity,
    (font_size, has_unit): (f32, bool),
    area: Rect,
) {
    let param = params[0];
    let id = ui.scope_id().with((param.name(), "text"));
    let editing: Option<String> = ui.data(|data| data.get_temp(id));

    let Some(mut text) = editing else {
        let value = param.unmodulated_normalized_value();
        let text = param.normalized_value_to_string(value, has_unit);
        let response = ui.interact(area, id.with("label"), Sense::click_and_drag());
        drag(ui, set, params, quantity, &response);
        let color = match (ui.is_enabled(), response.hovered()) {
            (false, _) => colors().border,
            (true, false) => colors().text,
            (true, true) => colors().accent,
        };
        ui.painter().text(
            area.center(),
            Align2::CENTER_CENTER,
            &text,
            FontId::proportional(font_size),
            color,
        );
        if response.clicked() && !response.double_clicked() {
            select_all(ui, id.with("field"), text.chars().count());
            ui.data_mut(|data| data.insert_temp(id, text));
            ui.memory_mut(|memory| memory.request_focus(id.with("field")));
        }
        return;
    };

    let field = TextEdit::singleline(&mut text)
        .id(id.with("field"))
        .font(FontId::proportional(font_size))
        .align(Align2::CENTER_CENTER)
        .margin(vec2(2.0, 1.0));
    // `Ui::put` would tell the layout that this is the last thing so far, and
    // everything below a knob would move up to the number.
    let layout = Layout::centered_and_justified(Direction::TopDown);
    let mut place = ui.new_child(UiBuilder::new().max_rect(area).layout(layout));
    let response = place.add(field);
    if ui.input(|input| input.key_pressed(Key::Tab)) {
        response.surrender_focus();
    }
    if response.lost_focus() {
        let cancelled = ui.input(|input| input.key_pressed(Key::Escape));
        if let (false, Some(value)) = (cancelled, param.string_to_normalized_value(text.trim())) {
            for param in params {
                set.set_normalized(*param, value);
            }
        }
        ui.data_mut(|data| data.remove::<String>(id));
    } else {
        ui.data_mut(|data| data.insert_temp(id, text));
    }
}

/// Selects the text of a field, so that typing replaces it.
fn select_all(ui: &Ui, field: Id, length: usize) {
    let mut state = TextEditState::default();
    let all = CCursorRange::two(CCursor::new(0), CCursor::new(length));
    state.cursor.set_char_range(Some(all));
    state.store(ui.ctx(), field);
}
