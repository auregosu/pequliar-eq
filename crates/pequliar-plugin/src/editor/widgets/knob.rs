// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Knobs, and a slider.

use std::f32::consts::PI;

use egui::{
    Align2, Color32, CursorIcon, FontId, Rect, Response, Sense, Stroke, Ui, Vec2,
    epaint::PathShape, pos2, vec2,
};
use nice_plug::params::{FloatParam, Param};

use super::{
    movement::{Quantity, drag, drag_by, wheel},
    number::typed_value,
};
use crate::{
    editor::{
        edit::Setter,
        skin::{self, colors},
    },
    params::MAX_GAIN,
};

/// How far the ring around the gain knob is from the knob itself.
const RING_DISTANCE: f32 = 6.0;

/// A round knob with its value above and its name below.
///
/// Drag up or down or use the mouse wheel to turn it, double-click it to reset
/// it, and click the value to type a new one. `size` is the width of the whole
/// control and of the knob itself.
pub fn knob(
    ui: &mut Ui,
    set: &mut Setter,
    params: &[&FloatParam],
    quantity: Quantity,
    name: &str,
    color: Color32,
    size: Vec2,
) {
    let places = KnobPlaces::new(ui, size);
    let response = ui.interact(
        places.circle,
        ui.scope_id().with(params[0].name()),
        Sense::click_and_drag(),
    );
    drag(ui, set, params, quantity, &response);
    draw_knob(ui, places.circle, params[0], color);
    knob_name(ui, &places, name);
    typed_value(ui, set, params, quantity, places.value);
    if ui.is_enabled() && ui.rect_contains_pointer(places.whole) {
        wheel(ui, set, params, quantity);
    }
}

/// The knob for the gain of dynamic bands, with a ring around it for their range.
/// `shift` is how far the dynamics have moved the gain now.
pub fn gain_knob(
    ui: &mut Ui,
    set: &mut Setter,
    gains: &[&FloatParam],
    ranges: &[&FloatParam],
    shift: f32,
    color: Color32,
    size: Vec2,
) {
    let places = KnobPlaces::new(ui, size);
    let circle = places.circle;
    let id = ui.scope_id().with(gains[0].name());
    let around = circle.expand(RING_DISTANCE + 3.0);
    let response = ui.interact(around, id, Sense::click_and_drag());
    let is_on_ring = is_on_ring(ui, &response, circle);
    let params = if is_on_ring { ranges } else { gains };
    drag(ui, set, params, Quantity::Gain, &response);
    let is_ring_hovered = is_on_ring && response.contains_pointer();
    if is_on_ring {
        response.on_hover_text("Dynamic range: how far the sound can move the gain");
    }

    draw_knob(ui, circle, gains[0], color);
    let (gain, range) = (gains[0], ranges[0]);
    let range_db = range.value();
    let end = |by: f32| gain.preview_normalized((gain.value() + by).clamp(-MAX_GAIN, MAX_GAIN));
    let ring = |ends, width, color| arc(ui, circle, RING_DISTANCE, ends, width, color);
    let ring_color = if is_ring_hovered {
        colors().text_dim
    } else {
        colors().border
    };
    ring((0.0, 1.0), 1.5, ring_color);
    ring((end(0.0), end(range_db)), 3.0, color.gamma_multiply(0.6));
    ring((end(0.0), end(shift)), 3.0, colors().accent);
    // The ring is open at the bottom.
    ui.painter().text(
        circle.center() + vec2(0.0, circle.height() / 2.0 - 3.0),
        Align2::CENTER_CENTER,
        "Range",
        FontId::proportional(9.5),
        colors().text_dim,
    );
    let area = places.name.translate(vec2(0.0, 1.0));
    typed_value(ui, set, ranges, Quantity::Gain, area);
    // The ring needs a little space.
    let area = places.value.translate(vec2(0.0, -4.0));
    typed_value(ui, set, gains, Quantity::Gain, area);
    if ui.rect_contains_pointer(places.whole) {
        wheel(ui, set, params, Quantity::Gain);
    }
}

/// Whether the mouse is on the ring and not on the knob inside. This stays the
/// same during a drag.
fn is_on_ring(ui: &Ui, response: &Response, knob: Rect) -> bool {
    let id = response.id.with("ring");
    if response.dragged() && !response.drag_started() || response.drag_stopped() {
        return ui.data(|data| data.get_temp(id)).unwrap_or(false);
    }
    let mouse = ui.input(|input| {
        let pointer = &input.pointer;
        pointer.press_origin().or(pointer.hover_pos())
    });
    let is_on_ring = response.contains_pointer()
        && mouse.is_some_and(|mouse| mouse.distance(knob.center()) > knob.width() / 2.0);
    ui.data_mut(|data| data.insert_temp(id, is_on_ring));
    is_on_ring
}

