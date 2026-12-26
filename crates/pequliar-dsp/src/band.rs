// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Runs a filter on stereo audio, while its settings change.

use crate::filter::{Biquad, Cascade, FilterSettings, MAX_SECTIONS};

/// How long a switch between two filters takes, in seconds.
const FADE_TIME: f64 = 0.01;
/// Copies of the sound are made in pieces of at most this many samples, because their size
/// has to be known in advance.
pub(crate) const CHUNK: usize = 64;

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
    /// Only this part of a left and right sample. The second number is zero for parts with
    /// a single channel.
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

    /// What a band does to the frequencies that get `gain` from it, as a matrix. The first
    /// row says how much of the left and right input goes to the left output.
    pub(crate) fn matrix(self, gain: f64) -> [[f64; 2]; 2] {
        // Changing the mid or side changes each channel, and adds some of the other one.
        let (own, other) = ((gain + 1.0) / 2.0, (gain - 1.0) / 2.0);
        match self {
            Self::Stereo => [[gain, 0.0], [0.0, gain]],
            Self::Left => [[gain, 0.0], [0.0, 1.0]],
            Self::Right => [[1.0, 0.0], [0.0, gain]],
            Self::Mid => [[own, other], [other, own]],
            Self::Side => [[own, -other], [-other, own]],
        }
    }
}

/// Everything that decides what a band does to the sound.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BandSettings {
    pub filter: FilterSettings,
    pub placement: Placement,
}

impl From<FilterSettings> for BandSettings {
    fn from(filter: FilterSettings) -> Self {
        Self {
            filter,
            placement: Placement::Stereo,
        }
    }
}

/// One EQ band, running on stereo audio.
#[derive(Debug, Clone)]
pub struct Band {
    sample_rate: f64,
    /// `None` if the band does nothing.
    settings: Option<BandSettings>,
    filter: StereoFilter,
    /// The filter that `filter` has replaced, while it fades out.
    fading_out: StereoFilter,
    /// How many samples that still takes.
    fade_left: u32,
}

impl Band {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            sample_rate,
            settings: None,
            filter: StereoFilter::default(),
            fading_out: StereoFilter::default(),
            fade_left: 0,
        }
    }

    /// Changes the band. `None` makes it do nothing.
    ///
    /// Small steps, such as those of a turning knob, happen gradually during the next call
    /// of [`Self::process`]. A change of placement or of the kind of filter would click, so
    /// those fade from the old filter to the new one.
    pub fn set(&mut self, settings: Option<BandSettings>) {
        if settings == self.settings {
            return;
        }
        if let (Some(new), Some(old)) = (settings, self.settings)
            && new.placement == old.placement
            && new.filter.is_like(&old.filter)
        {
            self.settings = settings;
            self.filter.move_to(new.filter.design(self.sample_rate));
        } else {
            self.replace(settings);
        }
    }

    /// Like [`Self::set`], but always fades. Use this for settings that have nothing to do
    /// with the current ones. They can be far away, however similar the filter is.
    pub fn replace(&mut self, settings: Option<BandSettings>) {
        self.settings = settings;
        let filter = settings.map_or_else(StereoFilter::default, |settings| {
            let cascade = settings.filter.design(self.sample_rate);
            StereoFilter::new(cascade, settings.placement)
        });
        self.fading_out = std::mem::replace(&mut self.filter, filter);
        self.fade_left = self.fade_length();
    }

    fn fade_length(&self) -> u32 {
        (self.sample_rate * FADE_TIME) as u32
    }

    /// Whether [`Self::process`] would leave the sound unchanged.
    pub fn is_idle(&self) -> bool {
        self.fade_left == 0 && self.filter.cascade.sections().is_empty()
    }

    /// Whether the next call of [`Self::process`] makes a small step to new settings.
    pub fn is_changing(&self) -> bool {
        self.filter.moves_from.is_some()
    }

    /// Filters some left and right samples.
    pub fn process(&mut self, frames: &mut [[f64; 2]]) {
        let (fading, rest) = frames.split_at_mut(frames.len().min(self.fade_left as usize));
        for frames in fading.chunks_mut(CHUNK) {
            self.fade(frames);
        }
        if !rest.is_empty() {
            self.filter.process(rest);
        }
    }

    /// Filters at most [`CHUNK`] samples while the filter is replaced.
    fn fade(&mut self, frames: &mut [[f64; 2]]) {
        let mut copy = [[0.0; 2]; CHUNK];
        let old = &mut copy[..frames.len()];
        old.copy_from_slice(frames);
        self.fading_out.process(old);
        self.filter.process(frames);
        let length = f64::from(self.fade_length());
        for (new, old) in frames.iter_mut().zip(old) {
            let amount = f64::from(self.fade_left) / length;
            self.fade_left -= 1;
            for (new, old) in new.iter_mut().zip(old) {
                *new += (*old - *new) * amount;
            }
        }
    }

    /// Forgets all past audio and finishes any change.
    pub fn reset(&mut self) {
        self.filter.moves_from = None;
        self.filter.memory = Default::default();
        self.fade_left = 0;
    }
}

/// A filter together with its memory of the sound.
#[derive(Debug, Clone, Default)]
struct StereoFilter {
    cascade: Cascade,
    /// What `cascade` was before the last small step, if it isn't there yet.
    moves_from: Option<Cascade>,
    placement: Placement,
    memory: [Biquad; MAX_SECTIONS],
}

impl StereoFilter {
    fn new(cascade: Cascade, placement: Placement) -> Self {
        Self {
            cascade,
            placement,
            ..Self::default()
        }
    }

    fn move_to(&mut self, cascade: Cascade) {
        let old = std::mem::replace(&mut self.cascade, cascade);
        self.moves_from.get_or_insert(old);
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
        if let Some(from) = &self.moves_from {
            for ((to, memory), from) in sections.zip(from.sections()) {
                memory.glide(from, to, frames);
            }
            self.moves_from = None;
        } else {
            for (section, memory) in sections {
                memory.process(section, frames);
            }
        }
    }
}
