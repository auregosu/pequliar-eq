// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! Everything that happens after the bands: the values at the bottom of the window,
//! and the menu that appears while the mouse is over them.

use std::time::{Duration, Instant};

use egui::{
    Align, Align2, Button, CornerRadius, FontId, Frame, Id, Popup, PopupCloseBehavior, Rect,
    RectAlign, Response, RichText, Sense, SetOpenCommand, Stroke, StrokeKind, Ui, Vec2, vec2,
};
use nice_plug::params::BoolParam;

use super::{
    controls::{Quantity, knob, slider, typed_value, wheel},
    edit::Setter,
    fade,
    icons::Icon,
    skin::{colors, framed},
};
use crate::{params::EqParams, shared::Shared};

/// The menu is as wide as the values below it, so that they look like one thing.
const WIDTH: f32 = 180.0;
const HEIGHT: f32 = 24.0;
const MARGIN: f32 = 10.0;
const RADIUS: u8 = 6;
/// A mouse that only passes by shouldn't open the menu.
const OPENS_AFTER: Duration = Duration::from_millis(100);
/// The mouse can slip over the edge of the menu for a moment.
const CLOSES_AFTER: Duration = Duration::from_millis(300);

pub struct OutputMenu {
    is_open: bool,
    /// Where the menu was in the last frame.
    menu: Rect,
    /// Since when the menu should open or close.
    waiting_since: Option<Instant>,
}

impl Default for OutputMenu {
    fn default() -> Self {
        Self {
            is_open: false,
            menu: Rect::NOTHING,
            waiting_since: None,
        }
    }
}

impl OutputMenu {
    pub fn show(&mut self, ui: &mut Ui, set: &mut Setter, params: &EqParams, shared: &Shared) {
        let (area, response) = ui.allocate_exact_size(vec2(WIDTH, HEIGHT), Sense::hover());
        self.follow_mouse(ui, &response);
        draw(ui, area, params, self.is_open);
        // An open menu gets the wheel, so ask for it from in there.
        let is_over_values = response.hovered();
        let turn_gain = |ui: &Ui, set: &mut Setter| {
            if is_over_values {
                wheel(ui, set, &[&params.output_gain], Quantity::Gain);
            }
        };
        if !self.is_open {
            turn_gain(ui, set);
        }

        let top = CornerRadius {
            nw: 2 * RADIUS,
            ne: 2 * RADIUS,
            sw: 0,
            se: 0,
        };
        let frame = Frame::new()
            .fill(colors().panel)
            .stroke(Stroke::new(1.0, colors().border))
            .corner_radius(top)
            .inner_margin(MARGIN);
        let shown = Popup::from_response(&response)
            .open_memory(SetOpenCommand::Bool(self.is_open))
            .align(RectAlign::TOP)
            .gap(0.0)
            .close_behavior(PopupCloseBehavior::IgnoreClicks)
            .frame(frame)
            .show(|ui| {
                // The border lies inside the width of the values.
                ui.set_width(WIDTH - 2.0 * MARGIN - 2.0);
                turn_gain(ui, set);
                menu(ui, set, params, shared);
            });
        self.menu = shown.map_or(Rect::NOTHING, |shown| shown.response.rect);
    }

    /// The menu is open while the mouse is over the values or the menu itself, and
    /// while the user is still busy with something in it.
    fn follow_mouse(&mut self, ui: &Ui, values: &Response) {
        let id = Popup::default_response_id(values);
        let another_is_open = Popup::is_any_open(ui.ctx()) && !Popup::is_id_open(ui.ctx(), id);
        let should_open = if self.is_open {
            let (mouse, pressed_at) =
                ui.input(|input| (input.pointer.hover_pos(), input.pointer.press_origin()));
            // A knob can lead the mouse out of the menu.
            let is_near = [mouse, pressed_at]
                .into_iter()
                .flatten()
                .any(|position| self.menu.contains(position) || values.rect.contains(position));
            is_near || self.has_focus(ui)
        } else {
            values.hovered()
        };
        let should_open = should_open && !another_is_open;

        if should_open == self.is_open {
            self.waiting_since = None;
            return;
        }
        let since = *self.waiting_since.get_or_insert_with(Instant::now);
        let wait = if should_open {
            OPENS_AFTER
        } else {
            CLOSES_AFTER
        };
        if since.elapsed() >= wait || another_is_open {
            self.is_open = should_open;
            self.waiting_since = None;
        }
    }

    /// Whether the user is typing a number into the menu.
    fn has_focus(&self, ui: &Ui) -> bool {
        let field: Option<Id> = ui.memory(egui::Memory::focused);
        field
            .and_then(|field| ui.ctx().read_response(field))
            .is_some_and(|field| self.menu.contains_rect(field.rect))
    }
}

