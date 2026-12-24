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
    Align2, Button, Color32, CursorIcon, Direction, Event, FontId, Id, IntoAtoms, Layout,
    MouseWheelUnit, Order, Popup, Rect, Response, Sense, Stroke, TextEdit, Ui, UiBuilder, Vec2,
    epaint::PathShape,
    pos2,
    text::{CCursor, CCursorRange},
    text_edit::TextEditState,
    vec2,
};
use nice_plug::params::{BoolParam, EnumParam, FloatParam, Param, enums::Enum};

use super::{
    edit::Setter,
    icons::{self, HasIcon, Icon, dropdown},
    keyboard::{alt_held, shift_held},
    skin::{self, colors, framed},
};
use crate::params::MAX_GAIN;

/// How far to drag for the full range, in points.
const DRAG_DISTANCE: f32 = 220.0;
/// How far the ring around the gain knob is from the knob itself.
const RING_DISTANCE: f32 = 6.0;
/// Holding Alt moves controls this much slower.
const FINE: f32 = 0.1;
/// Turns of the wheel closer together than this count as one movement.
pub const WHEEL_PAUSE: Duration = Duration::from_millis(500);

/// What a knob stands for, which decides how it moves.
#[derive(Debug, Clone, Copy)]
pub enum Quantity {
    /// Anything in dB.
    Gain,
    Frequency,
    Q,
    Time,
    Percent,
}

impl Quantity {
    /// The value after turning the mouse wheel by some clicks.
    fn turned(self, value: f32, clicks: f32) -> f32 {
        match self {
            Self::Gain => value + 0.5 * clicks,
            // One semitone.
            Self::Frequency => value * (clicks / 12.0).exp2(),
            Self::Q | Self::Time => value * (clicks / 4.0).exp2(),
            Self::Percent => value + 5.0 * clicks,
        }
    }

    /// Where another band goes that started at `start`, when the first one goes
    /// from `first_start` to `first`. This keeps their distance on the graph.
    fn followed(self, start: f32, first_start: f32, first: f32) -> f32 {
        match self {
            Self::Gain | Self::Percent => start + first - first_start,
            Self::Frequency | Self::Q | Self::Time => start * first / first_start,
        }
    }
}

/// How fast to move now.
pub fn speed(ui: &Ui) -> f32 {
    if alt_held(ui) { FINE } else { 1.0 }
}

/// One movement of a knob, with the mouse or the wheel.
///
/// Parameters follow with a delay and may snap to steps, so this remembers
/// where the movement really is.
#[derive(Clone)]
pub struct Slide {
    /// Where each parameter was at the start.
    starts: Vec<f32>,
    /// Where the first one is now, from 0 to 1.
    position: f32,
    last_change: Instant,
}

impl Slide {
    pub fn new(params: &[&FloatParam]) -> Self {
        Self {
            starts: params.iter().map(|param| param.value()).collect(),
            position: params[0].unmodulated_normalized_value(),
            last_change: Instant::now(),
        }
    }

    /// Moves the first parameter to `value`, and the others along with it.
    pub fn move_to(
        &mut self,
        value: f32,
        set: &mut Setter,
        params: &[&FloatParam],
        quantity: Quantity,
    ) {
        self.position = params[0].preview_normalized(value);
        self.apply(set, params, quantity);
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

pub fn choice<T: Enum + PartialEq + HasIcon + 'static>(
    ui: &mut Ui,
    set: &mut Setter,
    params: &[&EnumParam<T>],
    name: &str,
    width: f32,
) {
    let shown = if is_same(params) {
        let icon = params[0].value().icon();
        icons::beside(ui.ctx(), icon, params[0].to_string(), colors().text)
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
        let atoms = icons::beside(ui.ctx(), choice.icon(), *name, color);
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

/// Lets the user drag something up and down.
fn drag(
    ui: &Ui,
    set: &mut Setter,
    params: &[&FloatParam],
    quantity: Quantity,
    response: &Response,
) {
    let response = response.clone().on_hover_cursor(CursorIcon::ResizeVertical);
    let change = -response.drag_delta().y / DRAG_DISTANCE;
    drag_by(ui, set, params, quantity, &response, change);
}

/// `change` is how far the mouse has moved since the last frame, compared to the
/// distance for the full range.
fn drag_by(
    ui: &Ui,
    set: &mut Setter,
    params: &[&FloatParam],
    quantity: Quantity,
    response: &Response,
    change: f32,
) {
    let id = response.id.with("drag");
    if response.drag_started() {
        for param in params {
            set.begin(*param);
        }
        ui.data_mut(|data| data.insert_temp(id, Slide::new(params)));
    }
    let change = change * speed(ui);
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

/// How far the mouse wheel turned since the last frame. Holding Alt makes this
/// smaller. An open menu gets the wheel for itself.
pub fn wheel_clicks(ui: &Ui) -> f32 {
    let is_in_menu = ui.layer_id().order == Order::Foreground;
    if Popup::is_any_open(ui.ctx()) && !is_in_menu {
        return 0.0;
    }
    // egui's own scrolling changes its meaning while Ctrl or Shift is held.
    // So does macOS, where a wheel scrolls sideways with Shift.
    let is_sideways = cfg!(target_os = "macos") && shift_held(ui);
    let clicks: f32 = ui.input(|input| {
        let clicks = input.events.iter().map(|event| match event {
            Event::MouseWheel { unit, delta, .. } => {
                let turned = if is_sideways {
                    delta.x + delta.y
                } else {
                    delta.y
                };
                match unit {
                    MouseWheelUnit::Point => turned / 50.0,
                    MouseWheelUnit::Line | MouseWheelUnit::Page => turned,
                }
            }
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

/// Where a value from 0 to 1 is on a knob: from half past seven to half past four.
fn knob_angle(value: f32) -> f32 {
    PI * (0.75 + 1.5 * value)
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
