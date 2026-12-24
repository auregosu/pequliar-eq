// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! Turns analog filter sections into digital ones.
//!
//! The textbook method, the bilinear transform, squashes everything near the
//! top of the spectrum. This one copies the way the analog filter rings, and
//! then picks the remaining numbers so that the gain is right at 0 Hz, at the
//! section's own frequency and near the top. The idea is from Martin Vicanek,
//! "Matched Second Order Digital Filters":
//! <https://www.vicanek.de/articles/BiquadFits.pdf>

use std::f64::consts::PI;

use crate::{analog::Section, biquad::Coefficients};

// Where to match the analog curve, in radians per sample. Half the sample rate
// is at pi. These values gave the smallest errors below 20 kHz over many
// settings. Matching right at pi instead roughly doubles them.

/// Sections with a higher frequency than this are matched here instead.
const HIGHEST_CENTER: f64 = 2.4;
/// The usual point near the top.
const TOP: f64 = 2.7;
/// The least distance between the other two points.
const TOP_GAP: f64 = 0.5;

/// Makes a digital version of `section` whose centre, 1, lands on `center`
/// radians per sample.
pub(crate) fn digital(section: &Section, center: f64) -> Coefficients {
    let Section { num, den } = *section;
    let is_shelf_or_bell = num[0] != 0.0 && num[1] != 0.0;
    if is_shelf_or_bell && poles_are_higher(section) {
        // The match is best when the poles are below the zeros. When they
        // aren't, design the opposite filter and turn it upside down. This also
        // makes every cut undo the same boost exactly.
        return match_directly(&Section::new(den, num), center).inverse();
    }
    match_directly(section, center)
}

fn poles_are_higher(section: &Section) -> bool {
    let Section { num, den } = section;
    if section.is_first_order() {
        return num[0] / num[1] < den[0] / den[1];
    }
    let (zeros, poles) = (num[0] / num[2], den[0] / den[2]);
    if (zeros / poles - 1.0).abs() < 1e-9 {
        // A bell has both at the centre. It is a cut if the poles are wider.
        return num[1] < den[1];
    }
    // The same for a bell that isn't quite symmetric.
    let [zeros_low, zeros_high] = corners(num);
    let [poles_low, poles_high] = corners(den);
    if zeros_low < poles_low && poles_high < zeros_high {
        false
    } else if poles_low < zeros_low && zeros_high < poles_high {
        true
    } else {
        zeros < poles
    }
}

/// The frequencies of two real roots. Two complex ones have the same frequency.
fn corners(polynomial: &[f64; 3]) -> [f64; 2] {
    let squared_frequency = polynomial[0] / polynomial[2];
    let damping = polynomial[1] / polynomial[2] / 2.0;
    let spread = (damping * damping - squared_frequency).max(0.0).sqrt();
    if spread == 0.0 {
        return [squared_frequency.sqrt(); 2];
    }
    let high = damping + spread;
    [squared_frequency / high, high]
}

fn match_directly(section: &Section, center: f64) -> Coefficients {
    if section.is_first_order() {
        match_first_order(section, center)
    } else {
        match_second_order(section, center)
    }
}

fn match_first_order(section: &Section, center: f64) -> Coefficients {
    let a1 = -(-section.den[0] / section.den[1] * center).exp();
    let target = Target::new(section, center, a1, 0.0);

    let (b0, b1) = if section.num[0] == 0.0 {
        // Nothing may pass at 0 Hz, so only the overall gain is left to choose.
        let frequency = center.min(HIGHEST_CENTER);
        let gain = target.squared(frequency).sqrt() / (2.0 * (frequency / 2.0).sin());
        (gain, -gain)
    } else {
        let num0 = target.squared(0.0);
        let p1 = (TOP / 2.0).sin().powi(2);
        let num1 = (target.squared(TOP) - num0 * (1.0 - p1)) / p1;
        // The top can ask for the impossible. Half the sample rate never does.
        let num1 = if num1 > 0.0 { num1 } else { target.squared(PI) };
        let (sum, difference) = (num0.sqrt(), num1.sqrt());
        ((sum + difference) / 2.0, (sum - difference) / 2.0)
    };
    Coefficients {
        b0,
        b1,
        b2: 0.0,
        a1,
        a2: 0.0,
    }
}

