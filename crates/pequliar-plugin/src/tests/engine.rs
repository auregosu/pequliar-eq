// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Do all parts of the engine work together?

use std::f64::consts::TAU;

use pequliar_dsp::Version;

use super::{SAMPLE_RATE, engine, set, unused};
use crate::{
    audio::{Engine, LinearMode},
    choices::{DetectorRange, FilterLength, Phase, PlacementChoice, ShapeChoice, Sound},
    params::{AUXILIARY_COUNT, DynamicsParams, EqParams},
    shared::{Shared, lock},
};

/// How many samples to play in one go.
const BUFFER: usize = 480;

/// An EQ with one bell at 1 kHz.
fn params() -> EqParams {
    let params = unused();
    set(&params.bands[0].used, true);
    set(&params.bands[0].frequency, 1_000.0);
    params
}

fn make_dynamic(params: &EqParams, range: f32) -> &DynamicsParams {
    let dynamics = &params.bands[0].dynamics;
    set(&dynamics.range, range);
    set(&dynamics.auto_thresholds, false);
    set(&dynamics.min_threshold, -30.0);
    set(&dynamics.max_threshold, -15.0);
    dynamics
}

/// Runs the engine on what `input` gives for each sample: the sound of the track, and that
/// on channel 4. Returns the left output.
fn run(
    engine: &mut Engine,
    params: &EqParams,
    samples: usize,
    input: impl Fn(usize) -> (f64, f64),
) -> Vec<f64> {
    run_with(&Shared::default(), engine, params, samples, input)
}

/// The same, but this can go on with the sound that came before.
fn run_with(
    shared: &Shared,
    engine: &mut Engine,
    params: &EqParams,
    samples: usize,
    input: impl Fn(usize) -> (f64, f64),
) -> Vec<f64> {
    let mut output = Vec::new();
    for start in (0..samples).step_by(BUFFER) {
        let sound = (start..start + BUFFER).map(&input);
        let (mut left, mut channel4): (Vec<f32>, Vec<f32>) = sound
            .map(|(track, other)| (track as f32, other as f32))
            .unzip();
        let (mut right, mut channel3) = (left.clone(), vec![0.0; BUFFER]);
        let auxiliary: &[&mut [f32]] = &[&mut channel3, &mut channel4];
        // Otherwise the engine doesn't tell what it is doing.
        shared.window.beat();
        engine.process(
            params,
            shared,
            &mut [&mut left, &mut right],
            [auxiliary; AUXILIARY_COUNT],
        );
        output.extend(left.into_iter().map(f64::from));
    }
    output
}

fn sine(level_db: f64) -> impl Fn(usize) -> f64 {
    let peak = 10f64.powf(level_db / 20.0);
    move |n| peak * (TAU * 1_000.0 * n as f64 / SAMPLE_RATE).sin()
}

/// The level of the last part of a sine, in dB.
fn level_db(output: &[f64]) -> f64 {
    let end = &output[output.len() - 4_800..];
    let power = end.iter().map(|x| x * x).sum::<f64>() / end.len() as f64;
    10.0 * (2.0 * power).log10()
}

fn use_linear_phase(params: &EqParams, length: FilterLength) {
    set(&params.phase, Phase::Linear);
    set(&params.filter_length, length);
}

#[test]
fn a_dynamic_band_changes_only_loud_sound() {
    for linear in [false, true] {
        let params = params();
        make_dynamic(&params, -9.0);
        if linear {
            use_linear_phase(&params, FilterLength::Samples4096);
        }
        for (level, change) in [(-50.0, 0.0), (-10.0, -9.0)] {
            let sound = sine(level);
            let output = run(&mut engine(&params), &params, 96_000, |n| (sound(n), 0.0));
            let measured = level_db(&output) - level;
            assert!(
                (measured - change).abs() < 0.1,
                "{measured} dB, not {change}"
            );
        }
    }
}

#[test]
fn another_track_can_move_the_gain() {
    use {PlacementChoice::*, Sound::*};
    let params = params();
    let dynamics = make_dynamic(&params, -9.0);
    let (loud, quiet) = (sine(-10.0), sine(-50.0));
    for (sound, placement, change) in [
        (Track, Stereo, 0.0),
        (Channels34, Stereo, -9.0),
        // The left one of these two is silent.
        (Channels34, Left, 0.0),
        (Channel3, Left, 0.0),
        (Channel4, Left, -9.0),
    ] {
        set(&dynamics.sound, sound);
        set(&params.bands[0].placement, placement);
        let output = run(&mut engine(&params), &params, 96_000, |n| {
            (quiet(n), loud(n))
        });
        let measured = level_db(&output) + 50.0;
        assert!(
            (measured - change).abs() < 0.1,
            "{measured} dB with {sound:?}, {placement:?}"
        );
    }
}

