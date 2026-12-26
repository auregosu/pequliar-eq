// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! How parameters move with the mouse and its wheel.

use std::time::{Duration, Instant};

use egui::{CursorIcon, Event, Id, MouseWheelUnit, Order, Popup, Response, Ui};
use nice_plug::params::{FloatParam, Param};

use crate::editor::{
    edit::Setter,
    keyboard::{alt_held, shift_held},
};

/// How far to drag for the full range, in points.
const DRAG_DISTANCE: f32 = 220.0;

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

/// Lets the user drag something up and down.
pub fn drag(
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
pub fn drag_by(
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
