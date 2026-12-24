// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! Does the gain of a dynamic band follow the right part of the sound, as far
//! and as fast as it should?

use std::f64::consts::TAU;

use pequliar_dsp::{Curve, Dynamics, DynamicsSettings, FrequencyRange, Placement};

const SAMPLE_RATE: f64 = 48_000.0;
const STEP: usize = 16;

const SETTINGS: DynamicsSettings = DynamicsSettings {
    range_db: -12.0,
    thresholds_db: Some([-30.0, -10.0]),
    curve: Curve::Linear,
    attack: Some(0.01),
    release: Some(0.1),
    detector: FrequencyRange {
        low: 500.0,
        high: 2_000.0,
    },
    placement: Placement::Stereo,
};

fn dynamics() -> Dynamics {
    let mut dynamics = Dynamics::default();
    dynamics.set_sample_rate(SAMPLE_RATE);
    dynamics
}

/// Plays a sine on both channels, multiplied by `channels`. Returns the gain
/// after every step.
fn play(
    dynamics: &mut Dynamics,
    settings: &DynamicsSettings,
    (frequency, level_db): (f64, f64),
    channels: [f64; 2],
    seconds: f64,
) -> Vec<f64> {
    let peak = 10f64.powf(level_db / 20.0);
    let steps = (seconds * SAMPLE_RATE) as usize / STEP;
    (0..steps)
        .map(|step| {
            let frames: [_; STEP] = std::array::from_fn(|n| {
                let time = (step * STEP + n) as f64 / SAMPLE_RATE;
                let sample = peak * (TAU * frequency * time).sin();
                channels.map(|gain| gain * sample)
            });
            dynamics.process(settings, &frames)
        })
        .collect()
}

fn last(gains: &[f64]) -> f64 {
    *gains.last().unwrap()
}

/// The gain that a steady sine leads to.
fn settled(settings: &DynamicsSettings, sine: (f64, f64), channels: [f64; 2]) -> f64 {
    last(&play(&mut dynamics(), settings, sine, channels, 3.0))
}

#[test]
fn only_loud_sound_moves_the_gain() {
    for range_db in [-12.0, 12.0] {
        let settings = DynamicsSettings {
            range_db,
            ..SETTINGS
        };
        let gain = |level| settled(&settings, (1_000.0, level), [1.0; 2]);
        assert_eq!(gain(-40.0), 0.0);
        assert!((gain(-5.0) - range_db).abs() < 0.01);
        let halfway = gain(-20.0) / range_db;
        assert!((halfway - 0.5).abs() < 0.03, "{halfway}");
    }
}

/// With a range as large as the distance between the thresholds, every level in
/// between comes out the same.
#[test]
fn a_band_can_hold_a_level() {
    let settings = DynamicsSettings {
        range_db: -10.0,
        thresholds_db: Some([-30.0, -20.0]),
        ..SETTINGS
    };
    for level in [-30.0, -27.5, -25.0, -22.5, -20.0] {
        let output = level + settled(&settings, (1_000.0, level), [1.0; 2]);
        assert!((output + 30.0).abs() < 0.3, "{output} at {level} dB");
    }
}

#[test]
fn the_level_of_a_sine_is_its_peak() {
    let mut dynamics = dynamics();
    play(&mut dynamics, &SETTINGS, (1_000.0, -18.0), [1.0; 2], 1.0);
    assert!((dynamics.level_db() + 18.0).abs() < 0.5);
}

#[test]
fn only_the_detector_range_counts() {
    let gain = |frequency| settled(&SETTINGS, (frequency, -10.0), [1.0; 2]);
    assert!(gain(1_000.0) < -10.0);
    assert!(gain(60.0) > -0.01);
    assert!(gain(16_000.0) > -0.01);
}

#[test]
fn only_the_part_of_the_band_counts() {
    use Placement::*;
    for (channels, hears) in [
        ([1.0, 1.0], vec![Stereo, Left, Right, Mid]),
        ([1.0, -1.0], vec![Stereo, Left, Right, Side]),
        ([1.0, 0.0], vec![Stereo, Left, Mid, Side]),
        ([0.0, 1.0], vec![Stereo, Right, Mid, Side]),
    ] {
        for placement in [Stereo, Left, Right, Mid, Side] {
            let settings = DynamicsSettings {
                placement,
                ..SETTINGS
            };
            let gain = settled(&settings, (1_000.0, -5.0), channels);
            let moves = gain < -1.0;
            assert_eq!(
                moves,
                hears.contains(&placement),
                "{placement:?} {channels:?}"
            );
        }
    }
}

