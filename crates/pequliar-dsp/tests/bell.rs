//! Part B: does the bell have the right shape? These need part A to work first.

mod common;

use common::{expected_db, measure_db};
use pequliar_dsp::Coefficients;

const SAMPLE_RATES: [f64; 3] = [44_100.0, 48_000.0, 96_000.0];
const FREQUENCIES: [f64; 10] = [
    20.0, 50.0, 100.0, 250.0, 500.0, 1_000.0, 2_500.0, 5_000.0, 10_000.0, 20_000.0,
];

#[test]
fn b1_zero_gain_changes_nothing() {
    let bell = Coefficients::bell(48_000.0, 1_000.0, 0.0, 1.0);
    for (frequency, db) in FREQUENCIES
        .iter()
        .zip(measure_db(&bell, 48_000.0, &FREQUENCIES))
    {
        assert!(db.abs() < 0.001, "{frequency} Hz moved by {db:.3} dB");
    }
}

#[test]
fn b2_the_peak_has_the_requested_gain() {
    for gain_db in [-24.0, -6.0, 6.0, 24.0] {
        for center in [100.0, 1_000.0, 10_000.0] {
            let bell = Coefficients::bell(48_000.0, center, gain_db, 1.0);
            let peak = measure_db(&bell, 48_000.0, &[center])[0];
            assert!(
                (peak - gain_db).abs() < 0.01,
                "at {center} Hz: asked for {gain_db} dB, measured {peak:.3} dB"
            );
        }
    }
}

#[test]
fn b3_the_whole_curve_matches() {
    for sample_rate in SAMPLE_RATES {
        for (center, gain_db, q) in [
            (60.0, 9.0, 0.7),
            (1_000.0, 6.0, 1.0),
            (1_000.0, -12.0, 8.0),
            (12_000.0, 6.0, 2.0),
        ] {
            let bell = Coefficients::bell(sample_rate, center, gain_db, q);
            let measured = measure_db(&bell, sample_rate, &FREQUENCIES);
            for (frequency, db) in FREQUENCIES.iter().zip(measured) {
                let expected = expected_db(sample_rate, center, gain_db, q, *frequency);
                assert!(
                    (db - expected).abs() < 0.01,
                    "bell at {center} Hz, {gain_db} dB, Q {q}, sample rate {sample_rate}: \
                     at {frequency} Hz expected {expected:.3} dB, measured {db:.3} dB"
                );
            }
        }
    }
}
