// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! Does the auto gain really make the bands as loud as the original sound?

use std::f64::consts::TAU;

use pequliar_dsp::{AutoGain, Band, BandSettings, FilterSettings, Meter, Placement, Shape, Slope};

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
    (filter, placement)
}

fn loudness(sound: &[[f64; 2]]) -> f64 {
    let mut meter = Meter::new(SAMPLE_RATE);
    meter.process(sound, true);
    meter.readings().short_term
}

fn listen(auto: &mut AutoGain, sound: &[[f64; 2]]) {
    auto.listen(|channel, samples| {
        let start = sound.len() - samples.len();
        for (sample, frame) in samples.iter_mut().zip(&sound[start..]) {
            *sample = frame[channel] as f32;
        }
    });
}

/// Looks at the sound, but not at what the bands make of it.
fn gain_db(sound: &[[f64; 2]], bands: &[BandSettings]) -> f64 {
    let mut auto = AutoGain::new(SAMPLE_RATE, bands.len());
    for end in (8_192..sound.len()).step_by(auto.interval()) {
        listen(&mut auto, &sound[..end]);
    }
    // Only now, so this also checks that it needs no time after a change.
    auto.set_bands(bands.iter().copied());
    auto.gain_db()
}

fn run(sound: &[[f64; 2]], bands: &[BandSettings]) -> Vec<[f64; 2]> {
    let mut output = sound.to_vec();
    for (filter, placement) in bands {
        let mut band = Band::default();
        band.set_filter(filter.design(SAMPLE_RATE), *placement, false);
        band.process(&mut output);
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
            let gain = gain_db(sound, bands);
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
    let mut auto = AutoGain::new(SAMPLE_RATE, 1);
    assert_eq!(auto.gain_db(), 0.0);
    auto.set_bands([band(Shape::LowShelf, 20_000.0, 6.0, Placement::Stereo)]);
    assert!((auto.gain_db() + 6.0).abs() < 0.3, "{}", auto.gain_db());
}

#[test]
fn a_pause_changes_nothing() {
    let mut auto = AutoGain::new(SAMPLE_RATE, 1);
    auto.set_bands([band(Shape::LowShelf, 200.0, 12.0, Placement::Stereo)]);
    listen(&mut auto, &sound(1.0, 0.1, 0.0));
    let before = auto.gain_db();
    for _ in 0..100 {
        listen(&mut auto, &[[0.0; 2]; 8_192]);
    }
    assert_eq!(auto.gain_db(), before);
}

/// What dynamic bands do isn't in the settings, so it has to be measured.
#[test]
fn it_measures_what_the_settings_do_not_say() {
    let sound = sound(1.0, 0.1, 0.03);
    let mut auto = AutoGain::new(SAMPLE_RATE, 1);
    auto.set_measuring(true);
    let half: Vec<_> = sound.iter().map(|frame| frame.map(|x| x / 2.0)).collect();
    let interval = auto.interval();
    let parts = sound.chunks(interval).zip(half.chunks(interval));
    for (number, (before, after)) in parts.enumerate() {
        auto.measure(before, after);
        let end = number * interval + before.len();
        if end > 8_192 {
            listen(&mut auto, &sound[..end]);
        }
    }
    assert!((auto.gain_db() - 6.02).abs() < 0.01, "{}", auto.gain_db());
    auto.set_measuring(false);
    assert_eq!(auto.gain_db(), 0.0);
}
