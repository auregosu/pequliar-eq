// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Checks that the whole EQ does to the sound what it says, and nothing else.
//!
//! These are the tests that a skeptical mixing engineer would run on a plugin.
//! They only use what a DAW can also do: play sounds through it, turn its knobs
//! and look at what comes out. To see the numbers behind them, run
//! `cargo test integrity -- --nocapture`.

use std::f64::consts::TAU;

use realfft::{RealFftPlanner, num_complex::Complex};

use crate::{
    choices::{FilterLength, Phase, PlacementChoice, ShapeChoice, SlopeChoice},
    params::EqParams,
    tests::{SAMPLE_RATE, Sound, automate, engine, engine_at, play, set, unused},
};

/// The length of the sounds to look at closely.
const LENGTH: usize = 65_536;

/// Turns on a band.
pub fn band(
    params: &EqParams,
    index: usize,
    shape: ShapeChoice,
    frequency: f32,
    gain: f32,
    q: f32,
) {
    let band = &params.bands[index];
    set(&band.used, true);
    set(&band.shape, shape);
    set(&band.frequency, frequency);
    set(&band.gain, gain);
    set(&band.q, q);
}

/// What someone could do to a vocal: five bands with strong settings.
fn busy() -> EqParams {
    let params = unused();
    band(&params, 0, ShapeChoice::LowCut, 90.0, 0.0, 1.0);
    set(&params.bands[0].slope, SlopeChoice::Db24);
    band(&params, 1, ShapeChoice::Bell, 250.0, -6.0, 1.4);
    band(&params, 2, ShapeChoice::Bell, 3_000.0, 9.0, 4.0);
    band(&params, 3, ShapeChoice::Bell, 7_000.0, -12.0, 8.0);
    band(&params, 4, ShapeChoice::HighShelf, 12_000.0, 5.0, 1.0);
    params
}

/// The same frequency on both channels. It fits into `LENGTH` a whole number of
/// times, so that a Fourier transform can tell it from everything else.
fn sine(frequency: f64, level_db: f64, samples: usize) -> Sound {
    let step = TAU * whole(frequency) / SAMPLE_RATE;
    let peak = 10f64.powf(level_db / 20.0);
    let wave: Vec<_> = (0..samples)
        .map(|n| (peak * (step * n as f64).sin()) as f32)
        .collect();
    [wave.clone(), wave]
}

/// The nearest frequency that fits.
fn whole(frequency: f64) -> f64 {
    let unit = SAMPLE_RATE / LENGTH as f64;
    (frequency / unit).round() * unit
}

/// Two different channels of white noise, with peaks at -6 dB.
pub fn noise(samples: usize) -> Sound {
    let mut state = 1u32;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        (f64::from(state) / f64::from(u32::MAX) - 0.5) as f32
    };
    let both: Vec<_> = (0..samples).map(|_| [next(), next()]).collect();
    [0, 1].map(|channel| both.iter().map(|frame| frame[channel]).collect())
}

fn sum(one: &Sound, other: &Sound) -> Sound {
    [0, 1].map(|channel| {
        let pairs = one[channel].iter().zip(&other[channel]);
        pairs.map(|(one, other)| one + other).collect()
    })
}

fn spectrum(samples: &[f32]) -> Vec<Complex<f64>> {
    let fft = RealFftPlanner::new().plan_fft_forward(samples.len());
    let mut samples: Vec<_> = samples.iter().map(|x| f64::from(*x)).collect();
    let mut spectrum = fft.make_output_vec();
    fft.process(&mut samples, &mut spectrum).unwrap();
    spectrum
}

