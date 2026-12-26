// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Lets the user hear only one part of the spectrum, either of the original sound
//! or of what a single band makes of it, or the sound that a band reacts to.

use pequliar_dsp::{Band, BandSettings, FrequencyRange, Ramp, Slope, smoothing};

/// How long starting and stopping takes, in seconds.
const FADE_TIME: f64 = 0.02;
/// How long the filter takes to follow the mouse, in seconds.
const FOLLOW_TIME: f64 = 0.015;
/// The ends of a range are kept between these, in Hz. An open end moves here,
/// so that it can glide back.
const LIMITS: (f64, f64) = (5.0, 24_000.0);

pub struct Listener {
    sample_rate: f64,
    /// Runs the band that the user listens to, on the original sound. The one in the engine
    /// also gets what the bands before it have done.
    band: Band,
    /// Which band that is, or was.
    band_index: Option<usize>,
    /// Leaves out everything else.
    mask: Band,
    /// The range that the mask has now, on its way to the wanted one.
    range: Option<FrequencyRange>,
    /// 0 for the normal output, 1 for only the range.
    amount: Ramp,
}

impl Listener {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            sample_rate,
            band: Band::new(sample_rate),
            band_index: None,
            mask: Band::new(sample_rate),
            range: None,
            amount: Ramp::at(0.0),
        }
    }

    /// Whether [`Self::process`] would leave the output unchanged.
    pub fn is_idle(&self) -> bool {
        self.amount.is_at(0.0)
    }

    /// Moves on by `samples` towards the `wanted` range. `None` means the normal output.
    /// `band` is the index and the settings of the band to listen to.
    pub fn follow(
        &mut self,
        wanted: Option<FrequencyRange>,
        band: Option<(usize, BandSettings)>,
        samples: usize,
    ) {
        let amount = if wanted.is_some() { 1.0 } else { 0.0 };
        self.amount
            .set_target(amount, 1.0 / (FADE_TIME * self.sample_rate));
        let Some(wanted) = wanted else {
            if self.is_idle() {
                self.range = None;
            }
            return;
        };

        let is_new = self.range.is_none();
        self.move_range(wanted, samples);
        self.set_band(band);
        if is_new {
            // Whatever was heard last time has nothing to do with this.
            self.band.reset();
            self.mask.reset();
        }
    }

    fn move_range(&mut self, wanted: FrequencyRange, samples: usize) {
        let limit = |frequency: f64| frequency.clamp(LIMITS.0, LIMITS.1);
        let (low, high) = (limit(wanted.low), limit(wanted.high));
        let range = self.range.get_or_insert(FrequencyRange { low, high });
        let amount = smoothing(samples as f64 / self.sample_rate, FOLLOW_TIME);
        range.low *= (low / range.low).powf(amount);
        range.high *= (high / range.high).powf(amount);
        let filter = range.filter(self.sample_rate, Slope::Db96);
        self.mask.set(filter.map(BandSettings::from));
    }

    fn set_band(&mut self, band: Option<(usize, BandSettings)>) {
        let settings = band.map(|(_, settings)| settings);
        match band {
            Some((index, _)) if self.band_index != Some(index) => {
                self.band_index = Some(index);
                self.band.replace(settings);
            }
            _ => self.band.set(settings),
        }
    }

    /// Replaces the output with the part of `sound` that the user listens to.
    pub fn process(&mut self, sound: &mut [[f64; 2]], output: &mut [[f64; 2]]) {
        self.band.process(sound);
        self.mask.process(sound);
        for (output, heard) in output.iter_mut().zip(sound) {
            let amount = self.amount.next_value();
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
        FilterSettings {
            shape: Shape::Bell,
            slope: Slope::Db12,
            frequency,
            gain_db,
            q: 1.0,
            scale: 1.0,
        }
        .into()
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
            listener.follow(Some(range), band, BLOCK);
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
            let mut listener = Listener::new(SAMPLE_RATE);
            let level = level_db(&play(&mut listener, 0, range, band));
            assert!((level - expected).abs() < 0.1, "{level} dB, not {expected}");
        }
        let mut listener = Listener::new(SAMPLE_RATE);
        let band = Some((0, bell(1_000.0, 6.0)));
        assert!(level_db(&play(&mut listener, 0, far, band)) < -60.0);
    }

    #[test]
    fn going_to_another_band_does_not_click() {
        let range = FrequencyRange::around(1_000.0, 2.0);
        let mut listener = Listener::new(SAMPLE_RATE);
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
