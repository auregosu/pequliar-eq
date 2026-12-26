// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The analog filters ("prototypes") that the digital ones imitate.
//!
//! Every shape comes from a Butterworth low pass, which has the flattest possible
//! response and falls by 6 dB per octave for every pole:
//!
//! - Swapping the frequency `s` for `1/s` turns a high cut into a low cut.
//! - Adding zeros, and moving them away from the poles, gives a shelf.
//! - Swapping `s` for `q·(s + 1/s)`, the low-pass to band-pass transformation, turns a
//!   shelf into a bell, a high cut into a band pass and a low cut into a notch.
//!
//! The shelves and bells are those of Sophocles J. Orfanidis, "High-Order Digital
//! Parametric Equalizer Design", J. Audio Eng. Soc. 53 (2005). We only use the analog
//! part of that, and turn the filters into digital ones in another way: see `matched.rs`.
//!
//! Frequencies here are relative to the centre of the filter, which is at 1.

use std::f64::consts::PI;

use arrayvec::ArrayVec;
use realfft::num_complex::Complex;

use super::MAX_SECTIONS;

/// Parts of a filter that run one after another.
pub(super) type Sections = ArrayVec<Section, MAX_SECTIONS>;

/// `(num[0] + num[1]·s + num[2]·s²) / (den[0] + den[1]·s + den[2]·s²)`
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Section {
    pub num: [f64; 3],
    pub den: [f64; 3],
}

impl Section {
    pub fn new(num: [f64; 3], den: [f64; 3]) -> Self {
        Self { num, den }
    }

    pub fn is_first_order(&self) -> bool {
        self.den[2] == 0.0
    }

    /// The square of the gain at a frequency.
    pub fn squared_gain(&self, frequency: f64) -> f64 {
        let square = |[c0, c1, c2]: [f64; 3]| {
            (c0 - c2 * frequency * frequency).powi(2) + (c1 * frequency).powi(2)
        };
        square(self.num) / square(self.den)
    }

    /// Mirrors the curve left to right, by swapping `s` for `1/s`.
    pub fn mirrored(self) -> Self {
        let mirror = |[c0, c1, c2]: [f64; 3]| {
            if self.is_first_order() {
                [c1, c0, 0.0]
            } else {
                [c2, c1, c0]
            }
        };
        Self::new(mirror(self.num), mirror(self.den))
    }

    /// Moves the curve from the centre to another frequency.
    fn moved_to(self, frequency: f64) -> Self {
        let shift = |[c0, c1, c2]: [f64; 3]| [c0, c1 / frequency, c2 / frequency.powi(2)];
        Self::new(shift(self.num), shift(self.den))
    }
}

/// A high cut that falls by 6 dB per octave for each `order` (1 or even).
pub(super) fn high_cut(order: usize, q: f64) -> Sections {
    if order == 1 {
        return Sections::from_iter([Section::new([1.0, 0.0, 0.0], [1.0, 1.0, 0.0])]);
    }
    butterworth_qs(order, q)
        .map(|q| Section::new([1.0, 0.0, 0.0], [1.0, 1.0 / q, 1.0]))
        .collect()
}

pub(super) fn low_cut(order: usize, q: f64) -> Sections {
    mirrored(high_cut(order, q))
}

/// A low shelf. The gain is half of `gain` (in dB) at the centre.
pub(super) fn low_shelf(order: usize, gain: f64, q: f64) -> Sections {
    // The poles move down and the zeros up by this factor, or the other way round for a
    // cut.
    let a = gain.powf(0.5 / order as f64);
    if order == 1 {
        return Sections::from_iter([Section::new([a, 1.0, 0.0], [1.0 / a, 1.0, 0.0])]);
    }
    butterworth_qs(order, q)
        .map(|q| Section::new([a * a, a / q, 1.0], [1.0 / (a * a), 1.0 / (a * q), 1.0]))
        .collect()
}

pub(super) fn high_shelf(order: usize, gain: f64, q: f64) -> Sections {
    mirrored(low_shelf(order, gain, q))
}

