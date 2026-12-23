// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! Turns recent samples into a picture of how loud each frequency is.

use std::sync::Arc;

use realfft::{RealFftPlanner, RealToComplex, num_complex::Complex};
use serde::{Deserialize, Serialize};

use super::state::AnalyzerSettings;
use crate::shared::Tap;

/// Quieter than anything that can be shown.
const SILENCE_DB: f32 = -200.0;

/// How many samples one picture looks at. Longer windows tell low notes apart
/// better, but react more slowly.
pub const WINDOW_SIZES: [usize; 4] = [1_024, 2_048, 4_096, 8_192];

/// Parts of the stereo signal, each as a share of the left and right channel.
/// A picture shows their average power.
pub type Parts = &'static [[f32; 2]];

const FULL: Parts = &[[1.0, 0.0], [0.0, 1.0]];
const LEFT: Parts = &[[1.0, 0.0]];
const RIGHT: Parts = &[[0.0, 1.0]];
const MID: Parts = &[[0.5, 0.5]];
const SIDE: Parts = &[[0.5, -0.5]];

/// What the user wants to see. There are always two spectra to compare.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Source {
    #[default]
    Full,
    Left,
    Right,
    Mid,
    Side,
    LeftAndRight,
    MidAndSide,
}

pub enum Compared {
    /// The same parts before and after the EQ.
    BeforeAndAfter(Parts),
    /// Two parts of the sound after the EQ.
    Two(Parts, Parts),
}

impl Source {
    pub const ALL: [Self; 7] = [
        Self::Full,
        Self::Left,
        Self::Right,
        Self::Mid,
        Self::Side,
        Self::LeftAndRight,
        Self::MidAndSide,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Full => "Full",
            Self::Left => "Left",
            Self::Right => "Right",
            Self::Mid => "Mid",
            Self::Side => "Side",
            Self::LeftAndRight => "Left + Right",
            Self::MidAndSide => "Mid + Side",
        }
    }

    /// The names of the two spectra.
    pub fn spectrum_names(self) -> [&'static str; 2] {
        match self {
            Self::LeftAndRight => ["Left", "Right"],
            Self::MidAndSide => ["Mid", "Side"],
            _ => ["Before", "After"],
        }
    }

    pub fn compared(self) -> Compared {
        match self {
            Self::Full => Compared::BeforeAndAfter(FULL),
            Self::Left => Compared::BeforeAndAfter(LEFT),
            Self::Right => Compared::BeforeAndAfter(RIGHT),
            Self::Mid => Compared::BeforeAndAfter(MID),
            Self::Side => Compared::BeforeAndAfter(SIDE),
            Self::LeftAndRight => Compared::Two(LEFT, RIGHT),
            Self::MidAndSide => Compared::Two(MID, SIDE),
        }
    }
}

#[derive(Default)]
pub struct Spectrum {
    plan: Option<Plan>,
    source: Source,
    /// The level at evenly spaced frequencies, from zero to half the sample
    /// rate. A sine at full volume is 0 dB.
    levels: Vec<f32>,
}

struct Plan {
    fft: Arc<dyn RealToComplex<f32>>,
    /// Fades both ends of the samples out. Without it, cutting a piece out of
    /// the music would smear every note over the whole picture.
    window: Vec<f32>,
    channels: [Vec<f32>; 2],
    samples: Vec<f32>,
    scratch: Vec<Complex<f32>>,
    bins: Vec<Complex<f32>>,
    power: Vec<f32>,
}

impl Plan {
    fn new(length: usize) -> Self {
        let fft = RealFftPlanner::new().plan_fft_forward(length);
        let window = (0..length)
            .map(|n| {
                let turn = std::f32::consts::TAU * n as f32 / length as f32;
                0.5 - 0.5 * turn.cos()
            })
            .collect();
        Self {
            window,
            channels: [vec![0.0; length], vec![0.0; length]],
            samples: fft.make_input_vec(),
            scratch: fft.make_scratch_vec(),
            bins: fft.make_output_vec(),
            power: vec![0.0; length / 2 + 1],
            fft,
        }
    }
}

impl Spectrum {
    /// Looks at the latest samples. `seconds` is the time since the last call.
    pub fn update(&mut self, tap: &Tap, parts: Parts, settings: &AnalyzerSettings, seconds: f32) {
        // The size comes from the project, so it could be anything.
        let shortest = WINDOW_SIZES[0];
        let longest = WINDOW_SIZES[WINDOW_SIZES.len() - 1];
        let length = settings.window_size.clamp(shortest, longest);
        let plan = match &mut self.plan {
            Some(plan) if plan.samples.len() == length && self.source == settings.source => plan,
            plan => {
                self.levels = vec![SILENCE_DB; length / 2 + 1];
                self.source = settings.source;
                plan.insert(Plan::new(length))
            }
        };

        for (channel, samples) in plan.channels.iter_mut().enumerate() {
            tap.read(channel, samples);
        }
        let [left, right] = &plan.channels;
        plan.power.fill(0.0);
        for shares in parts {
            for (n, sample) in plan.samples.iter_mut().enumerate() {
                *sample = (left[n] * shares[0] + right[n] * shares[1]) * plan.window[n];
            }
            let result =
                plan.fft
                    .process_with_scratch(&mut plan.samples, &mut plan.bins, &mut plan.scratch);
            debug_assert!(result.is_ok());
            for (power, bin) in plan.power.iter_mut().zip(&plan.bins) {
                *power += bin.norm_sqr() / parts.len() as f32;
            }
        }

        // The window halves the level, and half of it is in the mirror image.
        let full_volume = (length as f32 / 4.0).powi(2);
        let fall = settings.fall_rate.max(1.0) * seconds;
        for (level, power) in self.levels.iter_mut().zip(&plan.power) {
            let new = 10.0 * (power / full_volume).max(1e-20).log10();
            *level = new.max(*level - fall);
        }
    }

    /// The loudest level between two frequencies, given as a share of the
    /// sample rate.
    pub fn level_between(&self, from: f32, to: f32) -> f32 {
        let Some(last) = self.levels.len().checked_sub(1) else {
            return SILENCE_DB;
        };
        let position = |share: f32| (share * 2.0 * last as f32).clamp(0.0, last as f32);
        let (from, to) = (position(from), position(to));

        let first_inside = from.ceil() as usize;
        let last_inside = to.floor() as usize;
        if first_inside < last_inside {
            return self.levels[first_inside..=last_inside]
                .iter()
                .copied()
                .fold(SILENCE_DB, f32::max);
        }
        // The levels are further apart than the pixels, so draw a smooth curve
        // through the four nearest ones.
        let middle = (from + to) / 2.0;
        let index = (middle as usize).min(last.saturating_sub(1));
        let at = |offset: isize| self.levels[index.saturating_add_signed(offset).min(last)];
        smooth([at(-1), at(0), at(1), at(2)], middle - index as f32)
    }
}

/// A Catmull-Rom curve from the second to the third point.
fn smooth([a, b, c, d]: [f32; 4], t: f32) -> f32 {
    let bend = 2.0 * a - 5.0 * b + 4.0 * c - d + t * (3.0 * (b - c) + d - a);
    b + 0.5 * t * (c - a + t * bend)
}
