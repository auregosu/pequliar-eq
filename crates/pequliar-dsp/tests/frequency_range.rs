// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Do filters know which frequencies they change, and can everything else be left
//! out?

mod common;

use common::measure_db;
use pequliar_dsp::{FilterSettings, FrequencyRange, Shape, Slope};

const SAMPLE_RATE: f64 = 48_000.0;

fn settings(shape: Shape, slope: Slope, q: f64) -> FilterSettings {
    FilterSettings {
        shape,
        slope,
        frequency: 1_000.0,
        gain_db: 12.0,
        q,
        scale: 1.0,
    }
}

#[test]
fn a_range_ends_where_the_filter_has_half_its_effect() {
    for q in [0.5, 1.0, 4.0, 20.0] {
        for (shape, slope, expected) in [
            (Shape::Bell, Slope::Db12, 6.0),
            (Shape::Bell, Slope::Db48, 6.0),
            (Shape::Notch, Slope::Db12, -3.01),
            (Shape::BandPass, Slope::Db24, -3.01),
        ] {
            let filter = settings(shape, slope, q);
            let FrequencyRange { low, high } = filter.range();
            assert!(low < 1_000.0 && 1_000.0 < high);
            for gain in measure_db(&filter, SAMPLE_RATE, &[low, high]) {
                assert!(
                    (gain - expected).abs() < 0.3,
                    "{shape:?} {slope:?} with Q {q}: {gain} dB instead of {expected}"
                );
            }
        }
    }
}

#[test]
fn shelves_and_cuts_change_everything_on_one_side() {
    let range = |shape| settings(shape, Slope::Db12, 1.0).range();
    for shape in [Shape::LowShelf, Shape::LowCut] {
        assert_eq!(range(shape).low, 0.0);
        assert!(range(shape).high > 1_000.0);
    }
    for shape in [Shape::HighShelf, Shape::HighCut] {
        assert!(range(shape).low < 1_000.0);
        assert_eq!(range(shape).high, f64::INFINITY);
    }
}

#[test]
fn only_the_range_gets_through() {
    for center in [40.0, 100.0, 1_000.0, 5_000.0, 12_000.0] {
        let range = FrequencyRange::around(center, 1.0);
        let filter = range.filter(SAMPLE_RATE, Slope::Db96).unwrap();
        let gains = measure_db(
            &filter,
            SAMPLE_RATE,
            &[range.low / 2.0, range.low, center, range.high],
        );
        assert!(gains[0] < -60.0, "{center} Hz: {gains:?}");
        assert!((gains[1] + 3.0).abs() < 1.0, "{center} Hz: {gains:?}");
        assert!(gains[2].abs() < 1.0, "{center} Hz: {gains:?}");
        assert!((gains[3] + 3.0).abs() < 1.0, "{center} Hz: {gains:?}");
        if range.high * 2.0 < SAMPLE_RATE / 2.0 {
            let above = measure_db(&filter, SAMPLE_RATE, &[range.high * 2.0])[0];
            assert!(above < -60.0, "{center} Hz: {above} dB above the range");
        }
    }
}

#[test]
fn narrow_and_wide_ranges_work_too() {
    for center in [40.0, 1_000.0, 10_000.0] {
        for octaves in [0.25, 0.5, 4.0, 6.0] {
            let range = FrequencyRange::around(center, octaves);
            if range.low < 15.0 || range.high > 18_000.0 {
                continue;
            }
            let filter = range.filter(SAMPLE_RATE, Slope::Db96).unwrap();
            let inside = measure_db(&filter, SAMPLE_RATE, &[range.low, center, range.high]);
            let case = format!("{octaves} octaves around {center} Hz: {inside:?}");
            assert!((inside[0] + 3.0).abs() < 1.0, "{case}");
            assert!(inside[1].abs() < 1.0, "{case}");
            assert!((inside[2] + 3.0).abs() < 1.0, "{case}");
            let below = measure_db(&filter, SAMPLE_RATE, &[range.low / 2.0])[0];
            assert!(below < -45.0, "{case}, {below} dB below the range");
        }
    }
}

#[test]
fn an_open_end_stays_open() {
    let low = FrequencyRange {
        low: 0.0,
        high: 500.0,
    };
    let gains = measure_db(
        &low.filter(SAMPLE_RATE, Slope::Db96).unwrap(),
        SAMPLE_RATE,
        &[20.0, 1_000.0],
    );
    assert!(gains[0].abs() < 0.1 && gains[1] < -90.0, "{gains:?}");

    let high = FrequencyRange {
        low: 5_000.0,
        high: f64::INFINITY,
    };
    let gains = measure_db(
        &high.filter(SAMPLE_RATE, Slope::Db96).unwrap(),
        SAMPLE_RATE,
        &[2_500.0, 20_000.0],
    );
    assert!(gains[0] < -90.0 && gains[1].abs() < 0.1, "{gains:?}");

    let all = FrequencyRange {
        low: 0.0,
        high: f64::INFINITY,
    };
    assert_eq!(all.filter(SAMPLE_RATE, Slope::Db96), None);
}

#[test]
fn stretching_keeps_the_center_and_open_ends() {
    let range = FrequencyRange::around(1_000.0, 1.0).stretched(1_000.0, 2.0);
    assert!((range.low - 500.0).abs() < 1e-6, "{range:?}");
    assert!((range.high - 2_000.0).abs() < 1e-6, "{range:?}");

    let shelf = settings(Shape::LowShelf, Slope::Db12, 1.0).range();
    let stretched = shelf.stretched(1_000.0, 2.0);
    assert_eq!(stretched.low, 0.0);
    assert!(stretched.high > shelf.high);
    let everything = settings(Shape::TiltShelf, Slope::Db12, 1.0).range();
    assert_eq!(everything.stretched(1_000.0, 2.0), everything);
}
