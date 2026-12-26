// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! How loud ears find a sound, as in the standard ITU-R BS.1770: the frequencies are
//! first weighed the way ears do, then the power of both channels is averaged together.

use std::f64::consts::PI;

use crate::{
    db_to_gain,
    filter::{Biquad, Cascade, Coefficients},
};

/// Stands for no sound at all, in dB.
pub const SILENCE_DB: f64 = -200.0;

/// The power of both channels together (see [`power`]), in LUFS.
/// The offset cancels the boost that the weighting gives a 1 kHz tone.
pub(crate) fn loudness(power: f64) -> f64 {
    (power_to_db(power) - 0.691).max(SILENCE_DB)
}

pub(crate) fn power_to_db(power: f64) -> f64 {
    if power > 0.0 {
        (10.0 * power.log10()).max(SILENCE_DB)
    } else {
        SILENCE_DB
    }
}

/// The power of a sample, for both channels together.
pub(crate) fn power([left, right]: [f64; 2]) -> f64 {
    left * left + right * right
}

/// Weighs the frequencies of stereo audio the way ears do.
pub(crate) struct KWeighting {
    filter: Cascade,
    memory: [Biquad; 2],
}

impl KWeighting {
    /// The most samples that [`Self::process`] can take. The processor works on both filters
    /// at the same time if this is small.
    pub const CHUNK: usize = 16;

    pub fn new(sample_rate: f64) -> Self {
        Self {
            filter: k_weighting(sample_rate),
            memory: Default::default(),
        }
    }

    /// Returns the weighted samples. If there are fewer than [`Self::CHUNK`], the rest is
    /// silent.
    pub fn process(&mut self, frames: &[[f64; 2]]) -> [[f64; 2]; Self::CHUNK] {
        let mut weighted = [[0.0; 2]; Self::CHUNK];
        weighted[..frames.len()].copy_from_slice(frames);
        for (memory, section) in self.memory.iter_mut().zip(self.filter.sections()) {
            memory.process(section, &mut weighted[..frames.len()]);
        }
        weighted
    }

    pub fn reset(&mut self) {
        self.memory = Default::default();
    }
}

/// The two filters that BS.1770 calls K-weighting: a shelf that stands for the effect of a
/// head, and a low cut.
///
/// The standard only lists coefficients for 48 kHz. These formulas and their numbers come
/// from libebur128 (<https://github.com/jiixyj/libebur128>). They give the same
/// coefficients at 48 kHz, and the same curve at other sample rates.
pub(crate) fn k_weighting(sample_rate: f64) -> Cascade {
    let shelf = {
        let k = (PI * 1_681.974_450_955_533 / sample_rate).tan();
        let q = 0.707_175_236_955_419_6;
        let high = db_to_gain(3.999_843_853_973_347);
        let middle = high.powf(0.499_666_774_154_541_6);
        let a0 = 1.0 + k / q + k * k;
        Coefficients {
            b0: (high + middle * k / q + k * k) / a0,
            b1: 2.0 * (k * k - high) / a0,
            b2: (high - middle * k / q + k * k) / a0,
            a1: 2.0 * (k * k - 1.0) / a0,
            a2: (1.0 - k / q + k * k) / a0,
        }
    };
    let low_cut = {
        let k = (PI * 38.135_470_876_024_44 / sample_rate).tan();
        let q = 0.500_327_037_323_877_3;
        let a0 = 1.0 + k / q + k * k;
        Coefficients {
            b0: 1.0,
            b1: -2.0,
            b2: 1.0,
            a1: 2.0 * (k * k - 1.0) / a0,
            a2: (1.0 - k / q + k * k) / a0,
        }
    };
    Cascade::from_iter([shelf, low_cut])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The numbers that BS.1770 lists for 48 kHz.
    #[test]
    fn the_weighting_matches_the_standard() {
        let weighting = k_weighting(48_000.0);
        let [shelf, low_cut] = weighting.sections() else {
            panic!("not two filters");
        };
        for (ours, standard) in [
            (shelf.b0, 1.535_124_859_586_97),
            (shelf.b1, -2.691_696_189_406_38),
            (shelf.b2, 1.198_392_810_852_85),
            (shelf.a1, -1.690_659_293_182_41),
            (shelf.a2, 0.732_480_774_215_85),
            (low_cut.a1, -1.990_047_454_833_98),
            (low_cut.a2, 0.990_072_250_366_21),
        ] {
            assert!((ours - standard).abs() < 1e-8, "{ours} is not {standard}");
        }
    }
}
