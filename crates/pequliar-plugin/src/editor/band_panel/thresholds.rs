// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! A slider with two handles for the thresholds of dynamic bands, on top of a
//! meter for the level that they are compared with.

use std::time::Instant;

use egui::{
    Align2, Color32, CursorIcon, FontId, Id, PointerButton, Pos2, Rect, Response, Sense, Ui, pos2,
    vec2,
};

use crate::{
    editor::{
        edit::Setter,
        skin::colors,
        widgets::{Quantity, WHEEL_PAUSE, speed, typed_number, wheel_clicks},
    },
    params::{BandParams, MAX_THRESHOLD, MIN_THRESHOLD},
};

const HANDLE_WIDTH: f32 = 4.0;
/// How close to a handle the mouse has to be, in points.
const REACH: f32 = 6.0;
/// How far one click of the mouse wheel moves the thresholds, in dB.
const WHEEL_STEP: f32 = 0.5;

/// What a band reacts to at this moment, in dB.
#[derive(Debug, Clone, Copy)]
pub struct Heard {
    pub level: f32,
    pub thresholds: [f32; 2],
}

/// What the user takes hold of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Low,
    High,
    /// The space between the handles, which moves both.
    Both,
}

/// One movement with the mouse or the wheel. Parameters follow with a delay, so
/// this remembers where the thresholds of each band really are.
#[derive(Clone)]
struct Movement {
    part: Part,
    thresholds: Vec<[f32; 2]>,
    last_change: Instant,
}

impl Movement {
    fn new(
        part: Part,
        bands: &[&BandParams],
        heard: &impl Fn(&BandParams) -> Option<Heard>,
    ) -> Self {
        Self {
            part,
            thresholds: bands.iter().map(|band| shown(band, heard(band))).collect(),
            last_change: Instant::now(),
        }
    }

    fn apply(&mut self, by: f32, bands: &[&BandParams], set: &mut Setter) {
        self.last_change = Instant::now();
        for (band, thresholds) in bands.iter().zip(&mut self.thresholds) {
            *thresholds = moved(*thresholds, self.part, by);
            write(band, *thresholds, set);
        }
    }
}

/// The limits stop the handles, and so does the other handle.
fn moved([low, high]: [f32; 2], part: Part, by: f32) -> [f32; 2] {
    match part {
        Part::Low => [(low + by).clamp(MIN_THRESHOLD, high), high],
        Part::High => [low, (high + by).clamp(low, MAX_THRESHOLD)],
        Part::Both => {
            let by = by.clamp(MIN_THRESHOLD - low, MAX_THRESHOLD - high);
            [low + by, high + by]
        }
    }
}

/// Only between [`begin`] and [`end`].
fn write(band: &BandParams, thresholds: [f32; 2], set: &mut Setter) {
    let params = &band.dynamics;
    if params.auto_thresholds.value() {
        set.set(&params.auto_thresholds, false);
    }
    set.change(&params.min_threshold, thresholds[0]);
    set.change(&params.max_threshold, thresholds[1]);
}

fn begin(bands: &[&BandParams], set: &mut Setter) {
    for band in bands {
        set.begin(&band.dynamics.min_threshold);
        set.begin(&band.dynamics.max_threshold);
    }
}

fn end(bands: &[&BandParams], set: &mut Setter) {
    for band in bands {
        set.end(&band.dynamics.min_threshold);
        set.end(&band.dynamics.max_threshold);
    }
}

/// Where the thresholds of a band are now, also if they are automatic.
fn shown(band: &BandParams, heard: Option<Heard>) -> [f32; 2] {
    match heard {
        Some(heard) if band.dynamics.auto_thresholds.value() => heard
            .thresholds
            .map(|threshold| threshold.clamp(MIN_THRESHOLD, MAX_THRESHOLD)),
        _ => band.dynamics.thresholds(),
    }
}

