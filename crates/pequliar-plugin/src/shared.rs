// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the audio thread and the interface tell each other.
//!
//! The audio thread may never wait, so it uses no locks. It writes to
//! plain atomic numbers, and the interface reads whatever is there. In the
//! worst case a picture mixes samples from two moments, which nobody can see.

use std::sync::{
    Mutex, MutexGuard,
    atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering},
};

use nice_plug::prelude::AtomicF32;
use pequliar_dsp::{FrequencyRange, Readings};

use crate::{params::BAND_COUNT, reaper::Routing};

/// Must be a power of two, and hold the largest spectrum window.
const TAP_LENGTH: usize = 16_384;

/// A request to listen to a range ends after this many samples, unless the
/// interface repeats it. Otherwise a window that is hidden or stuck could leave
/// the sound filtered.
const LISTEN_TIMEOUT: u32 = 24_000;

pub struct Shared {
    pub input: Tap,
    pub output: Tap,
    pub listen: ListenRequest,
    /// What the dynamics of each band are doing.
    pub activity: [Activity; BAND_COUNT],
    sample_rate: AtomicF32,
    /// The rate in the project settings, or zero if there is none.
    project_rate: AtomicF32,
    /// The loudest sample of each output channel since the last look.
    peaks: [AtomicF32; 2],
    /// The [`Readings`] in the order of its fields.
    readings: [AtomicF32; 7],
    restart_integrated: AtomicBool,
    /// What REAPER last said about the track. The audio thread never uses this.
    routing: Mutex<Option<Routing>>,
}

impl Default for Shared {
    fn default() -> Self {
        let shared = Self {
            input: Tap::default(),
            output: Tap::default(),
            listen: ListenRequest::default(),
            activity: Default::default(),
            sample_rate: AtomicF32::new(48_000.0),
            project_rate: AtomicF32::new(0.0),
            peaks: Default::default(),
            readings: Default::default(),
            restart_integrated: AtomicBool::new(false),
            routing: Mutex::default(),
        };
        shared.set_readings(&Readings::default());
        shared
    }
}

impl Shared {
    pub fn sample_rate(&self) -> f32 {
        self.sample_rate.load(Ordering::Relaxed)
    }

    pub fn set_sample_rate(&self, sample_rate: f32) {
        self.sample_rate.store(sample_rate, Ordering::Relaxed);
    }

    /// The rate that the user chose for the project. Usually the audio runs at
    /// that rate too, but not if the audio device can't.
    pub fn project_rate(&self) -> f32 {
        match self.project_rate.load(Ordering::Relaxed) {
            0.0 => self.sample_rate(),
            rate => rate,
        }
    }

    pub fn set_project_rate(&self, rate: Option<f32>) {
        self.project_rate
            .store(rate.unwrap_or(0.0), Ordering::Relaxed);
    }

    /// `None` if this isn't REAPER.
    pub fn routing(&self) -> MutexGuard<'_, Option<Routing>> {
        self.routing
            .lock()
            .unwrap_or_else(|error| error.into_inner())
    }

    pub fn add_peak(&self, frame: [f32; 2]) {
        for (peak, sample) in self.peaks.iter().zip(frame) {
            peak.fetch_max(sample.abs(), Ordering::Relaxed);
        }
    }

    pub fn take_peaks(&self) -> [f32; 2] {
        [0, 1].map(|channel| self.peaks[channel].swap(0.0, Ordering::Relaxed))
    }

    pub fn set_readings(&self, readings: &Readings) {
        let Readings {
            rms,
            vu,
            momentary,
            short_term,
            integrated,
        } = *readings;
        let values = [
            rms[0], rms[1], vu[0], vu[1], momentary, short_term, integrated,
        ];
        for (shared, value) in self.readings.iter().zip(values) {
            shared.store(value as f32, Ordering::Relaxed);
        }
    }

    pub fn readings(&self) -> Readings {
        let value = |index: usize| f64::from(self.readings[index].load(Ordering::Relaxed));
        Readings {
            rms: [value(0), value(1)],
            vu: [value(2), value(3)],
            momentary: value(4),
            short_term: value(5),
            integrated: value(6),
        }
    }

    /// Asks the audio thread to start the integrated loudness again.
    pub fn restart_integrated(&self) {
        self.restart_integrated.store(true, Ordering::Relaxed);
    }

    /// Whether someone asked since the last call.
    pub fn take_restart_integrated(&self) -> bool {
        self.restart_integrated.swap(false, Ordering::Relaxed)
    }
}

/// What the dynamics of a band are doing now, in dB.
#[derive(Default)]
pub struct Activity {
    /// How far they have moved the gain.
    pub shift: AtomicF32,
    /// The level of the sound that they react to.
    pub level: AtomicF32,
    /// The thresholds, which move if they are automatic.
    pub thresholds: [AtomicF32; 2],
}

impl Activity {
    pub fn shift(&self) -> f32 {
        self.shift.load(Ordering::Relaxed)
    }

    pub fn level(&self) -> f32 {
        self.level.load(Ordering::Relaxed)
    }

    pub fn thresholds(&self) -> [f32; 2] {
        [0, 1].map(|end| self.thresholds[end].load(Ordering::Relaxed))
    }
}

/// What the user wants to hear on its own.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Listen {
    pub range: FrequencyRange,
    pub source: Source,
}

/// Where the sound comes from that the user listens to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Source {
    Input,
    /// The input after the band with this index.
    Band(usize),
    /// What the dynamics of this band react to.
    Trigger(usize),
}

