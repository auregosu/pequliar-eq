// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! Lets the user hear only one part of the spectrum of the original sound.

use pequliar_dsp::{Band, FilterSettings, FrequencyRange, Placement};

use crate::ramp::Ramp;

/// How long starting and stopping takes, in seconds.
const FADE_TIME: f64 = 0.02;
/// How long the filter takes to follow the mouse, in seconds.
const FOLLOW_TIME: f64 = 0.015;
/// The ends of a range are kept between these, in Hz. An open end moves here,
/// so that it can glide back.
const LIMITS: (f64, f64) = (5.0, 24_000.0);

#[derive(Default)]
pub struct Listener {
    band: Band,
    applied: Option<FilterSettings>,
    /// The range that the filter has now, on its way to the wanted one.
    current: Option<FrequencyRange>,
    /// 0 for the normal output, 1 for only the range.
    amount: Ramp,
}

impl Listener {
    pub fn set_sample_rate(&mut self, sample_rate: f64) {
        *self = Self::default();
        self.band.set_sample_rate(sample_rate);
    }

    /// Whether [`Self::process`] would leave the output unchanged.
    pub fn is_idle(&self) -> bool {
        self.amount.is_at(0.0)
    }

    /// Moves on by `samples` towards `wanted`. `None` means the normal output.
    pub fn follow(&mut self, wanted: Option<FrequencyRange>, sample_rate: f64, samples: u32) {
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

        let filter = current.filter(sample_rate);
        if filter != self.applied || is_new {
            let same_kind = matches!(
                (&filter, &self.applied),
                (Some(new), Some(old)) if new.shape == old.shape
            );
            let cascade = filter.map(|filter| filter.design(sample_rate));
            self.band
                .set_filter(cascade.unwrap_or_default(), Placement::Stereo, same_kind);
            self.applied = filter;
        }
        if is_new {
            // Whatever was heard last time has nothing to do with this.
            self.band.reset();
        }
    }

    /// Replaces the output with the wanted range of the input.
    #[inline]
    pub fn process(&mut self, input: [f64; 2], output: &mut [f64; 2]) {
        let heard = self.band.process(input);
        let amount = self.amount.next();
        for (output, heard) in output.iter_mut().zip(heard) {
            *output += (heard - *output) * amount;
        }
    }
}