/// `heard` is `None` for a band that reacts to nothing now.
pub fn slider(
    ui: &mut Ui,
    set: &mut Setter,
    bands: &[&BandParams],
    heard: impl Fn(&BandParams) -> Option<Heard>,
    color: Color32,
    area: Rect,
) {
    let id = ui.scope_id().with("thresholds");
    let response = ui.interact(area.expand2(vec2(4.0, 4.0)), id, Sense::click_and_drag());
    let now = heard(bands[0]);
    let is_auto = bands[0].dynamics.auto_thresholds.value();
    let points_per_db = area.width() / (MAX_THRESHOLD - MIN_THRESHOLD);
    let x = |db: f32| {
        area.left() + (db.clamp(MIN_THRESHOLD, MAX_THRESHOLD) - MIN_THRESHOLD) * points_per_db
    };
    let handles = shown(bands[0], now).map(x);

    let grip = id.with("drag");
    if response.drag_started_by(PointerButton::Primary)
        && let Some(mouse) = ui.input(|input| input.pointer.press_origin())
    {
        begin(bands, set);
        let movement = Movement::new(part_at(mouse, handles), bands, &heard);
        ui.data_mut(|data| data.insert_temp(grip, movement));
    }
    let held: Option<Movement> = ui.data(|data| data.get_temp(grip));
    let part = match (&held, response.hover_pos()) {
        (Some(movement), _) => Some(movement.part),
        (None, mouse) => mouse.map(|mouse| part_at(mouse, handles)),
    };
    if let Some(mut movement) = held {
        // It takes a few points until egui calls it a drag. They count as well.
        let delta = if response.drag_started() {
            response.total_drag_delta().unwrap_or_default()
        } else {
            response.drag_delta()
        };
        let by = delta.x / points_per_db * speed(ui);
        if by != 0.0 {
            movement.apply(by, bands, set);
        }
        if response.dragged() {
            ui.data_mut(|data| data.insert_temp(grip, movement));
        } else {
            end(bands, set);
            ui.data_mut(|data| data.remove::<Movement>(grip));
        }
    }
    if response.double_clicked() {
        for band in bands {
            set.set(&band.dynamics.auto_thresholds, true);
        }
    }
    if let Some(part) = part.filter(|_| ui.is_enabled()) {
        wheel(ui, set, bands, &heard, part, id);
    }

    draw(ui, now, handles, is_auto, part, color, area, x);
    let cursor = if part == Some(Part::Both) {
        CursorIcon::Grab
    } else {
        CursorIcon::ResizeHorizontal
    };
    explain(response.on_hover_cursor(cursor));
}

fn wheel(
    ui: &Ui,
    set: &mut Setter,
    bands: &[&BandParams],
    heard: &impl Fn(&BandParams) -> Option<Heard>,
    part: Part,
    id: Id,
) {
    let clicks = wheel_clicks(ui);
    if clicks == 0.0 {
        return;
    }
    let id = id.with("wheel");
    let mut movement = ui
        .data(|data| data.get_temp::<Movement>(id))
        .filter(|movement| movement.last_change.elapsed() < WHEEL_PAUSE)
        .filter(|movement| movement.thresholds.len() == bands.len())
        .unwrap_or_else(|| Movement::new(part, bands, heard));
    begin(bands, set);
    movement.apply(WHEEL_STEP * clicks, bands, set);
    end(bands, set);
    ui.data_mut(|data| data.insert_temp(id, movement));
}

/// Outside of the handles, the nearest one counts.
fn part_at(mouse: Pos2, [low, high]: [f32; 2]) -> Part {
    let (to_low, to_high) = ((mouse.x - low).abs(), (mouse.x - high).abs());
    let is_between = (low..high).contains(&mouse.x);
    if is_between && to_low.min(to_high) > REACH {
        Part::Both
    } else if to_low < to_high || (to_low == to_high && mouse.x < low) {
        Part::Low
    } else {
        Part::High
    }
}

#[expect(clippy::too_many_arguments)]
fn draw(
    ui: &Ui,
    now: Option<Heard>,
    handles: [f32; 2],
    is_auto: bool,
    part: Option<Part>,
    color: Color32,
    area: Rect,
    x: impl Fn(f32) -> f32,
) {
    let painter = ui.painter();
    let bar = area.shrink2(vec2(0.0, area.height() / 2.0 - 2.5));
    painter.rect_filled(bar, 2.5, colors().graph);
    // Automatic thresholds are nowhere while nothing can be heard.
    if !ui.is_enabled() || (is_auto && now.is_none()) {
        return;
    }
    let [low, high] = handles;
    let between = Rect::from_x_y_ranges(low..=high, bar.y_range());
    painter.rect_filled(between, 0.0, color.gamma_multiply(0.35));
    if let Some(now) = now {
        let mut filled = bar;
        filled.set_right(x(now.level));
        painter.rect_filled(filled, 2.5, color);
    }
    for (at, own) in [(low, Part::Low), (high, Part::High)] {
        let color = match part {
            Some(part) if part == own || part == Part::Both => colors().accent,
            _ if is_auto => colors().text_dim,
            _ => colors().text,
        };
        let size = vec2(HANDLE_WIDTH, area.height() + 1.0);
        let handle = Rect::from_center_size(pos2(at, area.center().y), size);
        painter.rect_filled(handle, 1.5, color);
    }
}

