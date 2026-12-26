// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Do the filters have the right curves?
//!
//! The expected curves come from the textbook Butterworth formula, which needs
//! no poles, zeros or sections. So a mistake in those shows up here.

mod common;

use std::f64::consts::TAU;

use common::measure_db;
use pequliar_dsp::{Biquad, FilterSettings, Shape, Slope};

const SLOPES: [Slope; 7] = [
    Slope::Db6,
    Slope::Db12,
    Slope::Db24,
    Slope::Db36,
    Slope::Db48,
    Slope::Db72,
    Slope::Db96,
];
const SHAPES: [Shape; 10] = [
    Shape::Bell,
    Shape::LowShelf,
    Shape::LowCut,
    Shape::HighShelf,
    Shape::HighCut,
    Shape::Notch,
    Shape::BandPass,
    Shape::TiltShelf,
    Shape::FlatTilt,
    Shape::AllPass,
];
const FREQUENCIES: [f64; 10] = [
    20.0, 50.0, 200.0, 700.0, 1_000.0, 1_400.0, 3_000.0, 8_000.0, 14_000.0, 20_000.0,
];

/// The curve of the analog filter, in dB.
fn analog_db(settings: &FilterSettings, frequency: f64) -> f64 {
    let ratio = frequency / settings.frequency;
    let order = (settings.slope.db_per_octave() / 6) as i32;
    let two_sided_order = (order / 2).max(1);
    // How far a frequency is from the centre, on either side.
    let distance = settings.q * (ratio - 1.0 / ratio);
    let gain = 10f64.powf(settings.gain_db / 20.0);

    let cut = |x: f64, order: i32| 1.0 / (1.0 + x.powi(2 * order));
    let shelf = |x: f64, order: i32| (x.powi(2 * order) + gain) / (x.powi(2 * order) + 1.0 / gain);
    let squared = match settings.shape {
        Shape::Bell => shelf(distance, two_sided_order),
        Shape::BandPass => cut(distance, two_sided_order),
        Shape::Notch => 1.0 - cut(distance, two_sided_order),
        Shape::LowShelf => shelf(ratio, order),
        Shape::HighShelf => shelf(1.0 / ratio, order),
        Shape::TiltShelf => shelf(1.0 / ratio, order) / gain,
        Shape::HighCut => cut(ratio, order),
        Shape::LowCut => cut(1.0 / ratio, order),
        Shape::AllPass => 1.0,
        Shape::FlatTilt => return settings.gain_db * ratio.log10() / 3.0,
    };
    10.0 * squared.log10()
}

#[track_caller]
fn assert_follows_analog(settings: FilterSettings, sample_rate: f64, tolerance: f64) {
    // Below this, only "very quiet" matters.
    let floor = |db: f64| db.max(-60.0);
    let measured = measure_db(&settings, sample_rate, &FREQUENCIES);
    for (frequency, measured) in FREQUENCIES.iter().zip(measured) {
        let expected = analog_db(&settings, *frequency);
        assert!(
            (floor(measured) - floor(expected)).abs() < tolerance,
            "{settings:?} at a sample rate of {sample_rate}:\n\
             at {frequency} Hz expected {expected:.2} dB, measured {measured:.2} dB"
        );
    }
}

fn settings(shape: Shape, slope: Slope, frequency: f64, gain_db: f64, q: f64) -> FilterSettings {
    FilterSettings {
        shape,
        slope,
        frequency,
        gain_db,
        q,
        scale: 1.0,
    }
}

#[test]
fn every_shape_and_slope_follows_the_analog_curve() {
    for shape in SHAPES.into_iter().filter(|s| *s != Shape::FlatTilt) {
        for slope in SLOPES {
            for gain_db in [-12.0, 6.0] {
                assert_follows_analog(settings(shape, slope, 1_000.0, gain_db, 1.0), 48_000.0, 0.7);
            }
        }
    }
}

#[test]
fn bells_keep_their_shape_near_the_top() {
    for (frequency, gain_db, q) in [
        (10_000.0, 6.0, 1.0),
        (15_000.0, 6.0, 1.0),
        (15_000.0, -12.0, 4.0),
    ] {
        for sample_rate in [48_000.0, 96_000.0] {
            let bell = settings(Shape::Bell, Slope::Db12, frequency, gain_db, q);
            assert_follows_analog(bell, sample_rate, 0.5);
        }
    }
}

