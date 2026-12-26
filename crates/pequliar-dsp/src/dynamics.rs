// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Lets the gain of a band follow the sound.
//!
//! This is what a compressor or expander does, but for one band only. The parts are
//! explained in Giannoulis, Massberg and Reiss, "Digital Dynamic Range Compressor Design: A
//! Tutorial and Analysis", J. Audio Eng. Soc. 60 (2012): a level detector (`measure`), a
//! gain computer (`amount`), and a smoothing of the gain with the attack and release times
//! (`move_amount`). The automatic settings are our own.

use crate::{
    band::{Band, BandSettings, CHUNK, Placement},
    filter::{FrequencyRange, Slope},
    smoothing::smoothing,
};

/// The level that counts as silence for the average, in dB.
const SILENCE: f64 = -80.0;
/// How long the average looks back, in seconds.
const AVERAGE_TIME: f64 = 3.0;
/// Quieter than the average by this much is a pause, in dB. Pauses hardly count, or the
/// first note after one would seem very loud.
const PAUSE: f64 = 12.0;
const PAUSE_WEIGHT: f64 = 0.1;

/// How long the gain takes to return when the dynamics are turned off, in seconds.
const RETURN_TIME: f64 = 0.02;
/// Closer than this, the gain counts as returned, in dB.
const RETURNED: f64 = 0.001;

/// How the gain gets from one end of its range to the other while the level rises
/// from the lower threshold to the upper one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Curve {
    /// Every dB of the level moves the gain equally far.
    Linear,
    /// The gain starts and stops gently, and moves faster in the middle.
    Smooth,
}

/// How the gain of a band follows the sound.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DynamicsSettings {
    /// How far the gain moves at most, in dB. Below zero, loud sounds lower the
    /// gain. Above zero, they raise it.
    pub range_db: f64,
    /// The gain starts to move at the first level and has moved by the whole range
    /// at the second, in dB. `None` keeps them around the average level.
    pub thresholds_db: Option<[f64; 2]>,
    pub curve: Curve,
    /// How long the gain takes to cover 63 % of the way when the sound gets
    /// louder, in seconds. `None` chooses a time that suits the frequency.
    pub attack: Option<f64>,
    /// The same for when the sound gets quieter. `None` also takes longer after a
    /// long loud passage than after a short peak.
    pub release: Option<f64>,
    /// Only these frequencies count.
    pub detector: FrequencyRange,
    /// Only this part of the stereo signal counts.
    pub placement: Placement,
}

/// Decides from moment to moment how far the gain of a band moves.
#[derive(Debug, Clone)]
pub struct Dynamics {
    sample_rate: f64,
    /// Whether it hasn't heard anything yet.
    is_new: bool,
    /// Leaves only the frequencies that count.
    filter: Band,
    /// The smoothed power of both channels.
    power: [f64; 2],
    average: Average,
    /// How much of the range is in use, from 0 to 1.
    amount: f64,
    /// The same, but it only gets high after a while.
    sustained: f64,
    thresholds_db: [f64; 2],
    gain_db: f64,
}

