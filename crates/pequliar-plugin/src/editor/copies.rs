// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! Copying bands, also from one Pequliar to another.

use std::sync::Mutex;

use nice_plug::params::Param;

use super::edit::Setter;
use crate::params::{
    BandParams, CurveChoice, DetectorRange, DynamicsParams, PlacementChoice, ShapeChoice,
    SlopeChoice, Sound,
};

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
    dynamics: DynamicsCopy,
}

#[derive(Clone, Copy)]
struct DynamicsCopy {
    range: f32,
    on: bool,
    auto_thresholds: bool,
    thresholds: [f32; 2],
    curve: CurveChoice,
    attack: f32,
    release: f32,
    sound: Sound,
    detector_range: DetectorRange,
    trigger: [f32; 2],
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
            dynamics: DynamicsCopy::of(&band.dynamics),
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
            dynamics: DynamicsCopy::new(&band.dynamics),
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
        self.dynamics.write(&band.dynamics, set);
        set.set(&band.on, self.on);
        set.set(&band.used, true);
    }
}

impl DynamicsCopy {
    fn of(params: &DynamicsParams) -> Self {
        Self {
            range: params.range.value(),
            on: params.on.value(),
            auto_thresholds: params.auto_thresholds.value(),
            thresholds: params.thresholds(),
            curve: params.curve.value(),
            attack: params.attack.value(),
            release: params.release.value(),
            sound: params.sound.value(),
            detector_range: params.detector_range.value(),
            trigger: [params.trigger_low.value(), params.trigger_high.value()],
        }
    }

    /// Those of a band whose gain doesn't move.
    fn new(params: &DynamicsParams) -> Self {
        Self {
            range: params.range.default_plain_value(),
            on: params.on.default_plain_value(),
            auto_thresholds: params.auto_thresholds.default_plain_value(),
            thresholds: [&params.min_threshold, &params.max_threshold]
                .map(|threshold| threshold.default_plain_value()),
            curve: params.curve.default_plain_value(),
            attack: params.attack.default_plain_value(),
            release: params.release.default_plain_value(),
            sound: params.sound.default_plain_value(),
            detector_range: params.detector_range.default_plain_value(),
            trigger: [&params.trigger_low, &params.trigger_high]
                .map(|end| end.default_plain_value()),
        }
    }

    fn write(&self, params: &DynamicsParams, set: &mut Setter) {
        set.set(&params.range, self.range);
        set.set(&params.on, self.on);
        set.set(&params.auto_thresholds, self.auto_thresholds);
        set.set(&params.min_threshold, self.thresholds[0]);
        set.set(&params.max_threshold, self.thresholds[1]);
        set.set(&params.curve, self.curve);
        set.set(&params.attack, self.attack);
        set.set(&params.release, self.release);
        set.set(&params.sound, self.sound);
        set.set(&params.detector_range, self.detector_range);
        set.set(&params.trigger_low, self.trigger[0]);
        set.set(&params.trigger_high, self.trigger[1]);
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
