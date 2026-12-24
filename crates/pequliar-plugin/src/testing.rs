// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! Stands in for the DAW in tests.

use nice_plug::params::{InternalParamMut, Params};

use crate::{
    engine::Engine,
    linear::Linear,
    params::{AUXILIARY_COUNT, EqParams},
    shared::Shared,
};

pub const SAMPLE_RATE: f64 = 48_000.0;

/// Moves a parameter at once.
pub fn set<P: InternalParamMut>(param: &P, value: P::Plain) {
    change(param, value, true);
}

/// Moves a parameter as smoothly as the DAW would.
pub fn automate<P: InternalParamMut>(param: &P, value: P::Plain) {
    change(param, value, false);
}

fn change<P: InternalParamMut>(param: &P, value: P::Plain, at_once: bool) {
    // SAFETY: Normally only nice-plug does this, on behalf of the DAW. In a
    // test there is no DAW that could do it at the same time.
    unsafe {
        param._internal_set_plain_value(value);
        param._internal_update_smoother(SAMPLE_RATE as f32, at_once);
    }
}

/// An EQ without any bands.
pub fn unused() -> EqParams {
    let params = EqParams::default();
    for (_, param, _) in params.param_map() {
        // SAFETY: As in `change`.
        unsafe { param._internal_update_smoother(SAMPLE_RATE as f32, true) };
    }
    params
}

/// Ready to play with these parameters.
pub fn engine(params: &EqParams) -> Engine {
    engine_at(params, SAMPLE_RATE)
}

pub fn engine_at(params: &EqParams, sample_rate: f64) -> Engine {
    let mut engine = Engine::default();
    engine.set_sample_rate(sample_rate);
    let linear = params.linear_length();
    engine.set_linear(linear.map(|length| Box::new(Linear::new(length, sample_rate))));
    engine.reset(params, &Shared::default());
    engine
}

/// Both channels of a sound.
pub type Sound = [Vec<f32>; 2];

/// Plays `sound` through the engine in buffers of `size` samples, as a DAW does.
/// `before` runs before each one, with the number of its first sample.
pub fn play(
    engine: &mut Engine,
    params: &EqParams,
    sound: &Sound,
    size: usize,
    mut before: impl FnMut(usize),
) -> Sound {
    let shared = Shared::default();
    let [mut left, mut right] = sound.clone();
    let buffers = left.chunks_mut(size).zip(right.chunks_mut(size));
    for (number, (left, right)) in buffers.enumerate() {
        before(number * size);
        engine.process(params, &shared, &mut [left, right], [&[]; AUXILIARY_COUNT]);
    }
    [left, right]
}
