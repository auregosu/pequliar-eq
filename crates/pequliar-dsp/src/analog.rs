// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! The analog filters that the digital ones imitate.
//!
//! Every shape comes from a Butterworth filter: the kind with the flattest
//! possible response, which can be made as steep as you like by raising its
//! order. Moving its poles and zeros in and out gives a shelf, and swapping the
//! frequency `s` for `q·(s + 1/s)` folds a shelf into a bell, or a high cut
//! into a band pass.
//!
//! Frequencies here are relative to the centre of the filter, which is at 1.

use std::f64::consts::PI;

/// `(num[0] + num[1]·s + num[2]·s²) / (den[0] + den[1]·s + den[2]·s²)`
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Section {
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

    /// Mirrors the curve left to right, by swapping `s` for `1/s`.
    pub fn mirrored(self) -> Self {
        let flip = |[c0, c1, c2]: [f64; 3]| {
            if self.is_first_order() {
                [c1, c0, 0.0]
            } else {
                [c2, c1, c0]
            }
        };
        Self::new(flip(self.num), flip(self.den))
    }
}

/// The Q of each second-order part of a Butterworth filter of even `order`.
///
/// `q` makes the corner sharper or softer. It is shared between the parts, so
/// that the total change at the corner is `q` at every order.
fn butterworth_qs(order: usize, q: f64) -> impl Iterator<Item = f64> {
    let share = q.powf(2.0 / order as f64);
    butterworth_poles(order).map(move |pole| share / (-2.0 * pole.re))
}

/// The upper half of the poles of a Butterworth filter. An odd `order` also has
/// one at -1, which is not included.
fn butterworth_poles(order: usize) -> impl Iterator<Item = Complex> {
    (0..order / 2).map(move |k| {
        let angle = PI * (2 * k + order + 1) as f64 / (2 * order) as f64;
        Complex::new(angle.cos(), angle.sin())
    })
}

/// A high cut that falls by 6 dB per octave for each `order` (1 or even).
pub(crate) fn high_cut(order: usize, q: f64, mut add: impl FnMut(Section)) {
    if order == 1 {
        add(Section::new([1.0, 0.0, 0.0], [1.0, 1.0, 0.0]));
    }
    for section_q in butterworth_qs(order, q) {
        add(Section::new([1.0, 0.0, 0.0], [1.0, 1.0 / section_q, 1.0]));
    }
}

pub(crate) fn low_cut(order: usize, q: f64, mut add: impl FnMut(Section)) {
    high_cut(order, q, |section| add(section.mirrored()));
}

/// A low shelf. The gain is half of `gain` (in dB) at the centre.
pub(crate) fn low_shelf(order: usize, gain: f64, q: f64, mut add: impl FnMut(Section)) {
    // The poles move down and the zeros up by this factor, or the other way
    // round for a cut.
    let a = gain.powf(0.5 / order as f64);
    if order == 1 {
        add(Section::new([a, 1.0, 0.0], [1.0 / a, 1.0, 0.0]));
    }
    for section_q in butterworth_qs(order, q) {
        add(Section::new(
            [a * a, a / section_q, 1.0],
            [1.0 / (a * a), 1.0 / (a * section_q), 1.0],
        ));
    }
}

pub(crate) fn high_shelf(order: usize, gain: f64, q: f64, mut add: impl FnMut(Section)) {
    low_shelf(order, gain, q, |section| add(section.mirrored()));
}

/// A bell. Higher orders have a flatter top and steeper sides.
pub(crate) fn bell(order: usize, gain: f64, q: f64, mut add: impl FnMut(Section)) {
    let a = gain.powf(0.5 / order as f64);
    if order % 2 == 1 {
        add(Section::new([1.0, a / q, 1.0], [1.0, 1.0 / (a * q), 1.0]));
    }
    for pole in butterworth_poles(order) {
        let zeros = fold(pole.scaled(a), q);
        let poles = fold(pole.scaled(1.0 / a), q);
        for (zero, pole) in zeros.into_iter().zip(poles) {
            add(Section::new(from_root(zero), from_root(pole)));
        }
    }
}

pub(crate) fn band_pass(order: usize, q: f64, mut add: impl FnMut(Section)) {
    if order % 2 == 1 {
        if q < 0.5 {
            // A wide band pass is a separate low cut and high cut.
            let half = 0.5 / q;
            let high = half + (half * half - 1.0).sqrt();
            add(Section::new([0.0, 1.0, 0.0], [1.0 / high, 1.0, 0.0]));
            add(Section::new([1.0 / q, 0.0, 0.0], [high, 1.0, 0.0]));
        } else {
            add(Section::new([0.0, 1.0 / q, 0.0], [1.0, 1.0 / q, 1.0]));
        }
    }
    for pole in butterworth_poles(order) {
        let [low, high] = fold(pole, q);
        let size = high.squared_size();
        add(Section::new([0.0, 0.0, 1.0 / (q * size)], from_root(low)));
        add(Section::new([size / q, 0.0, 0.0], from_root(high)));
    }
}

pub(crate) fn notch(order: usize, q: f64, mut add: impl FnMut(Section)) {
    let zeros = [1.0, 0.0, 1.0];
    if order % 2 == 1 {
        add(Section::new(zeros, [1.0, 1.0 / q, 1.0]));
    }
    for pole in butterworth_poles(order) {
        for root in fold(pole, q) {
            add(Section::new(zeros, from_root(root)));
        }
    }
}

/// Solves `q·(s + 1/s) = root`. The two answers lie on either side of the
/// centre, lower one first.
pub(crate) fn fold(root: Complex, q: f64) -> [Complex; 2] {
    let half = root.scaled(0.5 / q);
    let offset = half.squared().plus(Complex::new(-1.0, 0.0)).sqrt();
    let one = half.plus(offset);
    let other = half.plus(offset.scaled(-1.0));
    // They multiply to exactly 1, so the smaller one is safest to get from the
    // larger, which has lost no precision.
    let high = if one.squared_size() > other.squared_size() {
        one
    } else {
        other
    };
    let low = Complex::new(high.re, -high.im).scaled(1.0 / high.squared_size());
    [low, high]
}

/// The quadratic with roots at `root` and at its mirror image below the axis.
pub(crate) fn from_root(root: Complex) -> [f64; 3] {
    [root.squared_size(), -2.0 * root.re, 1.0]
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Complex {
    re: f64,
    im: f64,
}

impl Complex {
    pub fn new(re: f64, im: f64) -> Self {
        Self { re, im }
    }

    fn scaled(self, factor: f64) -> Self {
        Self::new(self.re * factor, self.im * factor)
    }

    fn plus(self, other: Self) -> Self {
        Self::new(self.re + other.re, self.im + other.im)
    }

    fn squared(self) -> Self {
        Self::new(
            self.re * self.re - self.im * self.im,
            2.0 * self.re * self.im,
        )
    }

    fn squared_size(self) -> f64 {
        self.re * self.re + self.im * self.im
    }

    fn sqrt(self) -> Self {
        let size = self.squared_size().sqrt();
        let re = ((size + self.re) / 2.0).max(0.0).sqrt();
        let im = ((size - self.re) / 2.0).max(0.0).sqrt();
        Self::new(re, im.copysign(self.im))
    }
}