impl Source {
    fn to_number(self) -> usize {
        match self {
            Self::Input => 0,
            Self::Band(index) => 1 + index,
            Self::Trigger(index) => 1 + BAND_COUNT + index,
        }
    }

    fn from_number(number: usize) -> Self {
        match number {
            0 => Self::Input,
            1..=BAND_COUNT => Self::Band(number - 1),
            _ => Self::Trigger(number - 1 - BAND_COUNT),
        }
    }
}

/// How the interface asks for a [`Listen`].
#[derive(Default)]
pub struct ListenRequest {
    /// Both ends as `f32` bits, in one number so that they always belong
    /// together. Zero means that the user wants to hear the normal output.
    range: AtomicU64,
    /// The [`Source`]. If this comes a moment later than the range, nobody hears
    /// it, because both change softly.
    source: AtomicUsize,
    /// How many samples ago the interface last asked.
    age: AtomicU32,
}

impl ListenRequest {
    /// The interface calls this for every frame that it draws.
    pub fn set(&self, listen: Option<Listen>) {
        let source = listen.map_or(0, |listen| listen.source.to_number());
        self.source.store(source, Ordering::Relaxed);
        let bits = |frequency: f64| u64::from((frequency as f32).to_bits());
        let range = listen.map_or(0, |Listen { range, .. }| {
            bits(range.low) << 32 | bits(range.high)
        });
        self.range.store(range, Ordering::Relaxed);
        self.age.store(0, Ordering::Relaxed);
    }

    /// Only the audio thread may call this. `samples` is the time since the
    /// last call.
    pub fn get(&self, samples: u32) -> Option<Listen> {
        let range = self.range.load(Ordering::Relaxed);
        if range == 0 {
            return None;
        }
        if self.age.fetch_add(samples, Ordering::Relaxed) > LISTEN_TIMEOUT {
            self.range.store(0, Ordering::Relaxed);
            return None;
        }
        let frequency = |bits: u64| f64::from(f32::from_bits(bits as u32));
        Some(Listen {
            range: FrequencyRange {
                low: frequency(range >> 32),
                high: frequency(range),
            },
            source: Source::from_number(self.source.load(Ordering::Relaxed)),
        })
    }
}

/// Remembers the most recent samples at one point in the signal.
pub struct Tap {
    channels: [Box<[AtomicF32]>; 2],
    written: AtomicUsize,
}

impl Default for Tap {
    fn default() -> Self {
        let channel = || (0..TAP_LENGTH).map(|_| AtomicF32::new(0.0)).collect();
        Self {
            channels: [channel(), channel()],
            written: AtomicUsize::new(0),
        }
    }
}

impl Tap {
    /// Only the audio thread may call this.
    pub fn push(&self, frame: [f32; 2]) {
        let written = self.written.load(Ordering::Relaxed);
        for (channel, sample) in self.channels.iter().zip(frame) {
            channel[written % TAP_LENGTH].store(sample, Ordering::Relaxed);
        }
        self.written
            .store(written.wrapping_add(1), Ordering::Release);
    }

    /// Copies the latest samples of one channel, oldest first.
    pub fn read(&self, channel: usize, samples: &mut [f32]) {
        let written = self.written.load(Ordering::Acquire);
        let start = written.wrapping_sub(samples.len());
        for (offset, sample) in samples.iter_mut().enumerate() {
            let position = start.wrapping_add(offset) % TAP_LENGTH;
            *sample = self.channels[channel][position].load(Ordering::Relaxed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LISTEN: Listen = Listen {
        range: FrequencyRange {
            low: 500.0,
            high: f64::INFINITY,
        },
        source: Source::Band(0),
    };

    #[test]
    fn readings_come_back_in_the_same_places() {
        let shared = Shared::default();
        assert_eq!(shared.readings(), Readings::default());
        let readings = Readings {
            rms: [-1.0, -2.0],
            vu: [-3.0, -4.0],
            momentary: -5.0,
            short_term: -6.0,
            integrated: -7.0,
        };
        shared.set_readings(&readings);
        assert_eq!(shared.readings(), readings);
    }

    #[test]
    fn the_project_rate_is_the_one_of_the_audio_unless_the_project_has_its_own() {
        let shared = Shared::default();
        shared.set_sample_rate(48_000.0);
        assert_eq!(shared.project_rate(), 48_000.0);
        shared.set_project_rate(Some(96_000.0));
        assert_eq!(shared.project_rate(), 96_000.0);
        assert_eq!(shared.sample_rate(), 48_000.0);
        shared.set_project_rate(None);
        assert_eq!(shared.project_rate(), 48_000.0);
    }

    #[test]
    fn a_request_arrives_and_can_be_withdrawn() {
        let request = ListenRequest::default();
        assert_eq!(request.get(16), None);
        request.set(Some(LISTEN));
        assert_eq!(request.get(16), Some(LISTEN));
        let last = BAND_COUNT - 1;
        for source in [Source::Input, Source::Band(last), Source::Trigger(0)] {
            let listen = Listen { source, ..LISTEN };
            request.set(Some(listen));
            assert_eq!(request.get(16), Some(listen));
        }
        request.set(None);
        assert_eq!(request.get(16), None);
    }

    #[test]
    fn a_forgotten_request_ends_by_itself() {
        let request = ListenRequest::default();
        request.set(Some(LISTEN));
        assert_eq!(request.get(LISTEN_TIMEOUT), Some(LISTEN));
        // Asking again keeps it going.
        request.set(Some(LISTEN));
        assert_eq!(request.get(LISTEN_TIMEOUT + 1), Some(LISTEN));
        assert_eq!(request.get(1), None);
        assert_eq!(request.get(1), None);
    }
}