#[test]
fn width_is_right_for_narrow_and_wide_filters() {
    for shape in [Shape::Bell, Shape::BandPass, Shape::Notch] {
        for slope in [Slope::Db12, Slope::Db24, Slope::Db36] {
            for q in [0.2, 0.7, 10.0] {
                assert_follows_analog(settings(shape, slope, 1_000.0, 9.0, q), 48_000.0, 0.7);
            }
        }
    }
}

#[test]
fn low_frequencies_are_accurate() {
    for shape in [Shape::Bell, Shape::LowCut, Shape::LowShelf] {
        assert_follows_analog(
            settings(shape, Slope::Db12, 30.0, 9.0, 1.0),
            192_000.0,
            0.05,
        );
    }
}

#[test]
fn q_sets_the_level_at_the_corner_of_a_cut() {
    for slope in &SLOPES[1..] {
        for q in [0.5, 1.0, 4.0] {
            let cut = settings(Shape::HighCut, *slope, 1_000.0, 0.0, q);
            let corner = measure_db(&cut, 48_000.0, &[1_000.0])[0];
            let expected = 20.0 * (q / 2f64.sqrt()).log10();
            assert!(
                (corner - expected).abs() < 0.05,
                "{slope:?}, Q {q}: expected {expected:.2} dB, measured {corner:.2} dB"
            );
        }
    }
}

#[test]
fn flat_tilt_is_a_straight_line_through_the_centre() {
    let tilt = settings(Shape::FlatTilt, Slope::Db6, 1_000.0, 12.0, 1.0);
    let measured = measure_db(&tilt, 48_000.0, &FREQUENCIES);
    for (frequency, measured) in FREQUENCIES.iter().zip(measured) {
        // The line bends a little towards its two ends.
        let tolerance = if (50.0..=8_000.0).contains(frequency) {
            0.5
        } else {
            1.0
        };
        let expected = analog_db(&tilt, *frequency);
        assert!(
            (measured - expected).abs() < tolerance,
            "at {frequency} Hz expected {expected:.2} dB, measured {measured:.2} dB"
        );
    }
}

#[test]
fn a_cut_undoes_the_same_boost() {
    for shape in SHAPES.into_iter().filter(|s| s.uses_gain()) {
        for slope in SLOPES {
            for frequency in [100.0, 15_000.0] {
                let up = settings(shape, slope, frequency, 12.0, 0.8).design(48_000.0);
                let down = settings(shape, slope, frequency, -12.0, 0.8).design(48_000.0);
                for at in FREQUENCIES {
                    let sum = up.gain_db_at(48_000.0, at) + down.gain_db_at(48_000.0, at);
                    assert!(
                        sum.abs() < 1e-3,
                        "{shape:?} {slope:?} {frequency} Hz: {sum} dB left at {at} Hz"
                    );
                }
            }
        }
    }
}

#[test]
fn the_drawn_curve_is_the_heard_curve() {
    for shape in SHAPES {
        let filter = settings(shape, Slope::Db24, 2_000.0, 7.0, 1.3);
        let drawn = filter.design(48_000.0);
        for (frequency, heard) in
            FREQUENCIES
                .iter()
                .zip(measure_db(&filter, 48_000.0, &FREQUENCIES))
        {
            let drawn = drawn.gain_db_at(48_000.0, *frequency);
            assert!(
                (drawn.max(-100.0) - heard.max(-100.0)).abs() < 0.01,
                "{shape:?} at {frequency} Hz: drawn {drawn:.3} dB, heard {heard:.3} dB"
            );
        }
    }
}