/// Everything in the sound except for these frequencies and those up to `near` next to
/// them, in dB. A sine with a peak at full scale would be 0 dB.
fn rest_db(samples: &[f32], frequencies: &[f64], near: f64) -> f64 {
    let end = &samples[samples.len() - LENGTH..];
    let bin = |frequency: f64| (frequency * LENGTH as f64 / SAMPLE_RATE).round() as usize;
    let is_wanted = |other: usize| {
        let mut distances = frequencies.iter().map(|f| bin(*f).abs_diff(other));
        distances.any(|distance| distance <= bin(near))
    };
    let spectrum = spectrum(end).into_iter().enumerate();
    let rest: f64 = spectrum
        .filter(|(bin, _)| !is_wanted(*bin))
        .map(|(_, value)| value.norm_sqr())
        .sum();
    let full = (LENGTH as f64 / 2.0).powi(2);
    10.0 * (rest / full).log10()
}

/// The largest difference between two sounds, in dB below full scale.
fn difference_db(one: &Sound, other: &Sound) -> f64 {
    let largest = one
        .iter()
        .flatten()
        .zip(other.iter().flatten())
        .map(|(one, other)| f64::from(one - other).abs())
        // Unlike `max`, this also finds numbers that aren't valid.
        .max_by(f64::total_cmp);
    20.0 * largest.unwrap_or_default().log10()
}

/// Everything above a frequency, in dB. The sound may start and end anywhere.
fn above_db(samples: &[f32], frequency: f64) -> f64 {
    let length = samples.len() as f64;
    let faded: Vec<_> = samples
        .iter()
        .enumerate()
        .map(|(n, sample)| {
            // A Blackman-Harris window, which keeps a tone away from the others.
            let angle = TAU * n as f64 / length;
            let window = 0.358_75 - 0.488_29 * angle.cos() + 0.141_28 * (2.0 * angle).cos()
                - 0.011_68 * (3.0 * angle).cos();
            (f64::from(*sample) * window) as f32
        })
        .collect();
    let first = (frequency * length / SAMPLE_RATE) as usize;
    let power: f64 = spectrum(&faded)[first..]
        .iter()
        .map(Complex::norm_sqr)
        .sum();
    10.0 * (power / (length * 0.358_75 / 2.0).powi(2)).log10()
}

fn play_new(params: &EqParams, sound: &Sound) -> Sound {
    play(&mut engine(params), params, sound, 512, |_| {})
}

/// An EQ that isn't doing anything should give back exactly the same numbers.
#[test]
fn without_bands_every_bit_stays_the_same() {
    let sound = noise(48_000);
    assert_eq!(play_new(&unused(), &sound), sound);

    let params = busy();
    set(&params.bypass, true);
    set(&params.output_gain, 6.0);
    assert_eq!(play_new(&params, &sound), sound);

    // Bands that are switched off.
    let params = busy();
    for band in &params.bands {
        set(&band.on, false);
    }
    assert_eq!(play_new(&params, &sound), sound);
}

/// Bands with a gain of zero are filters that happen to cancel out. What is left
/// is only rounding.
#[test]
fn bands_at_zero_change_nothing() {
    let params = unused();
    band(&params, 0, ShapeChoice::Bell, 100.0, 0.0, 0.7);
    band(&params, 1, ShapeChoice::LowShelf, 300.0, 0.0, 1.0);
    band(&params, 2, ShapeChoice::HighShelf, 5_000.0, 0.0, 1.0);
    let sound = noise(48_000);
    let difference = difference_db(&play_new(&params, &sound), &sound);
    println!("bands at zero: {difference:.0} dB");
    assert!(difference < -140.0, "{difference} dB");
}

/// Saturation would show up as harmonics, and aliasing at any other place.
#[test]
fn a_tone_stays_a_tone() {
    for linear in [false, true] {
        let params = busy();
        if linear {
            set(&params.phase, Phase::Linear);
        }
        for frequency in [50.0, 1_000.0, 3_000.0, 15_000.0] {
            for level in [0.0, -60.0] {
                let output = play_new(&params, &sine(frequency, level, 3 * LENGTH));
                let rest = rest_db(&output[0], &[whole(frequency)], 0.0) - level;
                println!(
                    "distortion at {frequency} Hz, {level} dB, linear: {linear}: {rest:.0} dB"
                );
                assert!(rest < -135.0, "{rest} dB");
            }
        }
    }
}