/// Both thresholds as numbers, or "Auto". `area` ends where the numbers do.
pub fn numbers(
    ui: &mut Ui,
    set: &mut Setter,
    bands: &[&BandParams],
    heard: impl Fn(&BandParams) -> Option<Heard>,
    area: Rect,
) {
    const NUMBER_WIDTH: f32 = 31.0;
    const FONT_SIZE: f32 = 11.5;

    let first = &bands[0].dynamics;
    if first.auto_thresholds.value() {
        let area = Rect::from_min_max(pos2(area.right() - 32.0, area.top()), area.max);
        let response = ui.interact(area, ui.scope_id().with("auto"), Sense::click());
        let color = match (ui.is_enabled(), response.hovered()) {
            (false, _) => colors().border,
            (true, false) => colors().text,
            (true, true) => colors().accent,
        };
        let font = FontId::proportional(12.5);
        let painter = ui.painter();
        painter.text(
            area.right_center(),
            Align2::RIGHT_CENTER,
            "Auto",
            font,
            color,
        );
        if response.clicked() {
            // Keep them where they are now.
            begin(bands, set);
            Movement::new(Part::Both, bands, &heard).apply(0.0, bands, set);
            end(bands, set);
        }
        response
            .on_hover_text("The thresholds follow the average level. Click to set them yourself.");
        return;
    }

    let font = FontId::proportional(FONT_SIZE);
    let word = |right: f32, text: &str| {
        let at = pos2(right, area.center().y);
        let painter = ui.painter();
        painter.text(
            at,
            Align2::RIGHT_CENTER,
            text,
            font.clone(),
            colors().text_dim,
        );
    };
    word(area.right(), "dB");
    word(area.right() - 16.0 - NUMBER_WIDTH, "to");
    let number = |right: f32| Rect::from_x_y_ranges(right - NUMBER_WIDTH..=right, area.y_range());
    let is_turned_around = first.min_threshold.value() > first.max_threshold.value();
    let places = [
        number(area.right() - 16.0 - NUMBER_WIDTH - 11.0),
        number(area.right() - 16.0),
    ];
    for (index, place) in places.into_iter().enumerate() {
        let params: Vec<_> = bands
            .iter()
            .map(|band| {
                if (index == 1) != is_turned_around {
                    &band.dynamics.max_threshold
                } else {
                    &band.dynamics.min_threshold
                }
            })
            .collect();
        typed_number(ui, set, &params, Quantity::Gain, FONT_SIZE, place);
    }
}

fn explain(response: Response) {
    response.on_hover_text(
        "The gain moves while the level is between the two handles. Drag one of them, or the \
         space between them to move both. Double-click for Auto.",
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handles_stop_at_each_other_and_at_the_ends() {
        let start = [-30.0, -20.0];
        for (part, by, end) in [
            (Part::Low, 5.0, [-25.0, -20.0]),
            (Part::Low, 50.0, [-20.0, -20.0]),
            (Part::High, -50.0, [-30.0, -30.0]),
            (Part::High, 50.0, [-30.0, 0.0]),
            (Part::Both, 5.0, [-25.0, -15.0]),
            (Part::Both, 50.0, [-10.0, 0.0]),
            (Part::Both, -100.0, [-80.0, -70.0]),
        ] {
            assert_eq!(moved(start, part, by), end, "{part:?} by {by}");
        }
    }

    #[test]
    fn handles_can_always_be_separated_again() {
        let part = |x, handles| part_at(pos2(x, 0.0), handles);
        assert_eq!(part(49.0, [50.0, 50.0]), Part::Low);
        assert_eq!(part(51.0, [50.0, 50.0]), Part::High);
        assert_eq!(part(52.0, [50.0, 80.0]), Part::Low);
        assert_eq!(part(65.0, [50.0, 80.0]), Part::Both);
        assert_eq!(part(10.0, [50.0, 80.0]), Part::Low);
        assert_eq!(part(99.0, [50.0, 80.0]), Part::High);
    }
}
