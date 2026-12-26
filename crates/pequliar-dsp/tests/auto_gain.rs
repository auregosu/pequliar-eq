// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Does the auto gain really make the bands as loud as the original sound?

mod common;

use std::f64::consts::TAU;

use common::state;
use pequliar_dsp::{
    AutoGain, BandSettings, Curve, DynamicsSettings, FilterSettings, FrequencyRange, Meter,
    Placement, Shape, Slope,
};

const SAMPLE_RATE: f64 = 48_000.0;
const SECONDS: usize = 6;

/// A stereo sound that is made of noise, a bass note and a high note. Each has
/// its own level and position.
fn sound(noise: f64, bass: f64, high: f64) -> Vec<[f64; 2]> {
    let mut state = 1u32;
    let mut random = || {
        // A simple generator is enough for noise.
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        f64::from(state) / f64::from(u32::MAX) - 0.5
    };
    let mut smooth = [0.0; 2];
    (0..SECONDS * SAMPLE_RATE as usize)
        .map(|n| {
            let time = n as f64 / SAMPLE_RATE;
            let bass = bass * (TAU * 55.0 * time).sin();
            let high = high * (TAU * 5_000.0 * time).sin();
            // Pulses, because music isn't steady.
            let pulse = (-(time * 2.0).fract() * 6.0).exp();
            smooth = smooth.map(|old| old + (random() - old) * 0.2);
            [
                noise * pulse * smooth[0] + bass + high,
                noise * pulse * smooth[1] + bass - 0.3 * high,
            ]
        })
        .collect()
}

fn band(shape: Shape, frequency: f64, gain_db: f64, placement: Placement) -> BandSettings {
    let filter = FilterSettings {
        shape,
        slope: Slope::Db24,
        frequency,
        gain_db,
        q: 1.0,
        scale: 1.0,
    };
    BandSettings { filter, placement }
}

fn loudness(sound: &[[f64; 2]]) -> f64 {
    let mut meter = Meter::new(SAMPLE_RATE);
    meter.process(sound, true);
    meter.readings().short_term
}

fn auto_gain() -> AutoGain {
    let mut auto = AutoGain::new(SAMPLE_RATE);
    auto.set_state(&state(&[]));
    auto
}

/// Plays a sound that the bands multiply by `gain`.
fn play(auto: &mut AutoGain, sound: &[[f64; 2]], gain: f64) {
    for before in sound.chunks(64) {
        let mut after: Vec<_> = before.iter().map(|frame| frame.map(|x| x * gain)).collect();
        auto.process(before, &mut after);
    }
}

/// The gain that `auto` moves to.
fn gain_db(auto: &mut AutoGain) -> f64 {
    auto.finish();
    auto.gain_db().unwrap()
}

fn run(sound: &[[f64; 2]], bands: &[BandSettings]) -> Vec<[f64; 2]> {
    let mut output = sound.to_vec();
    for settings in bands {
        common::band(SAMPLE_RATE, *settings).process(&mut output);
    }
    output
}

#[test]
fn the_result_is_as_loud_as_the_original() {
    use {Placement::*, Shape::*};
    let sounds = [
        ("mix", sound(1.0, 0.1, 0.03)),
        ("bass", sound(0.1, 0.3, 0.0)),
        ("cymbal", sound(0.1, 0.0, 0.3)),
    ];
    let settings = [
        vec![],
        vec![band(LowShelf, 120.0, 12.0, Stereo)],
        vec![band(HighShelf, 3_000.0, -15.0, Stereo)],
        vec![band(LowCut, 300.0, 0.0, Stereo)],
        vec![band(BandPass, 1_000.0, 0.0, Stereo)],
        vec![band(AllPass, 1_000.0, 0.0, Stereo)],
        vec![
            band(Bell, 100.0, 9.0, Left),
            band(Bell, 4_000.0, -20.0, Right),
            band(FlatTilt, 1_000.0, 6.0, Stereo),
        ],
        vec![
            band(HighShelf, 2_000.0, 12.0, Side),
            band(LowShelf, 200.0, -12.0, Mid),
        ],
    ];
    for (name, sound) in &sounds {
        let original = loudness(sound);
        for bands in &settings {
            let mut auto = auto_gain();
            play(&mut auto, sound, 1.0);
            // Only now, so this also checks that it needs no time after a change.
            auto.set_state(&state(bands));
            let gain = gain_db(&mut auto);
            let result = loudness(&run(sound, bands)) + gain;
            let wrong = result - original;
            if gain == 36.0 && wrong < 0.0 {
                // The bands leave so little that this is the limit.
                continue;
            }
            assert!(wrong.abs() < 0.5, "{name} is {wrong} dB off with {bands:?}");
        }
    }
}

/// A shelf at the very end changes every frequency by the same amount.
#[test]
fn it_starts_with_a_useful_guess() {
    let mut auto = auto_gain();
    assert_eq!(gain_db(&mut auto), 0.0);
    let shelf = band(Shape::LowShelf, 20_000.0, 6.0, Placement::Stereo);
    auto.set_state(&state(&[shelf]));
    let gain = gain_db(&mut auto);
    assert!((gain + 6.0).abs() < 0.3, "{gain}");
}

#[test]
fn a_pause_changes_nothing() {
    let mut auto = auto_gain();
    let shelf = band(Shape::LowShelf, 200.0, 12.0, Placement::Stereo);
    auto.set_state(&state(&[shelf]));
    play(&mut auto, &sound(1.0, 0.1, 0.0), 1.0);
    // The end of the sound still counts.
    play(&mut auto, &[[0.0; 2]; 16_384], 1.0);
    let before = gain_db(&mut auto);
    play(&mut auto, &[[0.0; 2]; 480_000], 1.0);
    assert_eq!(gain_db(&mut auto), before);
}

/// What dynamic bands do isn't in their curves, so it has to be measured.
#[test]
fn it_measures_what_the_curves_do_not_say() {
    let mut auto = auto_gain();
    let mut state = state(&[band(Shape::Bell, 1_000.0, 0.0, Placement::Stereo)]);
    state.bands[0].dynamics = Some(DynamicsSettings {
        range_db: -12.0,
        thresholds_db: None,
        curve: Curve::Linear,
        attack: None,
        release: None,
        detector: FrequencyRange::FULL,
        placement: Placement::Stereo,
    });
    auto.set_state(&state);
    play(&mut auto, &sound(1.0, 0.1, 0.03), 0.5);
    let gain = gain_db(&mut auto);
    assert!((gain - 6.02).abs() < 0.01, "{gain}");
    state.bands[0].dynamics = None;
    auto.set_state(&state);
    assert!(gain_db(&mut auto).abs() < 1e-9);
}