/// Two tones at once could also produce sums and differences.
#[test]
fn two_tones_stay_two_tones() {
    let (low, high) = (whole(60.0), whole(7_000.0));
    let both = sum(&sine(low, -6.0, 3 * LENGTH), &sine(high, -6.0, 3 * LENGTH));
    let output = play_new(&busy(), &both);
    let rest = rest_db(&output[0], &[low, high], 0.0);
    println!("intermodulation: {rest:.0} dB");
    assert!(rest < -130.0, "{rest} dB");
}

/// The EQ has to treat a mix like the sum of its tracks, however loud. Even far
/// above 0 dB, nothing may clip inside.
#[test]
fn a_mix_is_the_sum_of_its_tracks() {
    for linear in [false, true] {
        let params = busy();
        if linear {
            set(&params.phase, Phase::Linear);
        }
        let (one, other) = (noise(48_000), sine(440.0, 24.0, 48_000));
        let together = play_new(&params, &sum(&one, &other));
        let apart = sum(&play_new(&params, &one), &play_new(&params, &other));
        let difference = difference_db(&together, &apart) - 24.0;
        println!("mix against its tracks, linear: {linear}: {difference:.0} dB");
        assert!(difference < -125.0, "{difference} dB");
    }
}

/// What the graph shows is what the sound gets, for all bands together and at every
/// sample rate.
#[test]
fn the_sound_follows_the_graph() {
    for sample_rate in [44_100.0, 48_000.0, 96_000.0, 192_000.0] {
        for linear in [false, true] {
            let params = busy();
            if linear {
                set(&params.phase, Phase::Linear);
                set(&params.filter_length, FilterLength::Samples32768);
            }
            let mut engine = engine_at(&params, sample_rate);
            let mut impulse = [vec![0.0; 4 * LENGTH], vec![0.0; 4 * LENGTH]];
            impulse.iter_mut().for_each(|channel| channel[0] = 1.0);
            let output = play(&mut engine, &params, &impulse, 512, |_| {});
            let heard = spectrum(&output[0]);
            let mut worst = 0.0f64;
            for step in 0..200 {
                let frequency = 30.0 * (20_000.0f64 / 30.0).powf(f64::from(step) / 199.0);
                let bin = (frequency * output[0].len() as f64 / sample_rate).round();
                let frequency = bin * sample_rate / output[0].len() as f64;
                let drawn: f64 = params.bands[..5]
                    .iter()
                    .map(|band| {
                        let filter = band.target().design(sample_rate);
                        filter.gain_db_at(sample_rate, frequency)
                    })
                    .sum();
                let heard = 20.0 * heard[bin as usize].norm().log10();
                assert!(heard.is_finite());
                worst = worst.max((heard - drawn).abs());
            }
            println!("graph at {sample_rate} Hz, linear: {linear}: {worst:.4} dB off");
            assert!(worst < if linear { 0.1 } else { 0.001 }, "{worst} dB");
        }
    }
}

/// Linear phase means that the sound is delayed, and otherwise the same backwards
/// and forwards in time. The DAW makes up for exactly the delay that we report.
#[test]
fn linear_phase_is_symmetric_around_the_reported_latency() {
    for length in [FilterLength::Samples4096, FilterLength::Samples32768] {
        let params = busy();
        set(&params.phase, Phase::Linear);
        set(&params.filter_length, length);
        let mut engine = engine(&params);
        let latency = engine.latency();
        let start = LENGTH;
        let mut impulse = [vec![0.0; 2 * LENGTH], vec![0.0; 2 * LENGTH]];
        impulse.iter_mut().for_each(|channel| channel[start] = 1.0);
        let [output, _] = play(&mut engine, &params, &impulse, 512, |_| {});
        let loudest = (0..output.len()).max_by(|one, other| {
            let level = |n: &usize| output[*n].abs();
            level(one).total_cmp(&level(other))
        });
        assert_eq!(loudest, Some(start + latency));
        let middle = start + latency;
        let worst = (0..latency)
            .map(|n| f64::from(output[middle - n] - output[middle + n]).abs())
            .fold(0.0, f64::max);
        println!("asymmetry: {:.0} dB", 20.0 * worst.log10());

        assert!(worst < 1e-7);
    }
}

