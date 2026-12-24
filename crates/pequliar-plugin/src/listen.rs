// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! Lets the user hear only one part of the spectrum, either of the original sound
//! or of what a single band makes of it, or the sound that a band reacts to.

use pequliar_dsp::{BandSettings, FrequencyRange, Placement, Slope};

use crate::{ramp::Ramp, runner::Runner};

/// How long starting and stopping takes, in seconds.
const FADE_TIME: f64 = 0.02;
/// How long the filter takes to follow the mouse, in seconds.
const FOLLOW_TIME: f64 = 0.015;
/// The ends of a range are kept between these, in Hz. An open end moves here,
/// so that it can glide back.
const LIMITS: (f64, f64) = (5.0, 24_000.0);

#[derive(Default)]
pub struct Listener {
    /// Runs the band that the user listens to, on the original sound. The one in
    /// the engine also gets what the bands before it have done.
    band: Runner,
    /// Which band that is, or was.
    band_index: Option<usize>,
    /// Leaves out everything else.
    mask: Runner,
    /// The range that the mask has now, on its way to the wanted one.
    current: Option<FrequencyRange>,
    /// 0 for the normal output, 1 for only the range.
    amount: Ramp,
}

impl Listener {
    pub fn set_sample_rate(&mut self, sample_rate: f64) {
        *self = Self::default();
        self.band.set_sample_rate(sample_rate);
        self.mask.set_sample_rate(sample_rate);
    }

    /// Whether [`Self::process`] would leave the output unchanged.
    pub fn is_idle(&self) -> bool {
        self.amount.is_at(0.0)
    }

    /// Moves on by `samples` towards the `wanted` range. `None` means the normal
    /// output. `band` is the index and the settings of the band to listen to.
    pub fn follow(
        &mut self,
        wanted: Option<FrequencyRange>,
        band: Option<(usize, BandSettings)>,
        sample_rate: f64,
        samples: u32,
    ) {
        let target = f64::from(wanted.is_some());
        self.amount
            .set_target(target, 1.0 / (FADE_TIME * sample_rate));

        let Some(wanted) = wanted else {
            if self.is_idle() {
                self.current = None;
            }
            return;
        };
        let limit = |frequency: f64| frequency.clamp(LIMITS.0, LIMITS.1);
        let wanted = FrequencyRange {
            low: limit(wanted.low),
            high: limit(wanted.high),
        };

        let is_new = self.current.is_none();
        let current = self.current.get_or_insert(wanted);
        // Cover the same share of the remaining distance every time. That is a
        // smooth glide, however unevenly the mouse moves.
        let share = 1.0 - (-f64::from(samples) / (FOLLOW_TIME * sample_rate)).exp();
        current.low *= (wanted.low / current.low).powf(share);
        current.high *= (wanted.high / current.high).powf(share);

        let filter = current.filter(sample_rate, Slope::Db96);
        self.mask.follow(
            filter.map(|filter| (filter, Placement::Stereo)),
            sample_rate,
        );
        match band {
            Some((index, settings)) if self.band_index != Some(index) => {
                self.band.switch(settings, sample_rate);
                self.band_index = Some(index);
            }
            _ => self
                .band
                .follow(band.map(|(_, settings)| settings), sample_rate),
        }
        if is_new {
            // Whatever was heard last time has nothing to do with this.
            self.band.reset();
            self.mask.reset();
        }
    }

    /// Replaces the output with the part of `sound` that the user listens to.
    pub fn process(&mut self, sound: &mut [[f64; 2]], output: &mut [[f64; 2]]) {
        self.band.process(sound);
        self.mask.process(sound);
        for (output, heard) in output.iter_mut().zip(sound) {
            let amount = self.amount.next();
            for (output, heard) in output.iter_mut().zip(heard) {
                *output += (*heard - *output) * amount;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::f64::consts::TAU;

    use pequliar_dsp::{FilterSettings, Shape, Slope};

    use super::*;

    const SAMPLE_RATE: f64 = 48_000.0;
    const BLOCK: usize = 16;

    fn bell(frequency: f64, gain_db: f64) -> BandSettings {
        let filter = FilterSettings {
            shape: Shape::Bell,
            slope: Slope::Db12,
            frequency,
            gain_db,
            q: 1.0,
            scale: 1.0,
        };
        (filter, Placement::Stereo)
    }

    /// Plays a sine of 1 kHz for half a second. Returns the output.
    fn play(
        listener: &mut Listener,
        start: usize,
        range: FrequencyRange,
        band: Option<(usize, BandSettings)>,
    ) -> Vec<f64> {
        let mut heard = Vec::new();
        for start in (start..start + 24_000).step_by(BLOCK) {
            listener.follow(Some(range), band, SAMPLE_RATE, BLOCK as u32);
            let sine = |n| (TAU * 1_000.0 * n as f64 / SAMPLE_RATE).sin();
            let mut sound: [_; BLOCK] = std::array::from_fn(|n| [sine(start + n); 2]);
            // The normal output doesn't matter once the user listens.
            let mut output = [[0.0; 2]; BLOCK];
            listener.process(&mut sound, &mut output);
            heard.extend(output.map(|[left, _]| left));
        }
        heard
    }

    fn level_db(heard: &[f64]) -> f64 {
        let settled = &heard[heard.len() / 2..];
        let peak = settled.iter().fold(0.0, |peak: f64, x| peak.max(x.abs()));
        20.0 * peak.log10()
    }

    #[test]
    fn the_band_changes_the_sound_before_the_rest_is_left_out() {
        let near = FrequencyRange::around(1_000.0, 2.0);
        let far = FrequencyRange::around(8_000.0, 1.0);
        for (range, band, expected) in [
            (near, None, 0.0),
            (near, Some((0, bell(1_000.0, 6.0))), 6.0),
            (near, Some((0, bell(1_000.0, -12.0))), -12.0),
        ] {
            let mut listener = Listener::default();
            listener.set_sample_rate(SAMPLE_RATE);
            let level = level_db(&play(&mut listener, 0, range, band));
            assert!((level - expected).abs() < 0.1, "{level} dB, not {expected}");
        }
        let mut listener = Listener::default();
        listener.set_sample_rate(SAMPLE_RATE);
        let band = Some((0, bell(1_000.0, 6.0)));
        assert!(level_db(&play(&mut listener, 0, far, band)) < -60.0);
    }

    #[test]
    fn going_to_another_band_does_not_click() {
        let range = FrequencyRange::around(1_000.0, 2.0);
        let mut listener = Listener::default();
        listener.set_sample_rate(SAMPLE_RATE);
        let mut heard = play(&mut listener, 0, range, Some((0, bell(1_000.0, 12.0))));
        let other = Some((1, bell(1_100.0, -12.0)));
        heard.extend(play(&mut listener, 24_000, range, other));

        // A click is a sudden jump between two neighbouring samples.
        let biggest_jump = |heard: &[f64]| {
            heard
                .windows(2)
                .map(|pair| (pair[1] - pair[0]).abs())
                .fold(0.0, f64::max)
        };
        let before = biggest_jump(&heard[12_000..24_000]);
        assert!(biggest_jump(&heard[23_999..]) <= before * 1.01);
        assert!(level_db(&heard[24_000..]) < -10.0);
    }
}
