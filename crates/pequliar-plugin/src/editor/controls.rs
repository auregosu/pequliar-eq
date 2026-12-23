// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! Knobs, menus and buttons.
//!
//! Each one changes the same parameter of all selected bands. It shows the first
//! of them.

use std::{
    f32::consts::PI,
    time::{Duration, Instant},
};

use egui::{
    Align2, Color32, ComboBox, CursorIcon, Event, FontId, Id, MouseWheelUnit, Popup, Rect,
    Response, Sense, Shape, Stroke, TextEdit, Ui,
    epaint::PathShape,
    text::{CCursor, CCursorRange},
    text_edit::TextEditState,
    vec2,
};
use nice_plug::params::{BoolParam, EnumParam, FloatParam, Param, enums::Enum};

use super::{edit::Setter, keyboard::ctrl_held, theme};

const KNOB_SIZE: f32 = 44.0;
/// How far to drag for the full range, in points.
const DRAG_DISTANCE: f32 = 220.0;
/// Holding Ctrl moves controls this much slower.
const FINE: f32 = 0.1;
/// Turns of the wheel closer together than this count as one movement.
const WHEEL_PAUSE: Duration = Duration::from_millis(500);

/// What a knob stands for, which decides how it moves.
#[derive(Debug, Clone, Copy)]
pub enum Quantity {
    Gain,
    Frequency,
    Q,
}

impl Quantity {
    /// The value after turning the mouse wheel by some clicks.
    fn turned(self, value: f32, clicks: f32) -> f32 {
        match self {
            Self::Gain => value + 0.5 * clicks,
            // One semitone.
            Self::Frequency => value * (clicks / 12.0).exp2(),
            Self::Q => value * (clicks / 4.0).exp2(),
        }
    }

    /// Where another band goes that started at `start`, when the first one goes
    /// from `first_start` to `first`. This keeps their distance on the graph.
    fn followed(self, start: f32, first_start: f32, first: f32) -> f32 {
        match self {
            Self::Gain => start + first - first_start,
            Self::Frequency | Self::Q => start * first / first_start,
        }
    }
}

/// How fast to move now.
pub fn speed(ui: &Ui) -> f32 {
    if ctrl_held(ui) { FINE } else { 1.0 }
}

/// One movement of a knob, with the mouse or the wheel.
///
/// Parameters follow with a delay and may snap to steps, so this remembers
/// where the movement really is.
#[derive(Clone)]
struct Slide {
    /// Where each parameter was at the start.
    starts: Vec<f32>,
    /// Where the first one is now, from 0 to 1.
    position: f32,
    last_change: Instant,
}

impl Slide {
    fn new(params: &[&FloatParam]) -> Self {
        Self {
            starts: params.iter().map(|param| param.value()).collect(),
            position: params[0].unmodulated_normalized_value(),
            last_change: Instant::now(),
        }
    }

    fn apply(&mut self, set: &mut Setter, params: &[&FloatParam], quantity: Quantity) {
        self.last_change = Instant::now();
        set.change_normalized(params[0], self.position);
        let first = params[0].preview_plain(self.position);
        for (param, start) in params.iter().zip(&self.starts).skip(1) {
            set.change(*param, quantity.followed(*start, self.starts[0], first));
        }
    }
}

/// Turns the bands on, or off if all of them are on.
pub fn toggle(ui: &mut Ui, set: &mut Setter, params: &[&BoolParam], name: &str) -> Response {
    let on = params.iter().all(|param| param.value());
    let response = ui.add(egui::Button::selectable(on, name));
    if response.clicked() {
        for param in params {
            set.set(*param, !on);
        }
    }
    response
}

/// A small button with a triangle that points left or right.
pub fn arrow(ui: &mut Ui, to_the_right: bool, hint: &str) -> Response {
    let (area, response) = ui.allocate_exact_size(vec2(18.0, 20.0), Sense::click());
    let response = response.on_hover_text(hint);
    let widgets = &ui.visuals().widgets;
    let (fill, color) = match (ui.is_enabled(), response.hovered()) {
        (false, _) => (Color32::TRANSPARENT, theme::GRID_CENTER),
        (true, false) => (widgets.inactive.weak_bg_fill, theme::TEXT),
        (true, true) => (widgets.hovered.weak_bg_fill, theme::TEXT),
    };
    ui.painter().rect_filled(area, 4.0, fill);
    let side = if to_the_right { 1.0 } else { -1.0 };
    let corners = [vec2(-3.0, -4.5), vec2(4.0, 0.0), vec2(-3.0, 4.5)];
    let corners = corners.map(|corner| area.center() + vec2(corner.x * side, corner.y));
    ui.painter()
        .add(Shape::convex_polygon(corners.to_vec(), color, Stroke::NONE));
    response
}

