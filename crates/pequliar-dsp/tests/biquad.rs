// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Does a biquad compute its formula?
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
    // The right channel is upside down, to see that both work.
    let mut frames = vec![[0.0; 2]; expected.len()];
    frames[0] = [1.0, -1.0];
    filter.process(&coefficients, &mut frames);

    for (n, ([left, right], e)) in frames.iter().zip(expected).enumerate() {
        assert!(
            (left - e).abs() < 1e-12 && *right == -left,
            "sample {n}: expected {e}, got {left} and {right}\nfull output: {frames:?}"
        );
    }
}

#[test]
fn identity_leaves_the_signal_alone() {
    assert_impulse_response(Coefficients::IDENTITY, &[1.0, 0.0, 0.0, 0.0]);
}

#[test]
fn b0_scales_the_input() {
    assert_impulse_response(Coefficients { b0: 0.5, ..SILENT }, &[0.5, 0.0, 0.0, 0.0]);
}

#[test]
fn b1_and_b2_use_the_previous_two_inputs() {
    let coefficients = Coefficients {
        b1: 0.5,
        b2: 0.25,
        ..SILENT
    };
    assert_impulse_response(coefficients, &[0.0, 0.5, 0.25, 0.0]);
}

#[test]
fn a1_and_a2_subtract_the_previous_two_outputs() {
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
fn all_five_coefficients_work_together() {
    let coefficients = Coefficients {
        b0: 1.0,
        b1: 0.5,
        b2: 0.25,
        a1: -0.5,
        a2: 0.25,
    };
    assert_impulse_response(coefficients, &[1.0, 1.0, 0.5, 0.0, -0.125]);
}

/// Without the input terms, a biquad only multiplies. So the output shows the way
/// that `b0` takes.
#[test]
fn gliding_goes_evenly_to_the_new_coefficients() {
    let from = Coefficients { b0: 1.0, ..SILENT };
    let to = Coefficients { b0: 3.0, ..SILENT };
    let mut frames = [[1.0; 2]; 4];
    Biquad::default().glide(&from, &to, &mut frames);
    assert_eq!(frames.map(|[left, _]| left), [1.5, 2.0, 2.5, 3.0]);
}
