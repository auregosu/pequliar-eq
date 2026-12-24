// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! Does the linear phase EQ change the level like the normal one, and nothing
//! else?

use std::f64::consts::TAU;

use pequliar_dsp::{
    Band, BandSettings, FilterSettings, LinearPhase, MovedBand, Placement, Shape, Slope,
};

const SAMPLE_RATE: f64 = 48_000.0;
const LENGTHS: [usize; 5] = [4_096, 8_192, 16_384, 32_768, 131_072];

fn filter(shape: Shape, frequency: f64, gain_db: f64, q: f64) -> FilterSettings {
    FilterSettings {
        shape,
        slope: Slope::Db12,
        frequency,
        gain_db,
        q,
        scale: 1.0,
    }
}

/// Without dynamics.
fn still(settings: BandSettings) -> MovedBand {
    MovedBand {
        settings,
        shift_db: 0.0,
    }
}

fn linear(length: usize, bands: &[BandSettings]) -> LinearPhase {
    let mut linear = LinearPhase::new(length, SAMPLE_RATE, 24);
    linear.set_bands(bands.iter().copied().map(still));
    linear.reset();
    linear
}

/// The output for a single click on one or both channels.
fn impulse_response(linear: &mut LinearPhase, input: [f64; 2]) -> Vec<[f64; 2]> {
    let samples = 2 * linear.latency() + 1;
    (0..samples)
        .map(|n| linear.process(if n == 0 { input } else { [0.0; 2] }))
        .collect()
}

/// The gain at a frequency, in dB, and the delay-free phase in degrees.
fn measure(response: &[[f64; 2]], channel: usize, latency: usize, frequency: f64) -> (f64, f64) {
    let step = TAU * frequency / SAMPLE_RATE;
    let (mut re, mut im) = (0.0, 0.0);
    for (n, sample) in response.iter().enumerate() {
        let (sin, cos) = (step * (n as f64 - latency as f64)).sin_cos();
        re += sample[channel] * cos;
        im -= sample[channel] * sin;
    }
    (20.0 * re.hypot(im).log10(), im.atan2(re).to_degrees())
}

/// The gain of the same bands without linear phase, for both channels in dB.
fn normal_gains(bands: &[BandSettings], input: [f64; 2], frequency: f64) -> [f64; 2] {
    let mut normal: Vec<Band> = bands
        .iter()
        .map(|(filter, placement)| {
            let mut band = Band::default();
            band.set_filter(filter.design(SAMPLE_RATE), *placement, false);
            band
        })
        .collect();
    let response: Vec<[f64; 2]> = (0..1 << 15)
        .map(|n| {
            let input = if n == 0 { input } else { [0.0; 2] };
            normal
                .iter_mut()
                .fold(input, |frame, band| band.process(frame))
        })
        .collect();
    [0, 1].map(|channel| measure(&response, channel, 0, frequency).0)
}

#[test]
fn it_changes_the_level_but_not_the_phase() {
    let shapes = [
        (Shape::Bell, 1_000.0, 9.0),
        (Shape::LowShelf, 200.0, -9.0),
        (Shape::HighShelf, 5_000.0, 9.0),
        (Shape::LowCut, 150.0, 0.0),
        (Shape::HighCut, 9_000.0, 0.0),
        (Shape::BandPass, 1_000.0, 0.0),
        (Shape::TiltShelf, 1_000.0, 9.0),
        (Shape::FlatTilt, 1_000.0, 9.0),
    ];
    for (shape, frequency, gain) in shapes {
        let bands = [(filter(shape, frequency, gain, 1.0), Placement::Stereo)];
        for length in [4_096, 16_384] {
            let mut linear = linear(length, &bands);
            let response = impulse_response(&mut linear, [1.0; 2]);
            for frequency in [100.0, 700.0, 1_000.0, 3_000.0, 12_000.0] {
                let [expected, _] = normal_gains(&bands, [1.0; 2], frequency);
                let (level, phase) = measure(&response, 0, linear.latency(), frequency);
                assert!(
                    (level - expected).abs() < 0.1,
                    "{shape:?}, {length}: {level} dB at {frequency} Hz, not {expected}"
                );
                assert!(phase.abs() < 1e-3, "{shape:?}: {phase} degrees");
            }
        }
    }
}

#[test]
fn a_longer_response_is_more_exact() {
    let narrow = filter(Shape::Bell, 60.0, 12.0, 4.0);
    let error = |length| {
        let mut linear = linear(length, &[(narrow, Placement::Stereo)]);
        let response = impulse_response(&mut linear, [1.0; 2]);
        (measure(&response, 0, linear.latency(), 60.0).0 - 12.0).abs()
    };
    let errors = LENGTHS.map(error);
    assert!(errors.is_sorted_by(|a, b| a > b), "{errors:?}");
    assert!(errors[4] < 0.01, "{errors:?}");
}

