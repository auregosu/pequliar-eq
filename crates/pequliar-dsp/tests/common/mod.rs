// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Shared by several tests. Not all of them need everything.
#![allow(dead_code)]

use std::f64::consts::TAU;

use pequliar_dsp::{Band, BandSettings, BandState, EqState, FilterSettings};

/// A band that works from the first sample on, instead of fading in.
pub fn band(sample_rate: f64, settings: BandSettings) -> Band {
    let mut band = Band::new(sample_rate);
    band.set(Some(settings));
    band.reset();
    band
}

/// What an EQ with these bands does, without dynamics.
pub fn state(bands: &[BandSettings]) -> EqState {
    let still = |settings: &BandSettings| BandState {
        settings: *settings,
        dynamics: None,
        dynamic_gain_db: 0.0,
    };
    EqState {
        bands: bands.iter().map(still).collect(),
        has_auto_gain: true,
        ..EqState::default()
    }
}

/// Measures a filter's gain at each frequency, in dB, from its actual output.
///
/// It records the filter's response to an impulse, then correlates that
/// recording with a sine and cosine at each frequency. That is one bin of a
/// discrete Fourier transform.
pub fn measure_db(settings: &FilterSettings, sample_rate: f64, frequencies: &[f64]) -> Vec<f64> {
    let mut band = band(sample_rate, (*settings).into());
    let mut response = vec![[0.0; 2]; 1 << 16];
    response[0] = [1.0; 2];
    band.process(&mut response);

    frequencies
        .iter()
        .map(|frequency| {
            let step = TAU * frequency / sample_rate;
            let (mut re, mut im) = (0.0, 0.0);
            for (n, [sample, _]) in response.iter().enumerate() {
                let (sin, cos) = (step * n as f64).sin_cos();
                re += sample * cos;
                im -= sample * sin;
            }
            20.0 * re.hypot(im).log10()
        })
        .collect()
}
