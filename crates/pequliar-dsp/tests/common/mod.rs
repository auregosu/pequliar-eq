// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! Shared by several tests.

use std::f64::consts::TAU;

use pequliar_dsp::{Band, FilterSettings, Placement};

/// Measures a filter's gain at each frequency, in dB, from its actual output.
///
/// It records the filter's response to an impulse, then correlates that
/// recording with a sine and cosine at each frequency. That is one bin of a
/// discrete Fourier transform.
pub fn measure_db(settings: &FilterSettings, sample_rate: f64, frequencies: &[f64]) -> Vec<f64> {
    let mut band = Band::default();
    band.set_filter(settings.design(sample_rate), Placement::Stereo, false);
    let response: Vec<f64> = (0..1 << 16)
        .map(|n| band.process([if n == 0 { 1.0 } else { 0.0 }; 2])[0])
        .collect();

    frequencies
        .iter()
        .map(|frequency| {
            let step = TAU * frequency / sample_rate;
            let (mut re, mut im) = (0.0, 0.0);
            for (n, sample) in response.iter().enumerate() {
                let (sin, cos) = (step * n as f64).sin_cos();
                re += sample * cos;
                im -= sample * sin;
            }
            20.0 * re.hypot(im).log10()
        })
        .collect()
}