#[test]
fn the_full_range_takes_the_other_track_as_it_is() {
    use {DetectorRange::*, PlacementChoice::*};
    let params = params();
    let band = &params.bands[0];
    // This filter has nothing to do with the sound at 1 kHz.
    set(&band.shape, ShapeChoice::HighShelf);
    set(&band.frequency, 10_000.0);
    set(&band.gain, 6.0);
    let dynamics = make_dynamic(&params, -9.0);
    set(&dynamics.sound, Sound::Channels34);
    for (range, placement, shift) in [
        (Band, Stereo, 0.0),
        (Full, Stereo, -9.0),
        // The left channel of the other track is silent.
        (Full, Left, -9.0),
    ] {
        set(&dynamics.detector_range, range);
        set(&band.placement, placement);
        let shared = Shared::default();
        let loud = sine(-10.0);
        run_with(&shared, &mut engine(&params), &params, 48_000, |n| {
            (0.0, loud(n))
        });
        let moved = shared.activity[0].gain();
        assert!(
            (moved - shift).abs() < 0.1,
            "{moved} dB with {range:?}, {placement:?}"
        );
    }
}

#[test]
fn the_scale_multiplies_what_a_band_does() {
    for linear in [false, true] {
        // A gain of 6 dB, and up to 2 dB less for loud sounds.
        for (scale, gain) in [(0.0, 0.0), (50.0, 2.0), (100.0, 4.0), (200.0, 8.0)] {
            let params = params();
            set(&params.bands[0].gain, 6.0);
            make_dynamic(&params, -2.0);
            set(&params.scale, scale);
            if linear {
                use_linear_phase(&params, FilterLength::Samples4096);
            }
            let sound = sine(-10.0);
            let output = run(&mut engine(&params), &params, 96_000, |n| (sound(n), 0.0));
            let measured = level_db(&output) + 10.0;
            assert!((measured - gain).abs() < 0.1, "{measured} dB at {scale} %");
        }
    }
}

#[test]
fn dynamics_can_be_turned_off() {
    let params = params();
    let dynamics = make_dynamic(&params, -9.0);
    let sound = sine(-10.0);
    let mut engine = engine(&params);
    run(&mut engine, &params, 48_000, |n| (sound(n), 0.0));
    set(&dynamics.on, false);
    let output = run(&mut engine, &params, 48_000, |n| (sound(n), 0.0));
    assert!((level_db(&output) + 10.0).abs() < 0.01);
}

/// The goal of the reported latency: a track with linear phase plays exactly
/// together with a copy that has no EQ.
#[test]
fn linear_phase_only_delays_what_it_does_not_change() {
    for bypass in [false, true] {
        let params = params();
        use_linear_phase(&params, FilterLength::Samples8192);
        set(&params.bypass, bypass);
        // Bypassed, even a large gain should change nothing.
        set(&params.bands[0].gain, if bypass { 12.0 } else { 0.0 });
        let mut engine = engine(&params);
        let latency = engine.latency();
        assert_eq!(latency, 5_120);
        let sound = |n: usize| ((n * n) as f64 * 1e-4).sin();
        let output = run(&mut engine, &params, 24_000, |n| (sound(n), 0.0));
        for (n, output) in output.iter().enumerate() {
            let expected = n.checked_sub(latency).map_or(0.0, sound);
            assert!((output - expected).abs() < 1e-7, "{output} at {n}");
        }
    }
}

#[test]
fn auto_gain_keeps_the_level() {
    for (linear, is_dynamic) in [(false, false), (true, false), (false, true), (true, true)] {
        let params = params();
        set(&params.auto_gain, true);
        set(&params.bands[0].gain, 12.0);
        if is_dynamic {
            make_dynamic(&params, -9.0);
        }
        if linear {
            use_linear_phase(&params, FilterLength::Samples4096);
        }
        let sound = sine(-10.0);
        let mut engine = engine(&params);
        // The output gain still works.
        for (output_gain, bypass, wanted) in
            [(0.0, false, -10.0), (6.0, false, -4.0), (6.0, true, -10.0)]
        {
            set(&params.output_gain, output_gain);
            set(&params.bypass, bypass);
            let output = run(&mut engine, &params, 96_000, |n| (sound(n), 0.0));
            let level = level_db(&output);
            assert!(
                (level - wanted).abs() < 0.2,
                "{level} dB, not {wanted}, linear: {linear}, dynamic: {is_dynamic}"
            );
        }
    }
}