#[test]
fn left_right_mid_and_side_bands_work_together() {
    let band = |frequency, gain, placement| {
        let filter = filter(Shape::Bell, frequency, gain, 1.0);
        (filter, placement)
    };
    let bands = [
        band(1_000.0, 6.0, Placement::Left),
        band(1_200.0, -12.0, Placement::Mid),
        band(900.0, 9.0, Placement::Right),
        band(1_100.0, 6.0, Placement::Side),
        band(1_000.0, -3.0, Placement::Stereo),
    ];
    for count in 1..=bands.len() {
        let bands = &bands[..count];
        for input in [[1.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, -1.0]] {
            let mut linear = linear(4_096, bands);
            let response = impulse_response(&mut linear, input);
            // Where the bands meet, the normal EQ mixes the channels at different
            // phases, so the two can only be compared band by band.
            let expected = expected_gains(bands, input, 1_000.0);
            for (channel, expected) in expected.into_iter().enumerate() {
                let (level, _) = measure(&response, channel, linear.latency(), 1_000.0);
                let same = (level - expected).abs() < 0.1 || level.max(expected) < -60.0;
                assert!(same, "{count} bands, {input:?}: {level} dB, not {expected}");
            }
        }
    }
}

/// What the gains of the bands add up to if none of them changes the phase.
fn expected_gains(bands: &[BandSettings], input: [f64; 2], frequency: f64) -> [f64; 2] {
    let output = bands
        .iter()
        .fold(input, |[left, right], (filter, placement)| {
            let gain = filter
                .design(SAMPLE_RATE)
                .gain_db_at(SAMPLE_RATE, frequency);
            let gain = 10f64.powf(gain / 20.0);
            let (mid, side) = ((left + right) / 2.0, (left - right) / 2.0);
            match placement {
                Placement::Stereo => [left * gain, right * gain],
                Placement::Left => [left * gain, right],
                Placement::Right => [left, right * gain],
                Placement::Mid => [mid * gain + side, mid * gain - side],
                Placement::Side => [mid + side * gain, mid - side * gain],
            }
        });
    output.map(|output| 20.0 * output.abs().max(1e-6).log10())
}

#[test]
fn without_bands_it_only_delays() {
    let all_pass = filter(Shape::AllPass, 1_000.0, 0.0, 1.0);
    for bands in [vec![], vec![(all_pass, Placement::Stereo)]] {
        for (length, latency) in LENGTHS
            .into_iter()
            .zip([3_072, 5_120, 9_216, 17_408, 66_560])
        {
            let mut linear = linear(length, &bands);
            assert_eq!(linear.latency(), latency);
            for n in 0..2 * latency {
                let sound = |n: usize| ((n * n) as f64 * 0.001).sin();
                let [left, right] = linear.process([sound(n), -sound(n)]);
                let expected = n.checked_sub(latency).map_or(0.0, sound);
                assert!(
                    (left - expected).abs() < 1e-9,
                    "{left} at {n}, not {expected}"
                );
                assert!((right + expected).abs() < 1e-9);
            }
        }
    }
}

#[test]
fn the_delay_takes_equally_long_at_every_sample_rate() {
    for (rate, latency) in [
        (44_100.0, 5_120),
        (48_000.0, 5_120),
        (96_000.0, 10_240),
        (192_000.0, 20_480),
    ] {
        assert_eq!(LinearPhase::latency_of(8_192, rate), latency);
        assert_eq!(LinearPhase::new(8_192, rate, 1).latency(), latency);
    }
}

#[test]
fn a_change_is_heard_together_with_the_sound_of_that_moment() {
    let shelf = |gain| {
        (
            filter(Shape::LowShelf, 5_000.0, gain, 1.0),
            Placement::Stereo,
        )
    };
    let mut linear = linear(8_192, &[shelf(0.0)]);
    let (change, block) = (20_000, 1_024);
    let when_heard = change + linear.latency();
    assert_eq!(linear.reaction_time(), linear.latency());
    for n in 0..40_000 {
        if n == change {
            linear.set_bands([still(shelf(-6.0))]);
        }
        // A constant input is the lowest frequency there is.
        let [output, _] = linear.process([1.0; 2]);
        if n > linear.latency() + 4_096 && n < when_heard - block {
            assert!((output - 1.0).abs() < 1e-3, "{output} at {n}");
        }
        if n > when_heard + block {
            assert!((output - 0.501).abs() < 1e-3, "{output} at {n}");
        }
    }
}

#[test]
fn changes_do_not_click() {
    let band = |gain| (filter(Shape::Bell, 200.0, gain, 1.0), Placement::Stereo);
    let mut linear = linear(4_096, &[band(-12.0)]);
    let mut outputs = Vec::new();
    for n in 0..60_000 {
        match n {
            20_000 => linear.set_bands([still(band(12.0))]),
            40_000 => linear.set_bands([]),
            _ => {}
        }
        let sine = (TAU * 200.0 * f64::from(n) / SAMPLE_RATE).sin();
        outputs.push(linear.process([sine; 2])[0]);
    }
    // A click is a sudden bend. At its loudest, the sine itself bends this much.
    // The start and the end of the fade add a little. Without a fade, the change
    // would bend it a thousand times more.
    let steepest = 3.98 * (TAU * 200.0 / SAMPLE_RATE).powi(2);
    for three in outputs[10_000..].windows(3) {
        let bend = (three[0] - 2.0 * three[1] + three[2]).abs();
        assert!(bend < steepest * 3.0, "{bend}");
    }
}

#[test]
fn after_a_reset_nothing_of_the_old_sound_is_left() {
    let bands = [(filter(Shape::Bell, 100.0, 12.0, 4.0), Placement::Stereo)];
    let mut linear = linear(4_096, &bands);
    for _ in 0..10_000 {
        linear.process([1.0, -1.0]);
    }
    linear.reset();
    assert!((0..10_000).all(|_| linear.process([0.0; 2]) == [0.0; 2]));
}