/// A straight slope between two frequencies, made of many gentle shelves that are evenly
/// spread between them.
///
/// Julius O. Smith and Harrison F. Smith describe such filters in "Closed Form Fractional
/// Integration and Differentiation via Real Exponentially Spaced Pole-Zero Pairs":
/// <https://arxiv.org/abs/1606.06154>
pub(super) fn flat_tilt(gain: f64, (low, high): (f64, f64), highest: f64) -> Sections {
    let count = MAX_SECTIONS as f64;
    (0..MAX_SECTIONS)
        .flat_map(|index| {
            let position = (index as f64 + 0.5) / count;
            let frequency = low * (high / low).powf(position);
            let shelf = high_shelf(1, gain.powf(1.0 / count), 1.0);
            shelf
                .into_iter()
                .map(move |section| section.moved_to(frequency.min(highest)))
        })
        .collect()
}

/// A bell. Higher orders have a flatter top and steeper sides.
pub(super) fn bell(order: usize, gain: f64, q: f64) -> Sections {
    let a = gain.powf(0.5 / order as f64);
    let mut sections = Sections::new();
    if order % 2 == 1 {
        sections.push(Section::new([1.0, a / q, 1.0], [1.0, 1.0 / (a * q), 1.0]));
    }
    for pole in butterworth_poles(order) {
        let zeros = to_band(pole * a, q);
        let poles = to_band(pole / a, q);
        for (zero, pole) in zeros.into_iter().zip(poles) {
            sections.push(Section::new(from_root(zero), from_root(pole)));
        }
    }
    sections
}

pub(super) fn band_pass(order: usize, q: f64) -> Sections {
    let mut sections = Sections::new();
    if order % 2 == 1 {
        if q < 0.5 {
            // A wide band pass is a separate low cut and high cut.
            let half = 0.5 / q;
            let high = half + (half * half - 1.0).sqrt();
            sections.push(Section::new([0.0, 1.0, 0.0], [1.0 / high, 1.0, 0.0]));
            sections.push(Section::new([1.0 / q, 0.0, 0.0], [high, 1.0, 0.0]));
        } else {
            sections.push(Section::new([0.0, 1.0 / q, 0.0], [1.0, 1.0 / q, 1.0]));
        }
    }
    for pole in butterworth_poles(order) {
        let [low, high] = to_band(pole, q);
        let size = high.norm_sqr();
        sections.push(Section::new([0.0, 0.0, 1.0 / (q * size)], from_root(low)));
        sections.push(Section::new([size / q, 0.0, 0.0], from_root(high)));
    }
    sections
}

pub(super) fn notch(order: usize, q: f64) -> Sections {
    let zeros = [1.0, 0.0, 1.0];
    let mut sections = Sections::new();
    if order % 2 == 1 {
        sections.push(Section::new(zeros, [1.0, 1.0 / q, 1.0]));
    }
    for pole in butterworth_poles(order) {
        for root in to_band(pole, q) {
            sections.push(Section::new(zeros, from_root(root)));
        }
    }
    sections
}

pub(super) fn mirrored(sections: Sections) -> Sections {
    sections.into_iter().map(Section::mirrored).collect()
}

/// The Q of each second-order part of a Butterworth filter of even `order`.
///
/// `q` makes the corner sharper or softer. It is shared between the parts, so that the
/// total change at the corner is `q` at every order.
fn butterworth_qs(order: usize, q: f64) -> impl Iterator<Item = f64> {
    let part_of_q = q.powf(2.0 / order as f64);
    butterworth_poles(order).map(move |pole| part_of_q / (-2.0 * pole.re))
}

/// The upper half of the poles of a Butterworth filter, which are evenly spread over a
/// half circle. An odd `order` also has one at -1, which is not included.
fn butterworth_poles(order: usize) -> impl Iterator<Item = Complex<f64>> {
    (0..order / 2).map(move |k| {
        let angle = PI * (2 * k + order + 1) as f64 / (2 * order) as f64;
        Complex::from_polar(1.0, angle)
    })
}

/// The low-pass to band-pass transformation of a pole or zero: solves
/// `q·(s + 1/s) = root`. The two answers lie on either side of the centre, lower one
/// first.
pub(super) fn to_band(root: Complex<f64>, q: f64) -> [Complex<f64>; 2] {
    let half = root / (2.0 * q);
    let offset = (half * half - 1.0).sqrt();
    // They multiply to exactly 1, so the smaller one is safest to get from the larger,
    // which has lost no precision.
    let (one, other) = (half + offset, half - offset);
    let high = if one.norm_sqr() > other.norm_sqr() {
        one
    } else {
        other
    };
    [high.inv(), high]
}

/// The quadratic with roots at `root` and at its mirror image below the axis.
pub(super) fn from_root(root: Complex<f64>) -> [f64; 3] {
    [root.norm_sqr(), -2.0 * root.re, 1.0]
}
