// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Do the meters read what the standards say they should?

use std::f64::consts::TAU;

use pequliar_dsp::{Meter, Readings, SILENCE_DB};

/// Plays a 1 kHz tone on both channels for each `(level in dBFS, seconds)`.
fn play(meter: &mut Meter, sample_rate: f64, parts: &[(f64, f64)]) -> Readings {
    let mut n = 0;
    for (level, seconds) in parts {
        let peak = 10f64.powf(level / 20.0);
        for _ in 0..(seconds * sample_rate) as usize {
            let sample = peak * (TAU * 1_000.0 * f64::from(n) / sample_rate).sin();
            meter.process(&[[sample; 2]], true);
            n += 1;
        }
    }
    *meter.readings()
}

fn assert_close(reading: f64, expected: f64, tolerance: f64) {
    assert!(
        (reading - expected).abs() <= tolerance,
        "it reads {reading} instead of {expected}"
    );
}

/// The test signals and limits of EBU Tech 3341, cases 1 to 5.
#[test]
fn loudness_passes_the_ebu_tests() {
    let cases: [&[(f64, f64)]; 5] = [
        &[(-23.0, 20.0)],
        &[(-33.0, 20.0)],
        &[(-36.0, 10.0), (-23.0, 60.0), (-36.0, 10.0)],
        &[
            (-72.0, 10.0),
            (-36.0, 10.0),
            (-23.0, 60.0),
            (-36.0, 10.0),
            (-72.0, 10.0),
        ],
        &[(-26.0, 20.0), (-20.0, 20.1), (-26.0, 20.0)],
    ];
    for (parts, expected) in cases.into_iter().zip([-23.0, -33.0, -23.0, -23.0, -23.0]) {
        let readings = play(&mut Meter::new(48_000.0), 48_000.0, parts);
        assert_close(readings.integrated, expected, 0.1);
    }
}

#[test]
fn loudness_is_the_same_at_every_sample_rate() {
    for sample_rate in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
        let readings = play(&mut Meter::new(sample_rate), sample_rate, &[(-23.0, 4.0)]);
        assert_close(readings.momentary, -23.0, 0.1);
        assert_close(readings.short_term, -23.0, 0.1);
        assert_close(readings.integrated, -23.0, 0.1);
    }
}

#[test]
fn momentary_and_short_term_forget_at_their_own_pace() {
    let mut meter = Meter::new(48_000.0);
    play(&mut meter, 48_000.0, &[(-20.0, 5.0)]);
    let readings = play(&mut meter, 48_000.0, &[(-40.0, 1.0)]);
    assert_close(readings.momentary, -40.0, 0.1);
    assert_close(readings.short_term, -21.7, 0.2);
}

#[test]
fn integrated_loudness_can_skip_and_restart() {
    let mut meter = Meter::new(48_000.0);
    play(&mut meter, 48_000.0, &[(-30.0, 3.0)]);
    for n in 0..48_000 {
        let sample = 0.9 * (TAU * 1_000.0 * f64::from(n) / 48_000.0).sin();
        meter.process(&[[sample; 2]], false);
    }
    assert_close(meter.readings().integrated, -30.0, 0.1);

    meter.restart_integrated();
    assert_eq!(meter.readings().integrated, SILENCE_DB);
    // Leave out the first moments, which still contain the old sound.
    play(&mut meter, 48_000.0, &[(-20.0, 0.5)]);
    meter.restart_integrated();
    assert_close(
        play(&mut meter, 48_000.0, &[(-20.0, 2.0)]).integrated,
        -20.0,
        0.1,
    );
}

#[test]
fn rms_measures_each_channel() {
    let mut meter = Meter::new(48_000.0);
    for n in 0..48_000 {
        let sample = (TAU * 1_000.0 * f64::from(n) / 48_000.0).sin();
        meter.process(&[[sample, sample / 10.0]], true);
    }
    // The power of a sine is half of its squared peak.
    let [left, right] = meter.readings().rms;
    assert_close(left, -3.01, 0.01);
    assert_close(right, -23.01, 0.01);
}

#[test]
fn the_vu_needle_moves_as_the_standard_asks() {
    let mut meter = Meter::new(48_000.0);
    let share = |vu: f64| 10f64.powf(vu / 20.0);

    let after_300_ms = share(play(&mut meter, 48_000.0, &[(-18.0, 0.3)]).vu[0]);
    assert_close(after_300_ms, 0.99, 0.01);
    let mut highest: f64 = 0.0;
    for _ in 0..100 {
        highest = highest.max(share(play(&mut meter, 48_000.0, &[(-18.0, 0.01)]).vu[0]));
    }
    assert!((1.01..=1.015).contains(&highest), "overshoots to {highest}");
    assert_close(play(&mut meter, 48_000.0, &[(-18.0, 1.0)]).vu[0], 0.0, 0.02);
}

#[test]
fn silence_reads_as_silence() {
    let mut meter = Meter::new(48_000.0);
    meter.process(&[[0.0; 2]; 48_000], true);
    assert_eq!(*meter.readings(), Readings::default());
}

#[test]
fn a_reset_forgets_everything() {
    let mut meter = Meter::new(48_000.0);
    play(&mut meter, 48_000.0, &[(-20.0, 5.0)]);
    meter.reset();
    assert_eq!(*meter.readings(), Readings::default());
    let mut new = Meter::new(48_000.0);
    let parts = [(-30.0, 1.0)];
    assert_eq!(
        play(&mut meter, 48_000.0, &parts),
        play(&mut new, 48_000.0, &parts)
    );
}
