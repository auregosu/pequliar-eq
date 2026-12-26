// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Cuts, notches and band passes that are stronger or weaker than usual.
//!
//! These shapes have no gain that could be scaled, but they have a slope. A low cut with
//! 24 dB per octave gets 12 at half its strength. So in dB, its curve is about half as
//! far from zero, just as that of a bell with half the gain.
//!
//! A Butterworth filter gets 6 dB per octave from every pole. The formula for the angles
//! of the poles also works for numbers in between, such as 2.5 poles. The last zero is
//! then on its way from a pole, which it cancels out, to its usual place. That is how a
//! slope of 15 dB per octave comes about: it is 18 near the corner, and 12 farther away.
//!
//! We don't know of anyone who has described this before. `tests/shapes.rs` checks how
//! close it comes to the exact curve.

use std::f64::consts::PI;

use realfft::num_complex::Complex;

use super::{
    MAX_SECTIONS,
    analog::{Section, Sections, from_root, mirrored, to_band},
};

/// Two of the poles of a low cut, and the zeros that belong to them. All frequencies are
/// relative to the corner.
struct Pair {
    /// The Q of the poles, which have a frequency of 1. It is 0.5 if both poles are real,
    /// so that zeros at 1 can cancel them out.
    q: f64,
    /// The frequencies of the zeros. They end up at 0.
    zeros: [f64; 2],
    /// How much of its work this pair does, from 0 to 1.
    amount: f64,
}

/// The poles of a filter with `scale` times the usual `order`.
///
/// The number of pairs doesn't depend on the scale, so that it can move without any
/// clicks. The pairs that aren't needed do nothing.
fn pairs(order: usize, scale: f64, most: usize) -> impl Iterator<Item = Pair> {
    let count = order.min(most);
    let order = (order as f64 * scale).min(2.0 * count as f64);
    (0..count).map(move |index| {
        let first = 2.0 * index as f64;
        // How much is there of each of the two poles?
        let amounts = [first, first + 1.0].map(|before| (order - before).clamp(0.0, 1.0));
        let angle = PI * (order - 1.0 - first).max(0.0) / (2.0 * order);
        Pair {
            q: 0.5 / angle.cos(),
            // This keeps the slope about right for the first four octaves.
            zeros: amounts.map(|amount| (1.0 - amount).powi(2)),
            amount: (amounts[0] + amounts[1]) / 2.0,
        }
    })
}

pub(super) fn low_cut(order: usize, scale: f64, q: f64) -> Sections {
    // As without a scale, a single pole can't have a Q.
    let part_of_q = if order == 1 {
        1.0
    } else {
        q.powf(2.0 / order as f64)
    };
    pairs(order, scale, MAX_SECTIONS)
        .map(|pair| {
            let q = pair.q * part_of_q.powf(pair.amount);
            let [one, other] = pair.zeros;
            Section::new([one * other, one + other, 1.0], [1.0, 1.0 / q, 1.0])
        })
        .collect()
}

pub(super) fn high_cut(order: usize, scale: f64, q: f64) -> Sections {
    mirrored(low_cut(order, scale, q))
}

/// A low cut after the low-pass to band-pass transformation, so that the center takes the
/// place of 0 Hz.
pub(super) fn notch(order: usize, scale: f64, q: f64) -> Sections {
    // The transformation doubles the number of poles.
    pairs(order, scale, MAX_SECTIONS / 2)
        .flat_map(|pair| {
            let [low, high] = poles_in_band(&pair, q);
            let [one, other] = pair.zeros;
            [
                Section::new([1.0, one / q, 1.0], low),
                Section::new([1.0, other / q, 1.0], high),
            ]
        })
        .collect()
}

/// The number of pairs in a scaled notch whose poles aren't real any more. In a wide
/// notch, the poles are grouped in another way from then on.
pub(super) fn complex_pairs(order: usize, scale: f64) -> usize {
    ((order as f64 * scale + 1.0) / 2.0).ceil() as usize - 1
}

/// The same with a high cut.
pub(super) fn band_pass(order: usize, scale: f64, q: f64) -> Sections {
    let pairs = pairs(order, scale, MAX_SECTIONS / 2);
    if q >= 0.5 {
        return pairs
            .flat_map(|pair| {
                let [low, high] = poles_in_band(&pair, q);
                let [one, other] = pair.zeros;
                [
                    Section::new([one, 1.0 / q, one], low),
                    Section::new([other, 1.0 / q, other], high),
                ]
            })
            .collect();
    }
    // A wide band pass is a separate low cut and high cut. So every zero of the kind above
    // is split into its lower and its higher half, which are the factors of
    // `zero + s / q + zero * s * s`.
    let half = 0.5 / q;
    pairs
        .flat_map(|pair| {
            let halves = pair.zeros.map(|zero| {
                let high = half + (half * half - zero * zero).sqrt();
                ([zero / high, 1.0], [high, zero])
            });
            let [(low0, high0), (low1, high1)] = halves;
            let [low, high] = if pair.q == 0.5 {
                let high = half + (half * half - 1.0).sqrt();
                [1.0 / high, high].map(|pole| product([pole, 1.0], [pole, 1.0]))
            } else {
                poles_in_band(&pair, q)
            };
            [
                Section::new(product(low0, low1), low),
                Section::new(product(high0, high1), high),
            ]
        })
        .collect()
}

/// What the low-pass to band-pass transformation makes of a pair of poles, lower ones
/// first.
fn poles_in_band(pair: &Pair, q: f64) -> [[f64; 3]; 2] {
    if pair.q == 0.5 {
        return [[1.0, 1.0 / q, 1.0]; 2];
    }
    let half = 0.5 / pair.q;
    let pole = Complex::new(-half, (1.0 - half * half).sqrt());
    to_band(pole, q).map(from_root)
}

/// Multiplies `a[0] + a[1]·s` by `b[0] + b[1]·s`.
fn product(a: [f64; 2], b: [f64; 2]) -> [f64; 3] {
    [a[0] * b[0], a[0] * b[1] + a[1] * b[0], a[1] * b[1]]
}