#[test]
fn extreme_settings_stay_stable() {
    for sample_rate in [44_100.0, 96_000.0, 192_000.0] {
        for shape in SHAPES {
            for slope in SLOPES {
                for frequency in [10.0, 300.0, 6_000.0, 20_000.0, 30_000.0] {
                    for gain_db in [-30.0, -0.001, 0.0, 0.001, 30.0] {
                        for q in [0.025, 0.4, 0.5, 1.0, 40.0] {
                            let filter = settings(shape, slope, frequency, gain_db, q);
                            for c in filter.design(sample_rate).sections() {
                                let finite =
                                    [c.b0, c.b1, c.b2, c.a1, c.a2].iter().all(|x| x.is_finite());
                                assert!(
                                    finite,
                                    "{filter:?} at {sample_rate}: not a number in {c:?}"
                                );
                                // A biquad's feedback dies away only inside this
                                // triangle. Outside it, the output blows up.
                                assert!(
                                    c.a2.abs() < 1.0 && c.a1.abs() < 1.0 + c.a2,
                                    "{filter:?} at {sample_rate}: unstable {c:?}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }
}

/// The phase of a filter's response at `frequency`, in degrees, from its reaction
/// to a single click. Between -180 and 180.
fn measure_phase(settings: &FilterSettings, sample_rate: f64, frequency: f64) -> f64 {
    let cascade = settings.design(sample_rate);
    let mut response = vec![[0.0; 2]; sample_rate as usize];
    response[0] = [1.0; 2];
    for section in cascade.sections() {
        Biquad::default().process(section, &mut response);
    }
    let (mut real, mut imaginary) = (0.0, 0.0);
    for (n, [sample, _]) in response.into_iter().enumerate() {
        let angle = TAU * frequency * n as f64 / sample_rate;
        real += sample * angle.cos();
        imaginary -= sample * angle.sin();
    }
    imaginary.atan2(real).to_degrees()
}

#[test]
fn all_pass_phase_is_right_and_never_jumps() {
    let sample_rate = 48_000.0;
    for (slope, whole) in [
        (Slope::Db6, -180.0),
        (Slope::Db12, -360.0),
        (Slope::Db24, -720.0),
        (Slope::Db96, -2_880.0),
    ] {
        for (frequency, q) in [(50.0, 1.0), (1_000.0, 0.1), (1_000.0, 8.0), (15_000.0, 1.0)] {
            let settings = FilterSettings {
                shape: Shape::AllPass,
                slope,
                frequency,
                gain_db: 0.0,
                q,
                scale: 1.0,
            };
            let cascade = settings.design(sample_rate);
            let phase = |frequency| cascade.phase_at(sample_rate, frequency);
            for at in [40.0, 200.0, 900.0, 5_000.0, 17_000.0] {
                let turns = (phase(at) - measure_phase(&settings, sample_rate, at)) / 360.0;
                assert!(
                    (turns - turns.round()).abs() < 1e-4,
                    "{settings:?} at {at} Hz"
                );
            }

            assert!((phase(frequency) - whole / 2.0).abs() < 1e-6);
            assert!((phase(sample_rate / 2.0) - whole).abs() < 1e-6);
            let steps: Vec<f64> = (0..=24_000).map(|hz| phase(f64::from(hz))).collect();
            assert!(steps[0].abs() < 1e-6);
            // Always further down, so it never starts again after a full turn.
            assert!(steps.is_sorted_by(|before, after| after <= before));
        }
    }
}

/// The graph draws the phase of all kinds of filters.
#[test]
fn phase_is_right_and_only_jumps_where_nothing_is_left() {
    let sample_rate = 48_000.0;
    for shape in SHAPES {
        for slope in [Slope::Db6, Slope::Db12, Slope::Db48] {
            for (frequency, gain, q) in [
                (100.0, 6.0, 1.0),
                (1_000.0, -18.0, 0.3),
                (1_000.0, 18.0, 8.0),
                (15_000.0, -9.0, 1.0),
            ] {
                let settings = settings(shape, slope, frequency, gain, q);
                let cascade = settings.design(sample_rate);
                // The phase of almost nothing can't be measured.
                let heard = |at: &f64| cascade.gain_db_at(sample_rate, *at) > -80.0;
                for at in [40.0, 900.0, 17_000.0].into_iter().filter(heard) {
                    let phase = cascade.phase_at(sample_rate, at);
                    let turns = (phase - measure_phase(&settings, sample_rate, at)) / 360.0;
                    assert!(
                        (turns - turns.round()).abs() < 1e-4,
                        "{settings:?} at {at} Hz"
                    );
                }
                let mut last = cascade.phase_at(sample_rate, 10.0);
                for step in 1..20_000 {
                    let at = 10.0 * 2_350f64.powf(f64::from(step) / 20_000.0);
                    let phase = cascade.phase_at(sample_rate, at);
                    let is_silent = cascade.gain_db_at(sample_rate, at) < -40.0;
                    assert!(
                        (phase - last).abs() < 5.0 || is_silent,
                        "{settings:?}: from {last} to {phase} at {at} Hz"
                    );
                    last = phase;
                }
            }
        }
    }
}

fn scaled(shape: Shape, slope: Slope, q: f64, scale: f64) -> FilterSettings {
    FilterSettings {
        scale,
        ..settings(shape, slope, 1_000.0, 6.0, q)
    }
}

const WITHOUT_GAIN: [Shape; 4] = [Shape::LowCut, Shape::HighCut, Shape::Notch, Shape::BandPass];

#[test]
fn the_scale_multiplies_the_gain() {
    for shape in SHAPES.into_iter().filter(|shape| shape.uses_gain()) {
        for scale in [0.0, 0.5, 2.0] {
            let multiplied = settings(shape, Slope::Db24, 1_000.0, 6.0 * scale, 2.0);
            let measured = measure_db(
                &scaled(shape, Slope::Db24, 2.0, scale),
                48_000.0,
                &FREQUENCIES,
            );
            let expected = measure_db(&multiplied, 48_000.0, &FREQUENCIES);
            for (measured, expected) in measured.into_iter().zip(expected) {
                assert!((measured - expected).abs() < 1e-6, "{shape:?} x {scale}");
            }
        }
    }
}

/// These have no gain, so the scale changes how steep they are.
#[test]
fn the_scale_multiplies_the_slope_of_cuts_and_notches() {
    for shape in WITHOUT_GAIN {
        for (slope, scale, same_as) in [
            (Slope::Db24, 0.5, Slope::Db12),
            (Slope::Db96, 0.25, Slope::Db24),
            (Slope::Db12, 2.0, Slope::Db24),
            (Slope::Db24, 1.5, Slope::Db36),
            // Nothing is steeper than this.
            (Slope::Db72, 2.0, Slope::Db96),
        ] {
            // Wide and narrow ones group their poles in different ways.
            for q in [0.3, 1.0] {
                let has_q = matches!(shape, Shape::Notch | Shape::BandPass);
                let q = if has_q { q } else { 1.0 };
                let scaled = measure_db(&scaled(shape, slope, q, scale), 48_000.0, &FREQUENCIES);
                let expected = settings(shape, same_as, 1_000.0, 0.0, q);
                let expected = measure_db(&expected, 48_000.0, &FREQUENCIES);
                for (scaled, expected) in scaled.into_iter().zip(expected) {
                    let distance = scaled.max(-60.0) - expected.max(-60.0);
                    assert!(
                        distance.abs() < 0.7,
                        "{shape:?} {slope:?} x {scale}, Q {q}: {scaled} instead of {expected}"
                    );
                }
            }
        }
    }
}

#[test]
fn more_scale_removes_more() {
    for shape in WITHOUT_GAIN {
        for slope in [Slope::Db6, Slope::Db12, Slope::Db36] {
            // Below -100 dB, only rounding errors are left.
            let level = |scale, frequency| {
                let filter = scaled(shape, slope, 1.0, scale).design(48_000.0);
                filter.gain_db_at(48_000.0, frequency).max(-100.0)
            };
            // Only far from the corner. Next to a steeper slope, more is left.
            for frequency in FREQUENCIES.into_iter().filter(|f| level(1.0, *f) < -20.0) {
                assert_eq!(level(0.0, frequency), 0.0);
                for step in 1..=40 {
                    let scale = 0.05 * f64::from(step);
                    let (less, more) = (level(scale - 0.05, frequency), level(scale, frequency));
                    // While one pole takes over from another, it can stand still, but
                    // for rounding in the digital filter.
                    assert!(
                        more <= less + 0.3,
                        "{shape:?} {slope:?} x {scale} at {frequency} Hz: {more} after {less}"
                    );
                }
            }
        }
    }
}

#[test]
fn the_scale_of_an_all_pass_changes_only_the_phase() {
    for slope in SLOPES {
        for scale in [0.1, 0.5, 2.0] {
            let filter = scaled(Shape::AllPass, slope, 1.0, scale);
            for level in measure_db(&filter, 48_000.0, &FREQUENCIES) {
                assert!(level.abs() < 0.01, "{slope:?} x {scale}: {level} dB");
            }
            // Far from the centre, the phase follows the scale.
            let phase = |scale| {
                let filter = scaled(Shape::AllPass, slope, 1.0, scale);
                filter.design(48_000.0).phase_at(48_000.0, 20.0)
            };
            let ratio = phase(scale) / phase(1.0);
            assert!(
                (ratio / scale - 1.0).abs() < 0.02,
                "{slope:?} x {scale}: {ratio}"
            );
        }
    }
}