fn match_second_order(section: &Section, center: f64) -> Coefficients {
    let Section { num, den } = *section;
    let squared_frequency = den[0] / den[2];
    let damping = den[1] / den[2] / 2.0;

    // The feedback copies how the analog filter rings and fades.
    let discriminant = damping * damping - squared_frequency;
    let (a1, a2) = if discriminant < 0.0 {
        let turn = ((-discriminant).sqrt() * center).min(PI);
        let decay = (-damping * center).exp();
        (-2.0 * decay * turn.cos(), decay * decay)
    } else {
        let fast = damping + discriminant.sqrt();
        let slow = squared_frequency / fast;
        let (fast, slow) = ((-fast * center).exp(), (-slow * center).exp());
        (-(fast + slow), fast * slow)
    };

    let target = Target::new(section, center, a1, a2);
    let frequency = (squared_frequency.sqrt() * center).min(HIGHEST_CENTER);

    let (b0, b1, b2) = if num[0] == 0.0 && num[1] < num[2] / 2.0 {
        // A low cut has two zeros at 0 Hz, or one of them a little higher.
        let zero = (-num[1] / num[2] * center).exp();
        let sine = 4.0 * (frequency / 2.0).sin().powi(2);
        let squared = sine * ((1.0 - zero).powi(2) + zero * sine);
        let gain = (target.squared(frequency) / squared).sqrt();
        (gain, -(1.0 + zero) * gain, zero * gain)
    } else if num[1] == 0.0 && num[2] != 0.0 {
        // A notch lets nothing through at the centre.
        let turn = -2.0 * center.min(PI).cos();
        let gain = target.squared(0.0).sqrt() / (2.0 + turn);
        (gain, gain * turn, gain)
    } else {
        // Solve for the numerator in its squared form. See `Target::new`.
        let num0 = target.squared(0.0);
        let p1 = (frequency / 2.0).sin().powi(2);
        let p0 = 1.0 - p1;
        let rest = target.squared(frequency) - num0 * p0;

        let top = TOP.max((frequency + TOP_GAP).min(PI));
        let top_p1 = (top / 2.0).sin().powi(2);
        let top_p0 = 1.0 - top_p1;
        let top_rest = target.squared(top) - num0 * top_p0;

        // Two equations are left, one for each frequency:
        //     num1·p1 + num2·4·p0·p1 = rest
        let mut num1 = (top_rest / top_p1 * p0 - rest / p1 * top_p0) / (p0 - top_p0);
        if num1 < 0.0 {
            // No real filter fits. Matching at half the sample rate always does.
            num1 = target.squared(PI);
        }
        let num2 = (rest / p1 - num1) / (4.0 * p0);

        // Then turn it back into coefficients.
        let (root0, root1) = (num0.sqrt(), num1.sqrt());
        let sum = (root0 + root1) / 2.0;
        // If the filter is turned upside down later, the zeros become the part
        // that rings. Keep them from ringing much longer than the analog ones,
        // or else a narrow filter near the top could ring forever.
        let least = if num[1] != 0.0 && num[2] != 0.0 {
            let zero_damping = num[1] / num[2] / 2.0;
            sum * (zero_damping * center / 2.0).tanh()
        } else {
            0.0
        };
        let b0 = (sum + (sum * sum + num2).max(least * least).sqrt()) / 2.0;
        (b0, (root0 - root1) / 2.0, sum - b0)
    };
    Coefficients { b0, b1, b2, a1, a2 }
}

/// The squared gain that the numerator needs at each frequency, for the whole
/// digital filter to have the same gain as the analog one.
struct Target<'a> {
    section: &'a Section,
    center: f64,
    den: [f64; 3],
}

impl<'a> Target<'a> {
    fn new(section: &'a Section, center: f64, a1: f64, a2: f64) -> Self {
        // The squared gain of `c0 + c1·z⁻¹ + c2·z⁻²` at any frequency is
        //     (c0 + c1 + c2)²·p0 + (c0 - c1 + c2)²·p1 - 4·c0·c2·p2
        // where only p0, p1 and p2 depend on the frequency.
        let den = [(1.0 + a1 + a2).powi(2), (1.0 - a1 + a2).powi(2), -4.0 * a2];
        Self {
            section,
            center,
            den,
        }
    }

    fn squared(&self, frequency: f64) -> f64 {
        let s = frequency / self.center;
        let analog = |[c0, c1, c2]: [f64; 3]| (c0 - c2 * s * s).powi(2) + (c1 * s).powi(2);

        let p1 = (frequency / 2.0).sin().powi(2);
        let p0 = 1.0 - p1;
        let feedback = self.den[0] * p0 + self.den[1] * p1 + self.den[2] * 4.0 * p0 * p1;

        analog(self.section.num) / analog(self.section.den) * feedback
    }
}
