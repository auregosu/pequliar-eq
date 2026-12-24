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
        scale: 1.0,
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
    let mut sound: Vec<_> = (0..9_600).map(input).collect();
    band.process(&mut sound);
    [0, 1].map(|channel| {
        let settled = sound[4_800..].iter();
        settled.fold(0.0, |peak: f64, frame| peak.max(frame[channel].abs()))
    })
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
    let mut sound: Vec<_> = (0..9_600).map(|n| [sine(n); 2]).collect();
    for (part, frames) in sound.chunks_mut(2_400).enumerate() {
        match part {
            2 => band.set_filter(
                filter(Shape::HighCut, 0.0).design(SAMPLE_RATE),
                Placement::Stereo,
                false,
            ),
            3 => band.set_filter(Default::default(), Placement::Stereo, false),
            _ => {}
        }
        band.process(frames);
        for [output, _] in frames {
            let phase = usize::from(part >= 2);
            biggest_jump[phase] = biggest_jump[phase].max((*output - last).abs());
            last = *output;
        }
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
    band.process(&mut [[1.0; 2]]);
    let mut frames = [[0.0; 2]; 100];
    for _ in 0..480 {
        frames.fill([0.0; 2]);
        band.process(&mut frames);
    }
    assert_eq!(frames, [[0.0; 2]; 100]);
}

/// The scale changes the poles and zeros of filters without a gain.
#[test]
fn moving_the_scale_does_not_click() {
    let shapes = [
        Shape::Bell,
        Shape::LowCut,
        Shape::HighCut,
        Shape::Notch,
        Shape::BandPass,
        Shape::AllPass,
    ];
    for shape in shapes {
        for q in [0.2, 1.0] {
            let filter = |scale| FilterSettings {
                q,
                scale,
                ..filter(shape, 6.0)
            };
            let mut band = Band::default();
            band.set_sample_rate(SAMPLE_RATE);
            let mut last = filter(0.0);
            band.set_filter(last.design(SAMPLE_RATE), Placement::Stereo, false);
            let sine = |n| (TAU * 300.0 * n as f64 / SAMPLE_RATE).sin();
            let mut output: Vec<_> = (0..14_400).map(|n| [sine(n); 2]).collect();
            for (number, frames) in output.chunks_mut(16).enumerate() {
                // Rests at 0, 100 and 200 percent for a moment.
                let step = (number as f64 / 150.0).min(5.0);
                let next = filter((step / 2.0).floor() + (step % 2.0 - 1.0).max(0.0));
                let is_like = next.is_like(&last);
                band.set_filter(next.design(SAMPLE_RATE), Placement::Stereo, is_like);
                last = next;
                band.process(frames);
            }
            // This is tiny for a smooth curve, even while its height changes.
            let bend = |s: &[[f64; 2]]| (s[3][0] - 3.0 * s[2][0] + 3.0 * s[1][0] - s[0][0]).abs();
            let most = output.windows(4).map(bend).fold(0.0, f64::max);
            assert!(most < 0.003, "{shape:?} with a Q of {q}: {most}");
        }
    }
}

/// Bands work through the sound in pieces, which must not leave seams.
#[test]
fn the_size_of_the_pieces_does_not_matter() {
    use Placement::*;
    for placement in [Stereo, Left, Right, Mid, Side] {
        let run = |size: usize| {
            let mut band = Band::default();
            band.set_sample_rate(SAMPLE_RATE);
            band.set_filter(
                filter(Shape::LowCut, 0.0).design(SAMPLE_RATE),
                placement,
                false,
            );
            let mut sound: Vec<_> = (0..2_000).map(|n| [sine(n), 0.5 - sine(3 * n)]).collect();
            sound
                .chunks_mut(size)
                .for_each(|frames| band.process(frames));
            sound
        };
        let whole = run(2_000);
        for size in [1, 16, 100] {
            assert_eq!(run(size), whole, "{placement:?} in pieces of {size}");
        }
    }
}
