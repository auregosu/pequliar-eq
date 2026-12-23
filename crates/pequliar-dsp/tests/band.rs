// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! Do bands change the right part of the signal, and switch without clicks?

use std::f64::consts::TAU;

use pequliar_dsp::{Band, FilterSettings, Placement, Shape, Slope};

const SAMPLE_RATE: f64 = 48_000.0;

fn filter(shape: Shape, gain_db: f64) -> FilterSettings {
    FilterSettings {
        shape,
        slope: Slope::Db24,
        frequency: 1_000.0,
        gain_db,
        q: 1.0,
    }
}

fn sine(n: usize) -> f64 {
    (TAU * 1_000.0 * n as f64 / SAMPLE_RATE).sin()
}

/// The loudest sample of each channel, once the filter has settled.
fn peaks(placement: Placement, input: impl Fn(usize) -> [f64; 2]) -> [f64; 2] {
    let mut band = Band::default();
    band.set_sample_rate(SAMPLE_RATE);
    band.set_filter(
        filter(Shape::Bell, 6.0).design(SAMPLE_RATE),
        placement,
        false,
    );
    let mut peaks = [0f64; 2];
    for n in 0..9_600 {
        let output = band.process(input(n));
        if n > 4_800 {
            peaks = [0, 1].map(|c| peaks[c].max(output[c].abs()));
        }
    }
    peaks
}

#[track_caller]
fn assert_close(actual: [f64; 2], expected: [f64; 2]) {
    let close = actual
        .iter()
        .zip(expected)
        .all(|(a, e)| (a - e).abs() < 0.001);
    assert!(close, "expected {expected:?}, got {actual:?}");
}

#[test]
fn placement_picks_the_channel() {
    let boosted = 10f64.powf(6.0 / 20.0);
    let both = |n| [sine(n), sine(n)];
    assert_close(peaks(Placement::Stereo, both), [boosted, boosted]);
    assert_close(peaks(Placement::Left, both), [boosted, 1.0]);
    assert_close(peaks(Placement::Right, both), [1.0, boosted]);
}

#[test]
fn mid_and_side_split_what_the_channels_share() {
    let boosted = 10f64.powf(6.0 / 20.0);
    let same = |n| [sine(n), sine(n)];
    let opposite = |n| [sine(n), -sine(n)];
    assert_close(peaks(Placement::Mid, same), [boosted, boosted]);
    assert_close(peaks(Placement::Mid, opposite), [1.0, 1.0]);
    assert_close(peaks(Placement::Side, same), [1.0, 1.0]);
    assert_close(peaks(Placement::Side, opposite), [boosted, boosted]);
}

#[test]
fn switching_filters_does_not_click() {
    let mut band = Band::default();
    band.set_sample_rate(SAMPLE_RATE);
    band.set_filter(
        filter(Shape::Bell, 12.0).design(SAMPLE_RATE),
        Placement::Stereo,
        false,
    );

    // A click is a sudden jump between two neighbouring samples.
    let mut biggest_jump = [0f64; 2];
    let mut last = 0.0;
    for n in 0..9_600 {
        match n {
            4_800 => band.set_filter(
                filter(Shape::HighCut, 0.0).design(SAMPLE_RATE),
                Placement::Stereo,
                false,
            ),
            7_200 => band.set_filter(Default::default(), Placement::Stereo, false),
            _ => {}
        }
        let output = band.process([sine(n); 2])[0];
        let phase = usize::from(n >= 4_800);
        biggest_jump[phase] = biggest_jump[phase].max((output - last).abs());
        last = output;
    }
    assert!(
        biggest_jump[1] <= biggest_jump[0],
        "jumped by {} while switching, but only by {} before",
        biggest_jump[1],
        biggest_jump[0]
    );
    assert!(band.is_idle());
}

#[test]
fn silence_becomes_exactly_silent() {
    let mut band = Band::default();
    band.set_filter(
        filter(Shape::LowCut, 0.0).design(SAMPLE_RATE),
        Placement::Stereo,
        false,
    );
    band.process([1.0, 1.0]);
    let last = (0..48_000).map(|_| band.process([0.0, 0.0])).last();
    assert_eq!(last, Some([0.0, 0.0]));
}
