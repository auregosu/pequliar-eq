// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! Runs a filter on stereo audio.

use crate::{
    biquad::Biquad,
    filter::{Cascade, FilterSettings, MAX_SECTIONS},
};

/// Everything that decides what a band does to the sound.
pub type BandSettings = (FilterSettings, Placement);

/// A band whose dynamics may have moved its gain.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MovedBand {
    /// Without the dynamics.
    pub settings: BandSettings,
    /// How far the gain has moved, in dB.
    pub shift_db: f64,
}

impl MovedBand {
    /// What the band does now.
    pub fn now(&self) -> BandSettings {
        let (mut filter, placement) = self.settings;
        filter.gain_db += self.shift_db;
        (filter, placement)
    }
}

/// How long a switch between two filters takes, in seconds.
const FADE_TIME: f64 = 0.01;

/// Which part of a stereo signal a band changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Placement {
    #[default]
    Stereo,
    Left,
    Right,
    /// What both channels have in common.
    Mid,
    /// What differs between the channels.
    Side,
}

impl Placement {
    /// Only this part of a left and right sample. The second number is zero for
    /// parts with a single channel.
    pub(crate) fn part_of(self, [left, right]: [f64; 2]) -> [f64; 2] {
        match self {
            Self::Stereo => [left, right],
            Self::Left => [left, 0.0],
            Self::Right => [right, 0.0],
            Self::Mid => [(left + right) / 2.0, 0.0],
            Self::Side => [(left - right) / 2.0, 0.0],
        }
    }
}

/// One EQ band, running on stereo audio.
#[derive(Debug, Clone, Default)]
pub struct Band {
    current: Voice,
    /// The filter that is fading out.
    previous: Voice,
    fade_left: u32,
    fade_length: u32,
}

impl Band {
    pub fn set_sample_rate(&mut self, sample_rate: f64) {
        self.fade_length = (sample_rate * FADE_TIME) as u32;
    }

    /// Replaces the filter.
    ///
    /// Small steps, such as those of a turning knob, are applied directly. A
    /// change of placement or of the kind of filter would click, so those fade
    /// from the old filter to the new one.
    ///
    /// Set `same_kind` if only the frequency, gain or Q has changed.
    pub fn set_filter(&mut self, cascade: Cascade, placement: Placement, same_kind: bool) {
        let same_size = cascade.sections().len() == self.current.cascade.sections().len();
        if same_kind && same_size && placement == self.current.placement {
            self.current.cascade = cascade;
            return;
        }
        self.previous = std::mem::replace(&mut self.current, Voice::new(cascade, placement));
        self.fade_left = self.fade_length;
    }

    /// Whether [`Self::process`] would leave the sound unchanged.
    pub fn is_idle(&self) -> bool {
        self.fade_left == 0 && self.current.cascade.sections().is_empty()
    }

    /// Filters one left and right sample.
    #[inline]
    pub fn process(&mut self, frame: [f64; 2]) -> [f64; 2] {
        let new = self.current.process(frame);
        if self.fade_left == 0 {
            return new;
        }
        let old = self.previous.process(frame);
        let amount = f64::from(self.fade_left) / f64::from(self.fade_length);
        self.fade_left -= 1;
        [
            new[0] + (old[0] - new[0]) * amount,
            new[1] + (old[1] - new[1]) * amount,
        ]
    }

    /// Forgets all past audio and finishes any fade.
    pub fn reset(&mut self) {
        self.current.memory = Default::default();
        self.fade_left = 0;
    }
}

#[derive(Debug, Clone, Default)]
struct Voice {
    cascade: Cascade,
    placement: Placement,
    /// One set of biquads for each of the two channels.
    memory: [[Biquad; MAX_SECTIONS]; 2],
}

impl Voice {
    fn new(cascade: Cascade, placement: Placement) -> Self {
        Self {
            cascade,
            placement,
            ..Self::default()
        }
    }

    #[inline]
    fn process(&mut self, [left, right]: [f64; 2]) -> [f64; 2] {
        match self.placement {
            Placement::Stereo => [self.filter(0, left), self.filter(1, right)],
            Placement::Left => [self.filter(0, left), right],
            Placement::Right => [left, self.filter(1, right)],
            Placement::Mid | Placement::Side => {
                let mut mid = (left + right) / 2.0;
                let mut side = (left - right) / 2.0;
                if self.placement == Placement::Mid {
                    mid = self.filter(0, mid);
                } else {
                    side = self.filter(1, side);
                }
                [mid + side, mid - side]
            }
        }
    }

    #[inline]
    fn filter(&mut self, channel: usize, sample: f64) -> f64 {
        self.cascade
            .sections()
            .iter()
            .zip(&mut self.memory[channel])
            .fold(sample, |sample, (section, memory)| {
                memory.process(section, sample)
            })
    }
}