/// The channels only touch each other in bands that work on mid or side.
#[test]
fn the_channels_stay_apart() {
    let params = busy();
    let [left, _] = noise(48_000);
    let silence = vec![0.0; left.len()];
    let output = play_new(&params, &[left.clone(), silence.clone()]);
    assert_eq!(output[1], silence);
    // And they get exactly the same treatment.
    let output = play_new(&params, &[left.clone(), left.clone()]);
    assert_eq!(output[0], output[1]);
    // A band on the side has nothing to do for a mono sound.
    let params = unused();
    band(&params, 0, ShapeChoice::Bell, 1_000.0, 12.0, 1.0);
    set(&params.bands[0].placement, PlacementChoice::Side);
    let mono = [left.clone(), left];
    let difference = difference_db(&play_new(&params, &mono), &mono);
    assert!(difference < -140.0, "{difference} dB");
}

/// DAWs use all kinds of buffer sizes, and some change them all the time.
#[test]
fn the_buffer_size_does_not_matter() {
    let params = busy();
    let sound = noise(24_000);
    let usual = play_new(&params, &sound);
    for size in [1, 7, 64, 100, 1_024, 5_000] {
        let output = play(&mut engine(&params), &params, &sound, size, |_| {});
        let difference = difference_db(&output, &usual);
        assert!(difference < -140.0, "{difference} dB with {size} samples");
    }
}

/// A gain that moves in steps adds a buzz to the sound, the "zipper noise". With
/// one sample per buffer, every sample gets its own settings, which is as smooth as
/// it gets.
#[test]
fn a_moving_knob_does_not_buzz() {
    type Turn = fn(&EqParams);
    let knobs: [(&str, Turn); 4] = [
        ("gain", |params| automate(&params.bands[0].gain, 12.0)),
        ("frequency", |params| {
            automate(&params.bands[0].frequency, 2_000.0);
        }),
        ("Q", |params| automate(&params.bands[0].q, 4.0)),
        ("output gain", |params| automate(&params.output_gain, 12.0)),
    ];
    for (name, turn) in knobs {
        let buzz = |size| {
            let params = unused();
            let gain = if name == "gain" { 0.0 } else { 12.0 };
            band(&params, 0, ShapeChoice::Bell, 1_000.0, gain, 1.0);
            let sound = sine(1_000.0, -12.0, 10_240);
            let [output, _] = play(&mut engine(&params), &params, &sound, size, |n| {
                if n == 4_096 {
                    turn(&params);
                }
            });
            above_db(&output[2_048..], 2_600.0)
        };
        let (usual, smoothest) = (buzz(512), buzz(1));
        println!("buzz while the {name} moves: {usual:.0} dB, at best {smoothest:.0} dB");
        // No sudden change is completely silent. The rest is up to the smoothing.
        assert!(usual < smoothest + 1.0 && usual < -65.0);
    }
}

