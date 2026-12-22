use std::f64::consts::{PI, TAU};

use pequliar_dsp::{Biquad, Coefficients};

/// Measures a filter's gain at each frequency, in dB, from its actual output.
///
/// It records the filter's response to an impulse, then correlates that
/// recording with a sine and cosine at each frequency. That is one bin of a
/// discrete Fourier transform.
pub fn measure_db(coefficients: &Coefficients, sample_rate: f64, frequencies: &[f64]) -> Vec<f64> {
    let mut filter = Biquad::default();
    let response: Vec<f64> = (0..1 << 17)
        .map(|n| filter.process(coefficients, if n == 0 { 1.0 } else { 0.0 }))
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

/// The curve a bell should have, in dB, worked out without any filter code.
///
/// This is the analog bell `(s² + s·A/Q + 1) / (s² + s/(A·Q) + 1)`, read at the
/// frequency that the bilinear transform maps `frequency` to.
pub fn expected_db(sample_rate: f64, center: f64, gain_db: f64, q: f64, frequency: f64) -> f64 {
    let a = 10f64.powf(gain_db / 40.0);
    let s = (PI * frequency / sample_rate).tan() / (PI * center / sample_rate).tan();
    let real = 1.0 - s * s;
    20.0 * (real.hypot(s * a / q) / real.hypot(s / (a * q))).log10()
}
