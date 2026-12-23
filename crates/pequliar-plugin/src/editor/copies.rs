// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! Copying bands, also from one Pequliar to another.

use std::sync::Mutex;

use nice_plug::params::Param;

use super::edit::Setter;
use crate::params::{BandParams, PlacementChoice, ShapeChoice, SlopeChoice};

/// The bands that were copied last. A DAW usually loads the plugin only once,
/// for all tracks together, so every Pequliar sees the same ones.
static COPIED: Mutex<Vec<BandCopy>> = Mutex::new(Vec::new());

/// All settings of a band.
#[derive(Clone, Copy)]
pub struct BandCopy {
    on: bool,
    shape: ShapeChoice,
    slope: SlopeChoice,
    placement: PlacementChoice,
    frequency: f32,
    gain: f32,
    q: f32,
}

impl BandCopy {
    pub fn of(band: &BandParams) -> Self {
        Self {
            on: band.on.value(),
            shape: band.shape.value(),
            slope: band.slope.value(),
            placement: band.placement.value(),
            frequency: band.frequency.value(),
            gain: band.gain.value(),
            q: band.q.value(),
        }
    }

    /// A band as it is when the user adds it.
    pub fn new(band: &BandParams, shape: ShapeChoice, frequency: f32, gain: f32) -> Self {
        Self {
            on: true,
            shape,
            slope: band.slope.default_plain_value(),
            placement: band.placement.default_plain_value(),
            frequency,
            gain,
            q: band.q.default_plain_value(),
        }
    }

    /// Makes `band` exist with these settings.
    pub fn write(&self, band: &BandParams, set: &mut Setter) {
        set.set(&band.shape, self.shape);
        set.set(&band.slope, self.slope);
        set.set(&band.placement, self.placement);
        set.set(&band.frequency, self.frequency);
        set.set(&band.gain, self.gain);
        set.set(&band.q, self.q);
        set.set(&band.on, self.on);
        set.set(&band.used, true);
    }
}

pub fn copy(bands: Vec<BandCopy>) {
    *COPIED.lock().unwrap_or_else(|error| error.into_inner()) = bands;
}

pub fn copied() -> Vec<BandCopy> {
    COPIED
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .clone()
}
