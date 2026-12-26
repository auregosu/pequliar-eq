// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Measures how much of a processor core the EQ needs, without a DAW around it.
//!
//! This only makes sense for the optimized version, so it doesn't run with the other
//! tests: `cargo test --release speed -- --ignored --nocapture`.

use std::time::Instant;

use crate::{
    choices::{Phase, ShapeChoice},
    params::{AUXILIARY_COUNT, BAND_COUNT, EqParams},
    shared::Shared,
    tests::{
        SAMPLE_RATE, engine,
        integrity::{band, noise},
        set, unused,
    },
};

/// A usual buffer size.
const BUFFER: usize = 512;
/// The sound to repeat, in samples. It fits into the fastest memory of the processor,
/// so that this measures the EQ and not the memory.
const SOUND: usize = 4 * BUFFER;
const SECONDS: f64 = 5.0;

/// How long the EQ takes per second of sound, in percent of that second.
fn load(params: &EqParams, window_is_open: bool) -> f64 {
    let shared = Shared::default();
    let mut engine = engine(params);
    let sound = noise(SOUND);
    let mut sound_left = sound[0].chunks(BUFFER).cycle();
    let mut sound_right = sound[1].chunks(BUFFER).cycle();
    let (mut left, mut right) = ([0.0; BUFFER], [0.0; BUFFER]);
    let buffers = (SECONDS * SAMPLE_RATE) as usize / BUFFER;
    // The fastest of several parts is the one that other programs disturbed least.
    let part = |_| {
        let start = Instant::now();
        for _ in 0..buffers / 20 {
            left.copy_from_slice(sound_left.next().unwrap());
            right.copy_from_slice(sound_right.next().unwrap());
            if window_is_open {
                shared.window.beat();
            }
            let channels = &mut [&mut left[..], &mut right[..]];
            engine.process(params, &shared, channels, [&[]; AUXILIARY_COUNT]);
        }
        start.elapsed().as_secs_f64()
    };
    let fastest = (0..20).map(part).fold(f64::INFINITY, f64::min);
    100.0 * fastest / (SECONDS / 20.0)
}

fn bells(count: usize) -> EqParams {
    let params = unused();
    for index in 0..count {
        let frequency = 50.0 * 1.25f32.powi(index as i32);
        band(&params, index, ShapeChoice::Bell, frequency, 6.0, 1.0);
    }
    params
}

#[test]
#[ignore = "only makes sense in the optimized version"]
fn speed() {
    let dynamic = bells(1);
    set(&dynamic.bands[0].dynamics.range, -6.0);
    let linear = bells(1);
    set(&linear.phase, Phase::Linear);
    let auto_gain = bells(1);
    set(&auto_gain.auto_gain, true);
    println!("Share of one processor core at 48 kHz, in stereo:");
    for (name, params, window_is_open) in [
        ("no bands", bells(0), false),
        ("one bell", bells(1), false),
        ("one bell, with the window open", bells(1), true),
        ("one dynamic bell", dynamic, false),
        ("one bell with auto gain", auto_gain, false),
        ("one bell with linear phase", linear, false),
        ("all bands", bells(BAND_COUNT), false),
    ] {
        let load = load(&params, window_is_open);
        println!("{load:7.3} %  {name}");
        assert!(load < 2.0);
    }
}
