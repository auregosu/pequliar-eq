//! Part A: does the filter compute the difference equation?
//!
//! Each test sends in a single 1.0 followed by zeros (an "impulse") and checks
//! what comes out.

use pequliar_dsp::{Biquad, Coefficients};

const SILENT: Coefficients = Coefficients {
    b0: 0.0,
    b1: 0.0,
    b2: 0.0,
    a1: 0.0,
    a2: 0.0,
};

#[track_caller]
fn assert_impulse_response(coefficients: Coefficients, expected: &[f64]) {
    let mut filter = Biquad::default();
    let actual: Vec<f64> = (0..expected.len())
        .map(|n| filter.process(&coefficients, if n == 0 { 1.0 } else { 0.0 }))
        .collect();

    for (n, (a, e)) in actual.iter().zip(expected).enumerate() {
        assert!(
            (a - e).abs() < 1e-12,
            "sample {n}: expected {e}, got {a}\nfull output: {actual:?}"
        );
    }
}

#[test]
fn a1_identity_leaves_the_signal_alone() {
    assert_impulse_response(Coefficients::IDENTITY, &[1.0, 0.0, 0.0, 0.0]);
}

#[test]
fn a2_b0_scales_the_input() {
    assert_impulse_response(Coefficients { b0: 0.5, ..SILENT }, &[0.5, 0.0, 0.0, 0.0]);
}

#[test]
fn a3_b1_and_b2_use_the_previous_two_inputs() {
    let coefficients = Coefficients {
        b1: 0.5,
        b2: 0.25,
        ..SILENT
    };
    assert_impulse_response(coefficients, &[0.0, 0.5, 0.25, 0.0]);
}

#[test]
fn a4_a1_and_a2_subtract_the_previous_two_outputs() {
    let one_back = Coefficients {
        b0: 1.0,
        a1: -0.5,
        ..SILENT
    };
    assert_impulse_response(one_back, &[1.0, 0.5, 0.25, 0.125]);

    let two_back = Coefficients {
        b0: 1.0,
        a2: 0.5,
        ..SILENT
    };
    assert_impulse_response(two_back, &[1.0, 0.0, -0.5, 0.0, 0.25]);
}

#[test]
fn a5_all_five_coefficients_work_together() {
    let coefficients = Coefficients {
        b0: 1.0,
        b1: 0.5,
        b2: 0.25,
        a1: -0.5,
        a2: 0.25,
    };
    assert_impulse_response(coefficients, &[1.0, 1.0, 0.5, 0.0, -0.125]);
}

#[test]
fn a6_reset_forgets_the_past() {
    let coefficients = Coefficients {
        b1: 1.0,
        b2: 1.0,
        a1: -0.9,
        ..SILENT
    };
    let mut filter = Biquad::default();
    filter.process(&coefficients, 1.0);
    let ringing = filter.process(&coefficients, 0.0);
    assert!(ringing != 0.0, "the filter should still be ringing here");

    filter.reset();
    assert_eq!(filter.process(&coefficients, 0.0), 0.0);
}