/// Where the parts of a knob go.
struct KnobPlaces {
    whole: Rect,
    value: Rect,
    circle: Rect,
    name: Rect,
}

impl KnobPlaces {
    fn new(ui: &mut Ui, size: Vec2) -> Self {
        const VALUE_HEIGHT: f32 = 18.0;
        const NAME_HEIGHT: f32 = 22.0;

        let height = VALUE_HEIGHT + size.y + NAME_HEIGHT;
        let (whole, _) = ui.allocate_exact_size(vec2(size.x, height), Sense::hover());
        let (value, rest) = whole.split_top_bottom_at_y(whole.top() + VALUE_HEIGHT);
        let (circle, name) = rest.split_top_bottom_at_y(rest.top() + size.y);
        Self {
            whole,
            value,
            circle: Rect::from_center_size(circle.center(), Vec2::splat(size.y)),
            name,
        }
    }
}

fn knob_name(ui: &Ui, places: &KnobPlaces, name: &str) {
    let color = if ui.is_enabled() {
        colors().text_dim
    } else {
        colors().border
    };
    ui.painter().text(
        places.name.center_top() - vec2(0.0, 1.0),
        Align2::CENTER_TOP,
        name,
        FontId::proportional(11.0),
        color,
    );
}

fn draw_knob(ui: &Ui, area: Rect, param: &FloatParam, color: Color32) {
    let color = if ui.is_enabled() {
        color
    } else {
        colors().border
    };
    let value = param.unmodulated_normalized_value();
    arc(ui, area, 0.0, (0.0, 1.0), 3.0, colors().border);
    // Gain fills from the middle, the others from the left.
    let start = if param.default_plain_value() == 0.0 {
        0.5
    } else {
        0.0
    };
    arc(ui, area, 0.0, (start, value), 3.0, color);

    let center = area.center();
    let radius = area.width() / 2.0 - 3.0;
    let face = Rect::from_center_size(center, Vec2::splat(2.0 * (radius - 5.0)));
    if !skin::knob(ui.painter(), face) {
        let fill = ui.visuals().widgets.inactive.bg_fill;
        ui.painter().circle_filled(center, radius - 5.0, fill);
    }
    let direction = vec2(knob_angle(value).cos(), knob_angle(value).sin());
    // The line gets shorter with the knob.
    let line = [radius * 0.46, radius - 7.0];
    ui.painter().line_segment(
        line.map(|distance| center + direction * distance),
        Stroke::new(2.0, colors().text),
    );
}

/// Draws an arc between two values, at a `distance` outside the usual one.
fn arc(ui: &Ui, knob: Rect, distance: f32, (from, to): (f32, f32), width: f32, color: Color32) {
    let radius = knob.width() / 2.0 - 3.0 + distance;
    let points = (0..=32)
        .map(|step| {
            let at = knob_angle(from + (to - from) * step as f32 / 32.0);
            knob.center() + radius * vec2(at.cos(), at.sin())
        })
        .collect();
    ui.painter()
        .add(PathShape::line(points, Stroke::new(width, color)));
}

/// Where a value from 0 to 1 is on a knob: from half past seven to half past four.
fn knob_angle(value: f32) -> f32 {
    PI * (0.75 + 1.5 * value)
}

/// A horizontal slider that fills from its default value. Drag it, or double-click
/// it to reset it.
pub fn slider(ui: &Ui, set: &mut Setter, param: &FloatParam, area: Rect) -> Response {
    let id = ui.scope_id().with((param.name(), "slider"));
    let response = ui
        .interact(area, id, Sense::click_and_drag())
        .on_hover_cursor(CursorIcon::ResizeHorizontal);
    let change = response.drag_delta().x / area.width();
    drag_by(ui, set, &[param], Quantity::Percent, &response, change);

    let bar = area.shrink2(vec2(0.0, 2.0));
    let x = |value: f32| bar.left() + value * bar.width();
    let start = x(param.default_normalized_value());
    let end = x(param.unmodulated_normalized_value());
    let painter = ui.painter();
    painter.rect_filled(bar, 3.0, colors().border);
    let filled = Rect::from_x_y_ranges(start.min(end)..=start.max(end), bar.y_range());
    painter.rect_filled(filled, 0.0, colors().accent.gamma_multiply(0.6));
    painter.vline(start, bar.y_range(), Stroke::new(1.0, colors().text_dim));
    let handle = Rect::from_center_size(pos2(end, area.center().y), vec2(4.0, area.height()));
    let color = if response.hovered() || response.dragged() {
        colors().accent
    } else {
        colors().text
    };
    painter.rect_filled(handle, 2.0, color);
    response
}