#[test]
fn attack_and_release_take_the_time_they_say() {
    /// How long it takes to cover 63 % of the way to the last value.
    fn time(gains: &[f64], start: f64) -> f64 {
        let way = last(gains) - start;
        let steps = gains
            .iter()
            .position(|gain| (gain - start) / way >= 0.632)
            .unwrap();
        (steps * STEP) as f64 / SAMPLE_RATE
    }

    for (attack, release) in [(0.02, 0.1), (0.1, 0.5)] {
        let settings = DynamicsSettings {
            attack: Some(attack),
            release: Some(release),
            ..SETTINGS
        };
        let mut dynamics = dynamics();
        let loud = play(&mut dynamics, &settings, (1_000.0, 0.0), [1.0; 2], 4.0);
        let quiet = play(&mut dynamics, &settings, (1_000.0, -60.0), [1.0; 2], 6.0);
        // The level needs a moment as well, so allow a few milliseconds.
        let measured = time(&loud, 0.0);
        assert!((measured - attack).abs() < 0.004, "{measured}");
        let measured = time(&quiet, last(&loud));
        assert!((measured - release).abs() < 0.01, "{measured}");
    }
}

const AUTO: DynamicsSettings = DynamicsSettings {
    thresholds_db: None,
    attack: None,
    release: None,
    ..SETTINGS
};

#[test]
fn an_automatic_threshold_suits_any_level() {
    for level in [-10.0, -30.0, -50.0] {
        let mut dynamics = dynamics();
        let steady = play(&mut dynamics, &AUTO, (1_000.0, level), [1.0; 2], 6.0);
        let share = last(&steady) / AUTO.range_db;
        assert!((share - 0.5).abs() < 0.05, "{share} at {level} dB");
        // Louder than usual, then quieter than usual.
        let loud = play(&mut dynamics, &AUTO, (1_000.0, level + 9.0), [1.0; 2], 0.2);
        assert!(last(&loud) / AUTO.range_db > 0.85);
        let quiet = play(&mut dynamics, &AUTO, (1_000.0, level - 9.0), [1.0; 2], 1.0);
        assert!(last(&quiet) / AUTO.range_db < 0.3, "{}", last(&quiet));
    }
}

#[test]
fn a_pause_hardly_changes_the_automatic_threshold() {
    let mut dynamics = dynamics();
    play(&mut dynamics, &AUTO, (1_000.0, -20.0), [1.0; 2], 6.0);
    let before = dynamics.thresholds_db()[0];
    play(&mut dynamics, &AUTO, (1_000.0, -200.0), [1.0; 2], 10.0);
    assert!((dynamics.thresholds_db()[0] - before).abs() < 1.0);
    play(&mut dynamics, &AUTO, (1_000.0, -60.0), [1.0; 2], 2.0);
    assert!((dynamics.thresholds_db()[0] - before).abs() < 5.0);
}

#[test]
fn the_automatic_release_is_faster_after_a_short_peak() {
    let settings = DynamicsSettings {
        thresholds_db: Some([-30.0, -10.0]),
        ..AUTO
    };
    let left_over = |seconds| {
        let mut dynamics = dynamics();
        play(&mut dynamics, &settings, (1_000.0, 0.0), [1.0; 2], seconds);
        last(&play(
            &mut dynamics,
            &settings,
            (1_000.0, -60.0),
            [1.0; 2],
            0.25,
        ))
    };
    let (short, long) = (left_over(0.05), left_over(3.0));
    assert!(short > -2.0, "{short}");
    assert!(long < -6.0, "{long}");
}

#[test]
fn a_steady_low_note_keeps_a_steady_gain() {
    // A gain that wobbles along with the wave would distort it.
    let settings = DynamicsSettings {
        thresholds_db: Some([-24.0, -6.0]),
        detector: FrequencyRange {
            low: 30.0,
            high: 120.0,
        },
        ..AUTO
    };
    let gains = play(&mut dynamics(), &settings, (60.0, -15.0), [1.0; 2], 3.0);
    let settled = &gains[gains.len() / 2..];
    let most = settled.iter().copied().fold(f64::MIN, f64::max);
    let least = settled.iter().copied().fold(f64::MAX, f64::min);
    assert!(most - least < 0.1, "between {least} and {most} dB");
}