pub fn choice<T: Enum + PartialEq + 'static>(
    ui: &mut Ui,
    set: &mut Setter,
    params: &[&EnumParam<T>],
    name: &str,
    width: f32,
) {
    let text = if is_same(params) {
        params[0].to_string()
    } else {
        "Mixed".to_owned()
    };
    ComboBox::from_id_salt(params[0].name())
        .selected_text(text)
        .width(width)
        .height(300.0)
        .show_ui(ui, |ui| choices(ui, set, params))
        .response
        .on_hover_text(name);
}

/// All choices of a parameter below each other, for in a menu.
pub fn choices<T: Enum + PartialEq + 'static>(
    ui: &mut Ui,
    set: &mut Setter,
    params: &[&EnumParam<T>],
) {
    let current = is_same(params).then(|| params[0].value().to_index());
    for (index, name) in T::variants().iter().enumerate() {
        if ui.selectable_label(current == Some(index), *name).clicked() {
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

/// A round knob with its name above and its value below.
///
/// Drag up or down or use the mouse wheel to turn it, double-click it to reset
/// it, and click the value to type a new one.
pub fn knob(
    ui: &mut Ui,
    set: &mut Setter,
    params: &[&FloatParam],
    quantity: Quantity,
    name: &str,
    color: Color32,
) {
    let param = params[0];
    let (area, _) = ui.allocate_exact_size(vec2(84.0, 92.0), Sense::hover());
    let color = if ui.is_enabled() {
        color
    } else {
        theme::GRID_CENTER
    };
    let text_color = if ui.is_enabled() {
        theme::DIM
    } else {
        theme::GRID_CENTER
    };
    ui.painter().text(
        area.center_top() + vec2(0.0, 2.0),
        Align2::CENTER_TOP,
        name,
        FontId::proportional(11.0),
        text_color,
    );

    let circle = Rect::from_center_size(
        area.center_top() + vec2(0.0, 18.0 + KNOB_SIZE / 2.0),
        vec2(KNOB_SIZE, KNOB_SIZE),
    );
    let response = ui.interact(
        circle,
        ui.scope_id().with(param.name()),
        Sense::click_and_drag(),
    );
    drag(ui, set, params, quantity, &response);
    draw_knob(ui, circle, param, color);

    let value = Rect::from_center_size(area.center_bottom() - vec2(0.0, 13.0), vec2(80.0, 18.0));
    typed_value(ui, set, params, quantity, value);
    if ui.is_enabled() && ui.rect_contains_pointer(area) {
        wheel(ui, set, params, quantity);
    }
}

/// Only the value, in dB. Drag it up or down, use the mouse wheel, or click it
/// to type.
pub fn number(ui: &mut Ui, set: &mut Setter, param: &FloatParam) {
    let (area, _) = ui.allocate_exact_size(vec2(72.0, 22.0), Sense::hover());
    ui.painter().rect_filled(area, 4.0, theme::PANEL);
    typed_value(ui, set, &[param], Quantity::Gain, area);
    if ui.rect_contains_pointer(area) {
        wheel(ui, set, &[param], Quantity::Gain);
    }
}

fn drag(
    ui: &Ui,
    set: &mut Setter,
    params: &[&FloatParam],
    quantity: Quantity,
    response: &Response,
) {
    let response = response.clone().on_hover_cursor(CursorIcon::ResizeVertical);
    let id = response.id.with("drag");
    if response.drag_started() {
        for param in params {
            set.begin(*param);
        }
        ui.data_mut(|data| data.insert_temp(id, Slide::new(params)));
    }
    let change = -response.drag_delta().y / DRAG_DISTANCE * speed(ui);
    if response.dragged()
        && change != 0.0
        && let Some(mut slide) = ui.data(|data| data.get_temp::<Slide>(id))
    {
        slide.position = (slide.position + change).clamp(0.0, 1.0);
        slide.apply(set, params, quantity);
        ui.data_mut(|data| data.insert_temp(id, slide));
    }
    if response.drag_stopped() {
        for param in params {
            set.end(*param);
        }
    }
    if response.double_clicked() {
        for param in params {
            set.set_normalized(*param, param.default_normalized_value());
        }
    }
}

/// How far the mouse wheel turned since the last frame. Holding Ctrl makes this
/// smaller. An open menu gets the wheel for itself.
pub fn wheel_clicks(ui: &Ui) -> f32 {
    if Popup::is_any_open(ui.ctx()) {
        return 0.0;
    }
    // egui's own scrolling changes its meaning while Ctrl or Shift is held.
    let clicks: f32 = ui.input(|input| {
        let clicks = input.events.iter().map(|event| match event {
            Event::MouseWheel { unit, delta, .. } => match unit {
                MouseWheelUnit::Point => delta.y / 50.0,
                MouseWheelUnit::Line | MouseWheelUnit::Page => delta.y,
            },
            _ => 0.0,
        });
        clicks.sum()
    });
    clicks * speed(ui)
}

/// Moves the parameters with the mouse wheel. Call this while the mouse is over
/// them.
pub fn wheel(ui: &Ui, set: &mut Setter, params: &[&FloatParam], quantity: Quantity) {
    let clicks = wheel_clicks(ui);
    if clicks == 0.0 || params.is_empty() {
        return;
    }

    let id = Id::unique(("wheel", params[0].name()));
    let mut slide = ui
        .data(|data| data.get_temp::<Slide>(id))
        .filter(|slide| slide.last_change.elapsed() < WHEEL_PAUSE)
        .filter(|slide| slide.starts.len() == params.len())
        .unwrap_or_else(|| Slide::new(params));
    let value = params[0].preview_plain(slide.position);
    let value = quantity.turned(value, clicks);
    slide.position = params[0].preview_normalized(value).clamp(0.0, 1.0);
    for param in params {
        set.begin(*param);
    }
    slide.apply(set, params, quantity);
    for param in params {
        set.end(*param);
    }
    ui.data_mut(|data| data.insert_temp(id, slide));
}

fn draw_knob(ui: &Ui, area: Rect, param: &FloatParam, color: Color32) {
    // From half past seven to half past four.
    let angle = |value: f32| PI * (0.75 + 1.5 * value);
    let center = area.center();
    let radius = area.width() / 2.0 - 3.0;
    let arc = |from: f32, to: f32, color| {
        let points = (0..=32)
            .map(|step| {
                let at = angle(from + (to - from) * step as f32 / 32.0);
                center + radius * vec2(at.cos(), at.sin())
            })
            .collect();
        ui.painter()
            .add(PathShape::line(points, Stroke::new(3.0, color)));
    };

    let value = param.unmodulated_normalized_value();
    arc(0.0, 1.0, theme::GRID_CENTER);
    // Gain fills from the middle, the others from the left.
    let start = if param.default_plain_value() == 0.0 {
        0.5
    } else {
        0.0
    };
    arc(start, value, color);
    ui.painter()
        .circle_filled(center, radius - 5.0, ui.visuals().widgets.inactive.bg_fill);
    let direction = vec2(angle(value).cos(), angle(value).sin());
    ui.painter().line_segment(
        [
            center + direction * (radius - 14.0),
            center + direction * (radius - 7.0),
        ],
        Stroke::new(2.0, theme::TEXT),
    );
}

fn typed_value(
    ui: &mut Ui,
    set: &mut Setter,
    params: &[&FloatParam],
    quantity: Quantity,
    area: Rect,
) {
    let param = params[0];
    let id = ui.scope_id().with((param.name(), "text"));
    let editing: Option<String> = ui.data(|data| data.get_temp(id));

    let Some(mut text) = editing else {
        let text = param.normalized_value_to_string(param.unmodulated_normalized_value(), true);
        let response = ui.interact(area, id.with("label"), Sense::click_and_drag());
        drag(ui, set, params, quantity, &response);
        let color = match (ui.is_enabled(), response.hovered()) {
            (false, _) => theme::GRID_CENTER,
            (true, false) => theme::TEXT,
            (true, true) => theme::CURVE,
        };
        ui.painter().text(
            area.center(),
            Align2::CENTER_CENTER,
            &text,
            FontId::proportional(12.5),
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
        .font(FontId::proportional(12.5))
        .align(Align2::CENTER_CENTER)
        .margin(vec2(2.0, 1.0));
    let response = ui.put(area, field);
    if response.lost_focus() {
        let cancelled = ui.input(|input| input.key_pressed(egui::Key::Escape));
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