impl Dynamics {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            sample_rate,
            is_new: true,
            filter: Band::new(sample_rate),
            power: [0.0; 2],
            average: Average::default(),
            amount: 0.0,
            sustained: 0.0,
            thresholds_db: [0.0; 2],
            gain_db: 0.0,
        }
    }

    /// Forgets all past audio.
    pub fn reset(&mut self) {
        *self = Self::new(self.sample_rate);
    }

    /// The level of the part of the sound that counts, in dB. A sine that just reaches full
    /// scale has 0 dB.
    pub fn level_db(&self) -> f64 {
        10.0 * (2.0 * self.power[0].max(self.power[1]) + 1e-12).log10()
    }

    /// The thresholds in use, in dB.
    pub fn thresholds_db(&self) -> [f64; 2] {
        self.thresholds_db
    }

    /// How far the gain has moved, in dB.
    pub fn gain_db(&self) -> f64 {
        self.gain_db
    }

    /// Listens to some samples, and moves the gain. Call this for a few samples at a time,
    /// because the gain only changes once per call.
    pub fn process(&mut self, settings: &DynamicsSettings, frames: &[[f64; 2]]) {
        let seconds = frames.len() as f64 / self.sample_rate;
        let period = 1.0 / settings.detector.center();
        self.measure(settings, frames, period);
        let level = self.level_db();
        self.average.add(level, seconds);

        // With automatic thresholds, the average level uses half of the range. Louder
        // moments use more, and quieter ones less.
        self.thresholds_db = settings
            .thresholds_db
            .unwrap_or_else(|| around(self.average.level_db, settings.range_db));
        let target = amount(level, self.thresholds_db, settings.curve);
        self.move_amount(target, settings, seconds, period);
        self.gain_db = settings.range_db * self.amount;
    }

    /// Lets the gain return to where it is without dynamics, while they are turned off.
    pub fn release(&mut self, samples: usize) {
        if self.gain_db == 0.0 {
            return;
        }
        let seconds = samples as f64 / self.sample_rate;
        self.gain_db -= self.gain_db * smoothing(seconds, RETURN_TIME);
        if self.gain_db.abs() < RETURNED {
            self.reset();
        }
    }

    fn measure(&mut self, settings: &DynamicsSettings, frames: &[[f64; 2]], period: f64) {
        let filter = settings.detector.filter(self.sample_rate, Slope::Db24);
        self.filter.set(filter.map(BandSettings::from));
        if std::mem::take(&mut self.is_new) {
            // Start with this filter at once, instead of fading to it.
            self.filter.reset();
        }
        // Averaging over about one wave gives a steady level for a steady tone.
        let smoothing = smoothing(1.0 / self.sample_rate, period.clamp(0.0005, 0.025));
        for frames in frames.chunks(CHUNK) {
            let mut heard = [[0.0; 2]; CHUNK];
            let heard = &mut heard[..frames.len()];
            for (heard, frame) in heard.iter_mut().zip(frames) {
                *heard = settings.placement.part_of(*frame);
            }
            self.filter.process(heard);
            for frame in heard {
                for (power, sample) in self.power.iter_mut().zip(frame) {
                    *power += (*sample * *sample - *power) * smoothing;
                }
            }
        }
    }

    /// Moves `amount` towards `target` with the attack and release times.
    fn move_amount(&mut self, target: f64, settings: &DynamicsSettings, seconds: f64, period: f64) {
        // Low notes need more time. Moving the gain within a single wave would change its
        // shape, which sounds distorted.
        let attack = settings.attack.unwrap_or(0.005 + 1.5 * period);
        let auto_release = 0.08 + 8.0 * period;
        let approach = |value: &mut f64, target: f64, rise: f64, fall: f64| {
            let time = if target > *value { rise } else { fall };
            *value += (target - *value) * smoothing(seconds, time);
        };
        approach(&mut self.sustained, target, 0.4, 5.0 * auto_release);
        // After a short peak, `sustained` is still low, so the gain returns quickly. After a
        // long loud passage, it holds the gain back.
        let target = match settings.release {
            None => target.max(self.sustained.min(self.amount)),
            Some(_) => target,
        };
        let release = settings.release.unwrap_or(auto_release);
        approach(&mut self.amount, target, attack, release);
    }
}

/// The long-term level of a sound.
#[derive(Debug, Clone)]
struct Average {
    level_db: f64,
    /// How much sound it has heard, in seconds.
    heard: f64,
}

impl Default for Average {
    fn default() -> Self {
        Self {
            level_db: SILENCE,
            heard: 0.0,
        }
    }
}

impl Average {
    fn add(&mut self, level_db: f64, seconds: f64) {
        if level_db < SILENCE {
            return;
        }
        let weight = if level_db < self.level_db - PAUSE {
            PAUSE_WEIGHT
        } else {
            1.0
        };
        let seconds = seconds * weight;
        self.heard = (self.heard + seconds).min(AVERAGE_TIME);
        // In the beginning there is little to look back at, so it moves fast.
        self.level_db += (level_db - self.level_db) * smoothing(seconds, self.heard.max(0.02));
    }
}

/// Thresholds at the same distance from an average level.
///
/// They are farther apart than the range is large, so that a louder input never makes a
/// quieter output. The smooth curve needs 1.5 times the range for that.
fn around(level_db: f64, range_db: f64) -> [f64; 2] {
    let half = (1.5 * range_db.abs() + 3.0) / 2.0;
    [level_db - half, level_db + half]
}

/// How much of the range to use at a level, from 0 to 1.
fn amount(level: f64, [low, high]: [f64; 2], curve: Curve) -> f64 {
    // Equal thresholds act as a switch.
    let x = ((level - low) / (high - low).max(1e-6)).clamp(0.0, 1.0);
    match curve {
        Curve::Linear => x,
        // This polynomial is often called "smoothstep".
        Curve::Smooth => x * x * (3.0 - 2.0 * x),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_louder_input_never_makes_a_quieter_output() {
        for curve in [Curve::Linear, Curve::Smooth] {
            for range in [-0.5, -3.0, -6.0, -12.0, -30.0, -60.0] {
                let thresholds = around(-30.0, range);
                let output = |level| level + range * amount(level, thresholds, curve);
                for step in 0..1_000 {
                    let level = -90.0 + 0.1 * f64::from(step);
                    assert!(
                        output(level + 0.1) >= output(level),
                        "{range} dB at {level}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_range_is_used_between_the_thresholds() {
        for (level, linear, smooth) in [
            (-35.0, 0.0, 0.0),
            (-30.0, 0.0, 0.0),
            (-27.5, 0.25, 0.15625),
            (-25.0, 0.5, 0.5),
            (-20.0, 1.0, 1.0),
            (-10.0, 1.0, 1.0),
        ] {
            let thresholds = [-30.0, -20.0];
            assert_eq!(amount(level, thresholds, Curve::Linear), linear);
            assert_eq!(amount(level, thresholds, Curve::Smooth), smooth);
        }
    }

    #[test]
    fn equal_thresholds_are_a_switch() {
        let amount = |level| amount(level, [-20.0; 2], Curve::Linear);
        assert_eq!([amount(-20.1), amount(-19.9)], [0.0, 1.0]);
    }
}