/// Turning a deep cut on and off also moves the auto gain far. At the wrong
/// moment, that would make a loud bang.
#[test]
fn auto_gain_does_not_bang() {
    for linear in [false, true] {
        let params = params();
        set(&params.auto_gain, true);
        set(&params.bands[0].gain, -24.0);
        if linear {
            use_linear_phase(&params, FilterLength::Samples4096);
        }
        let mut engine = engine(&params);
        let sound = sine(0.0);
        run(&mut engine, &params, 48_000, |n| (sound(n), 0.0));
        for on in [false, true, false, true] {
            set(&params.bands[0].on, on);
            let output = run(&mut engine, &params, 48_000, |n| (sound(n), 0.0));
            let loudest = output.iter().fold(0.0, |most: f64, x| most.max(x.abs()));
            assert!(loudest < 1.25, "{loudest}, linear: {linear}, on: {on}");
            assert!(level_db(&output).abs() < 0.1);
        }
    }
}

/// Switching between A and B should never change the loudness, not even for a
/// moment while the auto gain gets to know the other version.
#[test]
fn auto_gain_knows_both_versions() {
    for linear in [false, true] {
        let params = params();
        set(&params.auto_gain, true);
        // One version takes 9 dB away from the sound, the other one adds 6.
        let choose = |version| {
            let range = if version == Version::A { -9.0 } else { 6.0 };
            make_dynamic(&params, range);
        };
        choose(Version::A);
        if linear {
            use_linear_phase(&params, FilterLength::Samples4096);
        }
        let (shared, mut engine) = (Shared::default(), engine(&params));
        let sound = sine(-10.0);
        let mut play =
            |samples| run_with(&shared, &mut engine, &params, samples, |n| (sound(n), 0.0));
        play(96_000);
        let turns = [Version::B, Version::A, Version::B, Version::A];
        for (turn, version) in turns.into_iter().enumerate() {
            shared.set_version(version);
            choose(version);
            let output = play(24_000);
            for (n, part) in output.chunks(480).enumerate() {
                let level = part.iter().fold(0.0, |most: f64, x| most.max(x.abs()));
                let wrong = 20.0 * level.log10() + 10.0;
                // The gain falls within a few milliseconds. The very first time, it
                // also needs a moment to find out what the other version does.
                let delay = if linear { 7 } else { 0 };
                let is_known = n >= delay + if turn == 0 { 4 } else { 2 };
                // Getting louder takes a while, so that nothing bangs.
                let is_settled = n >= 20;
                assert!(
                    (wrong < 1.0 || !is_known) && (wrong > -1.0 || !is_settled),
                    "{wrong} dB after {} ms, turn: {turn}, linear: {linear}",
                    n * 10
                );
            }
            play(48_000);
        }
    }
}

/// While the auto gain is off in one version, the sound can change. Back in the
/// other version, the gain should be right for that.
#[test]
fn auto_gain_listens_while_only_the_other_version_uses_it() {
    let params = params();
    set(&params.auto_gain, true);
    set(&params.bands[0].gain, 12.0);
    let (shared, mut engine) = (Shared::default(), engine(&params));
    // The band doesn't change 100 Hz.
    let low = |n: usize| 0.3 * (TAU * 100.0 * n as f64 / SAMPLE_RATE).sin();
    run_with(&shared, &mut engine, &params, 480_000, |n| (low(n), 0.0));
    assert!(shared.auto_gain().unwrap().abs() < 0.5);

    shared.set_version(Version::B);
    set(&params.auto_gain, false);
    let sound = sine(-10.0);
    let output = run_with(&shared, &mut engine, &params, 960_000, |n| (sound(n), 0.0));
    assert!((level_db(&output) - 2.0).abs() < 0.1);
    assert_eq!(shared.auto_gain(), None);

    shared.set_version(Version::A);
    set(&params.auto_gain, true);
    let output = run_with(&shared, &mut engine, &params, 9_600, |n| (sound(n), 0.0));
    assert!((level_db(&output) + 10.0).abs() < 0.3);
}

#[test]
fn switching_the_phase_does_not_click() {
    let params = params();
    set(&params.bands[0].gain, 6.0);
    let (shared, mut engine) = (Shared::default(), engine(&params));
    let sound = sine(0.0);
    let mut play = |start: usize| {
        run_with(&shared, &mut engine, &params, 24_000, |n| {
            (sound(start + n), 0.0)
        })
    };
    let mut output = play(0);
    for length in [
        Some(FilterLength::Samples4096),
        Some(FilterLength::Samples8192),
        None,
    ] {
        match length {
            Some(length) => {
                use_linear_phase(&params, length);
                // This is what the background thread does.
                let new = LinearMode::new(length.samples(), SAMPLE_RATE);
                *lock(&shared.linear_mode) = Some(Box::new(new));
            }
            None => set(&params.phase, Phase::ZeroLatency),
        }
        output.extend(play(output.len()));
        assert!((level_db(&output) - 6.0).abs() < 0.05);
    }
    // Between two samples, the sine itself moves at most this far.
    let steepest = 1.995 * TAU * 1_000.0 / SAMPLE_RATE;
    for pair in output[12_000..].windows(2) {
        assert!((pair[1] - pair[0]).abs() < steepest * 1.02);
    }
}