/// These show everything that isn't as usual, even while the menu is closed. They
/// aren't a button, so only the open menu gives them a background.
fn draw(ui: &Ui, area: Rect, params: &EqParams, is_open: bool) {
    let opacity = fade::opacity(ui.ctx(), ui.scope_id().with("output"), is_open);
    if opacity > 0.0 {
        let corners = CornerRadius {
            nw: 0,
            ne: 0,
            sw: RADIUS,
            se: RADIUS,
        };
        let fill = ui.visuals().widgets.open.weak_bg_fill;
        let border = Stroke::new(1.0, colors().border);
        let mut painter = ui.painter().clone();
        painter.multiply_opacity(opacity);
        painter.rect(area, corners, fill, border, StrokeKind::Inside);
    }

    let font = FontId::proportional(12.5);
    let mut place = area.left_center() + vec2(17.0, 0.0);
    for (is_shown, icon, color) in [
        (true, Icon::Output, colors().text_dim),
        (params.invert_phase.value(), Icon::Invert, colors().accent),
        (params.auto_gain.value(), Icon::AutoGain, colors().accent),
    ] {
        if is_shown {
            icon.paint(ui.painter(), place, 16.0, color);
            place.x += 20.0;
        }
    }

    // Rounding can leave a zero with a minus sign.
    let gain = (params.output_gain.value() * 10.0).round() / 10.0 + 0.0;
    let scale = params.scale.value();
    for (right, text, is_usual) in [
        (8.0, format!("{gain:.1} dB"), gain == 0.0),
        (62.0, format!("{scale:.0}%"), scale == 100.0),
    ] {
        let color = if is_usual {
            colors().text
        } else {
            colors().accent
        };
        let place = area.right_center() - vec2(right, 0.0);
        let painter = ui.painter();
        painter.text(place, Align2::RIGHT_CENTER, text, font.clone(), color);
    }
}

fn menu(ui: &mut Ui, set: &mut Setter, params: &EqParams, shared: &Shared) {
    ui.spacing_mut().item_spacing = vec2(4.0, 8.0);
    let width = ui.available_width();
    let size = vec2(width, 72.0);
    let gain = [&params.output_gain];
    let quantity = Quantity::Gain;
    knob(
        ui,
        set,
        &gain,
        quantity,
        "Output gain",
        colors().accent,
        size,
    );

    scale(ui, set, params, width);

    ui.horizontal(|ui| {
        let gap = ui.spacing().item_spacing.x;
        let small = vec2((width - 2.0 * gap) / 3.0, 24.0);
        let large = vec2(width - small.x - gap, small.y);
        let invert = switch(ui, set, &params.invert_phase, Icon::Invert, "", small);
        invert.on_hover_text("Invert the phase");
        // While it is on, the button tells what it does now.
        let now = shared.auto_gain().filter(|_| params.auto_gain.value());
        let name = match now {
            Some(gain) => format!("Auto {gain:+.1} dB"),
            None => "Auto gain".to_owned(),
        };
        let auto = switch(ui, set, &params.auto_gain, Icon::AutoGain, &name, large);
        auto.on_hover_text(
            "Keeps the EQ as loud as the original sound, whatever the bands do. The output gain \
             comes on top. For a finished mix, turn this off and add the number to the output \
             gain.",
        );
    });
}

fn scale(ui: &mut Ui, set: &mut Setter, params: &EqParams, width: f32) {
    let (area, _) = ui.allocate_exact_size(vec2(width, 30.0), Sense::hover());
    let (bar, text) = area.split_top_bottom_at_y(area.top() + 10.0);
    let hint = "Makes all bands weaker or stronger, without changing their settings. 0% is like \
                no bands at all, and 200% doubles every gain and slope.";
    slider(ui, set, &params.scale, bar).on_hover_text(hint);
    let text = text.with_min_y(text.top() + 3.0);
    ui.painter().text(
        text.left_center(),
        Align2::LEFT_CENTER,
        "Scale",
        FontId::proportional(11.0),
        colors().text_dim,
    );
    let value = Align2([Align::Max, Align::Center]).align_size_within_rect(vec2(48.0, 17.0), text);
    typed_value(ui, set, &[&params.scale], Quantity::Percent, value);
    if ui.rect_contains_pointer(area) {
        wheel(ui, set, &[&params.scale], Quantity::Percent);
    }
}

fn switch(
    ui: &mut Ui,
    set: &mut Setter,
    param: &BoolParam,
    icon: Icon,
    name: &str,
    size: Vec2,
) -> Response {
    let is_on = param.value();
    let color = if is_on {
        colors().accent
    } else {
        colors().text
    };
    let atoms = icon.with(ui.ctx(), RichText::new(name).size(12.5), color);
    let response = framed(ui, is_on, |ui| {
        ui.add_sized(size, Button::new(atoms).selected(is_on))
    });
    if response.clicked() {
        set.set(param, !is_on);
    }
    response
}
