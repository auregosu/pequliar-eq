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
/// Copies of the sound are made in pieces of at most this many samples, because their
/// size has to be known in advance.
const CHUNK: usize = 64;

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

    /// The opposite of [`Self::part_of`]: replaces only this part of a left and right
    /// sample.
    fn replace(self, [left, right]: [f64; 2], part: [f64; 2]) -> [f64; 2] {
        match self {
            Self::Stereo => part,
            Self::Left => [part[0], right],
            Self::Right => [left, part[0]],
            Self::Mid => {
                let side = (left - right) / 2.0;
                [part[0] + side, part[0] - side]
            }
            Self::Side => {
                let mid = (left + right) / 2.0;
                [mid + part[0], mid - part[0]]
            }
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
    /// Small steps, such as those of a turning knob, happen gradually during the next
    /// call of [`Self::process`]. A change of placement or of the kind of filter would
    /// click, so those fade from the old filter to the new one.
    ///
    /// Set `same_kind` if only the frequency, gain or Q has changed.
    pub fn set_filter(&mut self, cascade: Cascade, placement: Placement, same_kind: bool) {
        let same_size = cascade.sections().len() == self.current.cascade.sections().len();
        if same_kind && same_size && placement == self.current.placement {
            self.current.move_to(cascade);
            return;
        }
        self.previous = std::mem::replace(&mut self.current, Voice::new(cascade, placement));
        self.fade_left = self.fade_length;
    }

    /// Whether [`Self::process`] would leave the sound unchanged.
    pub fn is_idle(&self) -> bool {
        self.fade_left == 0 && self.current.cascade.sections().is_empty()
    }

    /// Filters some left and right samples.
    pub fn process(&mut self, frames: &mut [[f64; 2]]) {
        let (fading, rest) = frames.split_at_mut(frames.len().min(self.fade_left as usize));
        for frames in fading.chunks_mut(CHUNK) {
            self.fade(frames);
        }
        if !rest.is_empty() {
            self.current.process(rest);
        }
    }

    /// Filters at most [`CHUNK`] samples while the filter is replaced.
    fn fade(&mut self, frames: &mut [[f64; 2]]) {
        let mut copy = [[0.0; 2]; CHUNK];
        let old = &mut copy[..frames.len()];
        old.copy_from_slice(frames);
        self.previous.process(old);
        self.current.process(frames);
        for (new, old) in frames.iter_mut().zip(old) {
            let amount = f64::from(self.fade_left) / f64::from(self.fade_length);
            self.fade_left -= 1;
            for (new, old) in new.iter_mut().zip(old) {
                *new += (*old - *new) * amount;
            }
        }
    }

    /// Forgets all past audio and finishes any fade.
    pub fn reset(&mut self) {
        self.current.moves_from = None;
        self.current.memory = Default::default();
        self.fade_left = 0;
    }
}

#[derive(Debug, Clone, Default)]
struct Voice {
    cascade: Cascade,
    /// What it was before the last small step, if it isn't there yet.
    moves_from: Option<Cascade>,
    placement: Placement,
    memory: [Biquad; MAX_SECTIONS],
}

impl Voice {
    fn new(cascade: Cascade, placement: Placement) -> Self {
        Self {
            cascade,
            placement,
            ..Self::default()
        }
    }

    fn move_to(&mut self, cascade: Cascade) {
        self.moves_from.get_or_insert(self.cascade);
        self.cascade = cascade;
    }

    fn process(&mut self, frames: &mut [[f64; 2]]) {
        if self.placement == Placement::Stereo {
            self.filter(frames);
            return;
        }
        for frames in frames.chunks_mut(CHUNK) {
            let mut parts = [[0.0; 2]; CHUNK];
            let parts = &mut parts[..frames.len()];
            for (part, frame) in parts.iter_mut().zip(&*frames) {
                *part = self.placement.part_of(*frame);
            }
            self.filter(parts);
            for (part, frame) in parts.iter().zip(frames) {
                *frame = self.placement.replace(*frame, *part);
            }
        }
    }

    fn filter(&mut self, frames: &mut [[f64; 2]]) {
        let sections = self.cascade.sections().iter().zip(&mut self.memory);
        match self.moves_from.take() {
            Some(from) => {
                for ((to, memory), from) in sections.zip(from.sections()) {
                    memory.glide(from, to, frames);
                }
            }
            None => {
                for (section, memory) in sections {
                    memory.process(section, frames);
                }
            }
        }
    }
}
