// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! Where things are on the graph.

use egui::{Pos2, Rect, pos2};

use crate::params::BandParams;

/// The frequency at the left edge. A little lower than what bands can reach, so
/// that none sits on the edge.
pub const LOWEST: f32 = 9.0;
pub const HANDLE_RADIUS: f32 = 8.0;
/// The distance between the points of a curve.
pub const STEP: f32 = 2.0;

/// Translates between the screen, frequencies and gains.
#[derive(Clone, Copy)]
pub struct Scale {
    pub area: Rect,
    /// The height of 0 dB. This is above the center of the area, so the graph
    /// reaches farther down than up.
    pub middle: f32,
    /// The gain at the top, in dB.
    pub gain_range: f32,
    /// The frequency at the right edge.
    pub highest: f32,
    /// The rate at which the audio runs.
    pub sample_rate: f64,
}

impl Scale {
    pub fn x(&self, frequency: f32) -> f32 {
        let share = (frequency / LOWEST).ln() / (self.highest / LOWEST).ln();
        self.area.left() + share * self.area.width()
    }

    pub fn frequency(&self, x: f32) -> f32 {
        let share = (x - self.area.left()) / self.area.width();
        LOWEST * (self.highest / LOWEST).powf(share)
    }

    pub fn y(&self, gain_db: f32) -> f32 {
        self.middle - gain_db / self.gain_range * (self.middle - self.area.top())
    }

    pub fn gain_db(&self, y: f32) -> f32 {
        (self.middle - y) / (self.middle - self.area.top()) * self.gain_range
    }

    /// The highest frequency that the audio can hold.
    pub fn highest_audible(&self) -> f32 {
        self.sample_rate as f32 / 2.0
    }

    /// Where to draw the points of a curve. It ends where the audio does.
    pub fn columns(&self) -> impl Iterator<Item = f32> + use<> {
        let left = self.area.left();
        let end = self.x(self.highest_audible()).min(self.area.right());
        let count = ((end - left) / STEP) as usize;
        (0..=count).map(move |column| left + column as f32 * STEP)
    }

    /// Where a band's frequency and gain are, even if that is above or below the
    /// graph.
    pub fn position(&self, band: &BandParams) -> Pos2 {
        let gain = if band.filter_shape().uses_gain() {
            band.gain.value()
        } else {
            0.0
        };
        pos2(self.x(band.frequency.value()), self.y(gain))
    }

    /// Where to draw a band's handle, so that it always stays in sight.
    pub fn handle(&self, band: &BandParams) -> Pos2 {
        self.in_sight(self.position(band))
    }

    /// Where the end of a band's dynamic range is.
    pub fn range_end(&self, band: &BandParams) -> Pos2 {
        let gain = band.gain.value() + band.dynamic_range();
        pos2(self.x(band.frequency.value()), self.y(gain))
    }

    pub fn in_sight(&self, position: Pos2) -> Pos2 {
        let visible = self.area.y_range().shrink(HANDLE_RADIUS + 13.0);
        pos2(position.x, visible.clamp(position.y))
    }
}
