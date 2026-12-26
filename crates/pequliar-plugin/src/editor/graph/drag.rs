// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Moves the selected bands, or the ends of their dynamic range, with the mouse.

use egui::{Pos2, Response, Ui, Vec2};
use nice_plug::params::FloatParam;

use super::{Axes, selection::Selection};
use crate::{
    editor::{edit::Setter, keyboard::command_held, widgets::speed},
    params::{BandParams, EqParams, MAX_FREQUENCY, MAX_GAIN, MIN_FREQUENCY},
};

/// How far the mouse must move before it is clear in which direction.
const AXIS_DISTANCE: f32 = 4.0;

/// What the user can drag up and down.
#[derive(Clone, Copy, PartialEq)]
pub enum Held {
    Handle,
    /// The end of the dynamic range.
    RangeEnd,
}

impl Held {
    /// What moving this up and down changes.
    fn height(self, band: &BandParams) -> &FloatParam {
        match self {
            Self::Handle => &band.gain,
            Self::RangeEnd => &band.dynamics.range,
        }
    }
}

pub struct Drag {
    /// The band under the mouse. The other selected bands move along.
    pub main: usize,
    pub held: Held,
    bands: Vec<Dragged>,
    /// How far the mouse has moved them.
    distance: Vec2,
    /// The direction that the mouse took first, once that is clear.
    first_axis: Option<Axis>,
    /// Whether the bands stay on that axis, because the user holds Ctrl.
    is_fixed: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Axis {
    Horizontal,
    Vertical,
}

struct Dragged {
    index: usize,
    /// Where the band was, even if that is outside the graph.
    start: Pos2,
    /// What the drag can change, as it was before.
    frequency: f32,
    height: f32,
    has_gain: bool,
    /// What the drag has changed so far.
    changes_frequency: bool,
    changes_height: bool,
}

impl Drag {
    /// Call this when the user takes hold of something that belongs to the band
    /// `main`.
    pub fn new(
        main: usize,
        held: Held,
        selected: &Selection,
        params: &EqParams,
        axes: &Axes,
    ) -> Self {
        let bands = selected.iter().filter_map(|index| {
            let band = &params.bands[index];
            let start = match held {
                Held::Handle => axes.position(band),
                Held::RangeEnd if band.is_dynamic() => axes.range_end(band),
                Held::RangeEnd => return None,
            };
            Some(Dragged {
                index,
                start,
                frequency: band.frequency.value(),
                height: held.height(band).value(),
                has_gain: band.filter_shape().uses_gain(),
                changes_frequency: false,
                changes_height: false,
            })
        });
        Self {
            main,
            held,
            bands: bands.collect(),
            distance: Vec2::ZERO,
            first_axis: None,
            is_fixed: false,
        }
    }

    /// Call this in every frame. `response` is that of the thing that the user
    /// holds.
    pub fn follow(
        &mut self,
        ui: &Ui,
        response: &Response,
        params: &EqParams,
        set: &mut Setter,
        axes: &Axes,
    ) {
        if self.first_axis.is_none()
            && let Some(moved) = response.total_drag_delta()
            && moved.length() >= AXIS_DISTANCE
        {
            self.first_axis = Some(if moved.x.abs() > moved.y.abs() {
                Axis::Horizontal
            } else {
                Axis::Vertical
            });
        }
        // Someone who lets go of the mouse and of Ctrl at the same time wants to
        // keep what they see.
        let was_fixed = self.is_fixed;
        if !response.drag_stopped() {
            self.is_fixed = command_held(ui);
        }
        if response.drag_delta() != Vec2::ZERO || self.is_fixed != was_fixed {
            self.distance += response.drag_delta() * speed(ui);
            self.apply(params, set, axes);
        }
    }

    /// Whether the mouse can move the bands along this axis now.
    fn moves(&self, axis: Axis) -> bool {
        match self.held {
            Held::Handle => !self.is_fixed || self.first_axis == Some(axis),
            Held::RangeEnd => axis == Axis::Vertical,
        }
    }

    /// Moves the bands to where the mouse is. Along an axis that is fixed now, they
    /// go back to where they were before the drag.
    fn apply(&mut self, params: &EqParams, set: &mut Setter, axes: &Axes) {
        let moves_frequency = self.moves(Axis::Horizontal);
        let moves_height = self.moves(Axis::Vertical);
        for dragged in &mut self.bands {
            let band = &params.bands[dragged.index];
            let position = dragged.start + self.distance;

            let frequency = if moves_frequency {
                let frequency = axes.frequency(position.x);
                frequency.clamp(MIN_FREQUENCY, MAX_FREQUENCY)
            } else {
                dragged.frequency
            };
            let is_changed = &mut dragged.changes_frequency;
            change(&band.frequency, frequency, moves_frequency, is_changed, set);

            let height = if moves_height {
                let gain = axes.band_gain(position.y).filter(|_| dragged.has_gain);
                gain.map(|gain| match self.held {
                    Held::Handle => gain,
                    Held::RangeEnd => (gain - band.gain.value()).clamp(-MAX_GAIN, MAX_GAIN),
                })
            } else {
                Some(dragged.height)
            };
            if let Some(height) = height {
                let is_changed = &mut dragged.changes_height;
                let param = self.held.height(band);
                change(param, height, moves_height, is_changed, set);
            }
        }
    }

    /// Call this when the user lets go.
    pub fn finish(&self, params: &EqParams, set: &mut Setter) {
        for dragged in &self.bands {
            let band = &params.bands[dragged.index];
            if dragged.changes_frequency {
                set.end(&band.frequency);
            }
            if dragged.changes_height {
                set.end(self.held.height(band));
            }
        }
    }
}

/// Changes something during a drag. The DAW may record everything that the drag
/// takes hold of, so it leaves a parameter alone until the drag first moves it.
fn change(param: &FloatParam, value: f32, moves: bool, is_changed: &mut bool, set: &mut Setter) {
    if moves && !*is_changed {
        *is_changed = true;
        set.begin(param);
    }
    if *is_changed {
        set.change(param, value);
    }
}