/// A plugin before this one may crash or misbehave. Once it is back to normal, we
/// have to be too, and nothing worse than its mistake may come out in the meantime.
#[test]
fn broken_input_does_no_lasting_harm() {
    let settings: [fn(&EqParams); 3] = [
        |_| {},
        |params| set(&params.phase, Phase::Linear),
        |params| set(&params.auto_gain, true),
    ];
    for (number, setting) in settings.into_iter().enumerate() {
        let params = busy();
        setting(&params);
        let good = noise(3 * 48_000);
        let expected = play_new(&params, &good);
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, f32::MAX] {
            let mut broken = good.clone();
            broken[0][100] = bad;
            let output = play_new(&params, &broken);
            assert!(output.iter().flatten().all(|x| x.abs() < 100.0));
            let end = |sound: &Sound| [0, 1].map(|side| sound[side][2 * 48_000..].to_vec());
            let difference = difference_db(&end(&output), &end(&expected));
            println!("after {bad} with setting {number}: {difference:.0} dB");
            assert!(difference < -80.0, "{difference} dB");
        }
    }
}

/// A gain that follows the sound has to change its shape a little, but it must not do
/// that within single waves. That would sound like a cheap distortion pedal.
#[test]
fn dynamic_bands_stay_clean() {
    for (frequency, most) in [(100.0, -70.0), (1_000.0, -80.0), (8_000.0, -80.0)] {
        let params = unused();
        band(&params, 0, ShapeChoice::Bell, frequency as f32, 0.0, 1.0);
        let dynamics = &params.bands[0].dynamics;
        set(&dynamics.range, -12.0);
        // Automatic thresholds would still move a little.
        set(&dynamics.auto_thresholds, false);
        set(&dynamics.min_threshold, -24.0);
        set(&dynamics.max_threshold, 0.0);
        let sound = sine(frequency, -12.0, 3 * LENGTH);
        let [output, _] = play_new(&params, &sound);
        // Right next to the tone is only its level, which may move slowly.
        let rest = rest_db(&output, &[whole(frequency)], 5.0) + 12.0;
        println!("distortion of a dynamic band at {frequency} Hz: {rest:.0} dB");
        assert!(rest < most, "{rest} dB");
    }
}

/// Moves all kinds of knobs at random, as wildly as only an automation can.
#[test]
fn wild_automation_never_blows_up() {
    use ShapeChoice::*;
    let shapes = [
        Bell, LowShelf, LowCut, HighShelf, HighCut, Notch, BandPass, TiltShelf,
    ];
    let mut state = 7u32;
    let mut random = move || {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        f64::from(state >> 8) / f64::from(1 << 24)
    };
    let params = busy();
    let mut engine = engine(&params);
    let sound = noise(20 * 48_000);
    let last = sound[0].len() - 2 * 48_000;
    let output = play(&mut engine, &params, &sound, 256, |n| {
        if n == last {
            for band in &params.bands {
                automate(&band.frequency, 1_000.0);
                automate(&band.q, 1.0);
                automate(&band.gain, 3.0);
            }
        }
        if n >= last {
            return;
        }
        let band = &params.bands[(random() * 5.0) as usize];
        match (random() * 6.0) as usize {
            0 => automate(&band.shape, shapes[(random() * 8.0) as usize]),
            1 => automate(&band.gain, (random() * 60.0 - 30.0) as f32),
            2 => automate(&band.q, 0.025 * 1_600f64.powf(random()) as f32),
            3 => automate(&band.on, random() < 0.7),
            _ => automate(&band.frequency, 10.0 * 2_000f64.powf(random()) as f32),
        }
    });
    // Five bands can boost by 30 dB each, and narrow ones ring for long.
    let level = |sound: &Sound| {
        let loudest = sound.iter().flatten().copied().map(f32::abs);
        20.0 * loudest.max_by(f32::total_cmp).unwrap().log10()
    };
    println!("wild automation: peaks at {:.0} dB", level(&output));
    assert!(level(&output) < 90.0);
    // In the end, nothing is left of all that.
    let calm = play_new(&params, &sound);
    let end = |sound: &Sound| [0, 1].map(|side| sound[side][last + 48_000..].to_vec());
    let difference = difference_db(&end(&output), &end(&calm));
    println!("after wild automation: {difference:.0} dB");
    assert!(difference < -130.0, "{difference} dB");
}
