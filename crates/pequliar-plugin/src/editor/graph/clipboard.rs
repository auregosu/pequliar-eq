// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Copying bands, also from one Pequliar to another.

use std::sync::Mutex;

use nice_plug::params::{Param, Params, internals::ParamPtr};

use crate::{choices::ShapeChoice, editor::edit::Setter, params::BandParams, shared::lock};

/// The bands that were copied last. A DAW usually loads the plugin only once, for all tracks
/// together, so every Pequliar sees the same ones.
static COPIED: Mutex<Vec<BandCopy>> = Mutex::new(Vec::new());

pub fn copy(bands: Vec<BandCopy>) {
    *lock(&COPIED) = bands;
}

pub fn copied() -> Vec<BandCopy> {
    lock(&COPIED).clone()
}

/// The value of every parameter of a band, from 0 to 1, in the order of [`pointers`].
#[derive(Clone)]
pub struct BandCopy(Vec<f32>);

impl BandCopy {
    pub fn of(band: &BandParams) -> Self {
        // SAFETY: `band` still exists.
        let value = |param: ParamPtr| unsafe { param.unmodulated_normalized_value() };
        Self(pointers(band).map(value).collect())
    }

    /// A band as it is when the user adds it. `defaults` can be any band.
    pub fn new(defaults: &BandParams, shape: ShapeChoice, frequency: f32, gain: f32) -> Self {
        fn change<P: Param>(param: &P, value: P::Plain) -> (ParamPtr, f32) {
            (param.as_ptr(), param.preview_normalized(value))
        }
        let changes = [
            change(&defaults.shape, shape),
            change(&defaults.frequency, frequency),
            change(&defaults.gain, gain),
        ];
        let value = |param: ParamPtr| {
            let change = changes.iter().find(|(changed, _)| *changed == param);
            // SAFETY: `defaults` still exists.
            change.map_or_else(
                || unsafe { param.default_normalized_value() },
                |(_, value)| *value,
            )
        };
        Self(pointers(defaults).map(value).collect())
    }

    /// Makes `band` exist with these settings.
    pub fn write(&self, band: &BandParams, set: &mut Setter) {
        let used = band.used.as_ptr();
        for (param, value) in pointers(band).zip(&self.0) {
            if param != used {
                set.set_pointer(param, *value);
            }
        }
        // This comes last, so that nobody hears a band that isn't complete.
        set.set(&band.used, true);
    }
}

/// All parameters of a band. The order is the same for each one.
fn pointers(band: &BandParams) -> impl Iterator<Item = ParamPtr> {
    band.param_map().into_iter().map(|(_, param, _)| param)
}
