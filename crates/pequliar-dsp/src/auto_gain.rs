// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! Works out the gain that makes the bands as loud as the original sound.
//!
//! How much a band changes the loudness depends on the sound: a boost at 100 Hz
//! makes a bass much louder, but not a cymbal. So [`AutoGain`] remembers how
//! strong each frequency was in the last seconds, and works out what the curves
//! of the bands do to that. It doesn't have to hear the result first, so it is
//! right as soon as a setting changes.
//!
//! What dynamic bands do depends on every single moment, and can't be worked out
//! like that. Their part is measured, which takes a moment to settle.

use std::{f32::consts::TAU, ops::Range, sync::Arc};

use realfft::{RealFftPlanner, RealToComplex, num_complex::Complex};

use crate::{
    band::{BandSettings, Placement},
    biquad::half_sine,
    meter::{Weighting, loudness, power},
};

/// How much of the past counts, in seconds. With less, the gain would move along
/// with the music. With more, it would take long to get used to a new part.
const MEMORY: f64 = 5.0;
/// Pauses don't count, so the gain stays the same in them. In LUFS.
const QUIETEST: f64 = -70.0;
/// Limits the gain in both directions, in dB. If the bands leave almost nothing,
/// more would only raise the noise.
const MOST: f64 = 36.0;
/// After a change of the dynamics, what was measured before counts only as much
/// as this many new measurements.
const KEPT_MEASUREMENTS: u32 = 4;

/// The sound is copied in pieces of at most this many samples.
const CHUNK: usize = 64;

/// Neighboring frequencies are added up in groups that are this wide, in octaves.
const GROUP_WIDTH: f64 = 1.0 / 24.0;

pub struct AutoGain {
    sample_rate: f64,
    fft: Arc<dyn RealToComplex<f32>>,
    /// Fades both ends of the sound out before the transform.
    window: Vec<f32>,
    samples: Vec<f32>,
    scratch: Vec<Complex<f32>>,
    spectra: [Vec<Complex<f32>>; 2],
    groups: Vec<Group>,
    curves: Vec<Curve>,
    /// How many looks at the sound the averages in `groups` stand for.
    looks: Count,
    /// What the curves do to the loudness, in dB.
    change_db: f64,
    is_outdated: bool,
    measured: Measured,
    /// The same for the other version of the bands.
    other_measured: Measured,
}

/// Frequencies next to each other.
struct Group {
    bins: Range<usize>,
    /// See [`half_sine`].
    half_sine: f64,
    /// How well ears hear these frequencies.
    weight: f64,
    now: Power,
    average: Power,
}

/// What a band does at the frequency of each group.
struct Curve {
    settings: Option<BandSettings>,
    gains: Vec<f64>,
}

/// How strong a stereo sound is.
#[derive(Debug, Clone, Copy, Default)]
struct Power {
    left: f64,
    right: f64,
    /// What both channels have in common. This tells mid from side: it is as
    /// large as `left` and `right` if they are equal, and negative if one of them
    /// is upside down.
    common: f64,
}

impl Power {
    fn total(&self) -> f64 {
        self.left + self.right
    }

    /// The power after a band that has this gain, as a multiplier.
    fn after(self, gain: f64, placement: Placement) -> Self {
        let Self {
            left,
            right,
            common,
        } = self;
        let squared = gain * gain;
        match placement {
            Placement::Stereo => Self {
                left: left * squared,
                right: right * squared,
                common: common * squared,
            },
            Placement::Left => Self {
                left: left * squared,
                common: common * gain,
                ..self
            },
            Placement::Right => Self {
                right: right * squared,
                common: common * gain,
                ..self
            },
            Placement::Mid | Placement::Side => {
                // As in `LinearPhase`, each channel gets some of the other one.
                let own = (gain + 1.0) / 2.0;
                let other = if placement == Placement::Mid {
                    gain - own
                } else {
                    own - gain
                };
                let (own_squared, other_squared) = (own * own, other * other);
                let both = 2.0 * own * other * common;
                Self {
                    left: own_squared * left + both + other_squared * right,
                    right: other_squared * left + both + own_squared * right,
                    common: own * other * (left + right) + (own_squared + other_squared) * common,
                }
            }
        }
    }

    fn move_towards(&mut self, other: Self, share: f64) {
        self.left += (other.left - self.left) * share;
        self.right += (other.right - self.right) * share;
        self.common += (other.common - self.common) * share;
    }
}

/// For an average that starts exact, and only later forgets the oldest values.
#[derive(Clone, Copy)]
struct Count {
    value: u32,
    most: u32,
}

impl Count {
    /// Counts one more value. Returns its share of the average.
    fn next(&mut self) -> f64 {
        self.value = (self.value + 1).min(self.most);
        1.0 / f64::from(self.value)
    }
}

impl AutoGain {
    /// This allocates memory, but nothing else does.
    pub fn new(sample_rate: f64, most_bands: usize) -> Self {
        // This tells low notes 6 Hz apart.
        let length = if sample_rate < 80_000.0 {
            8_192
        } else {
            16_384
        };
        let fft = RealFftPlanner::new().plan_fft_forward(length);
        let groups = groups(length, sample_rate);
        let looks = (MEMORY * sample_rate / (length / 2) as f64) as u32;
        let curve = || Curve {
            settings: None,
            gains: vec![1.0; groups.len()],
        };
        Self {
            sample_rate,
            window: (0..length)
                .map(|n| 0.5 - 0.5 * (TAU * n as f32 / length as f32).cos())
                .collect(),
            samples: fft.make_input_vec(),
            scratch: fft.make_scratch_vec(),
            spectra: [fft.make_output_vec(), fft.make_output_vec()],
            curves: (0..most_bands).map(|_| curve()).collect(),
            groups,
            looks: Count {
                value: 0,
                most: looks,
            },
            change_db: 0.0,
            is_outdated: true,
            measured: Measured::new(sample_rate, looks),
            other_measured: Measured::new(sample_rate, looks),
            fft,
        }
    }

    /// How many samples to wait between two calls of [`Self::listen`].
    pub fn interval(&self) -> usize {
        self.window.len() / 2
    }

    /// Changes the bands. Dynamic ones need the settings without their dynamics.
    pub fn set_bands(&mut self, bands: impl IntoIterator<Item = BandSettings>) {
        let mut bands = bands.into_iter();
        for index in 0..self.curves.len() {
            self.set_curve(index, bands.next());
        }
    }

    fn set_curve(&mut self, index: usize, settings: Option<BandSettings>) {
        let curve = &mut self.curves[index];
        if curve.settings == settings {
            return;
        }
        let same_filter = matches!(
            (&curve.settings, &settings),
            (Some((old, _)), Some((new, _))) if old == new
        );
        if let Some((filter, _)) = &settings
            && !same_filter
        {
            let cascade = filter.design(self.sample_rate);
            for (gain, group) in curve.gains.iter_mut().zip(&self.groups) {
                *gain = cascade.squared_gain(group.half_sine).sqrt();
            }
        }
        let new_scale = matches!(
            (&curve.settings, &settings),
            (Some((old, _)), Some((new, _))) if old.scale != new.scale
        );
        curve.settings = settings;
        self.is_outdated = true;
        if new_scale {
            // It also scales the dynamics.
            self.doubt_measurements();
        }
    }

    /// Whether to measure what the bands do, for the sake of dynamic ones.
    pub fn set_measuring(&mut self, wanted: bool) {
        if wanted && !self.measured.is_on {
            self.measured = Measured::new(self.sample_rate, self.measured.count.most);
        }
        self.measured.is_on = wanted;
    }

    /// The user can compare two versions of the bands. What was measured for one of
    /// them says nothing about the other, so call this when they change places.
    /// Returns whether nothing is known about the new one. Then it borrows the
    /// measurements of the old one, because at first both are the same.
    pub fn switch_version(&mut self) -> bool {
        std::mem::swap(&mut self.measured, &mut self.other_measured);
        let is_unknown = self.measured.count.value == 0;
        if is_unknown {
            self.measured = self.other_measured.clone();
            self.measured.is_borrowed = true;
            self.measured.start_over();
        }
        is_unknown
    }

    /// The other version is now the same as this one.
    pub fn copy_version(&mut self) {
        self.other_measured = self.measured.clone();
    }

    /// Old measurements say little after a change of the dynamics.
    pub fn doubt_measurements(&mut self) {
        let kept = if self.measured.is_borrowed {
            0
        } else {
            KEPT_MEASUREMENTS
        };
        let count = &mut self.measured.count.value;
        *count = (*count).min(kept);
    }

    /// Whether the measurements still come from the other version.
    pub fn is_guessing(&self) -> bool {
        self.measured.is_on && self.measured.is_borrowed
    }

    /// Compares some samples before and after the bands.
    pub fn measure(&mut self, before: &[[f64; 2]], after: &[[f64; 2]]) {
        if self.measured.is_on {
            self.measured.add(before, after);
        }
    }

    /// Looks at the latest sound before the bands. `read` gets the number of a
    /// channel, and fills in its last samples.
    pub fn listen(&mut self, read: impl Fn(usize, &mut [f32])) {
        for (channel, spectrum) in self.spectra.iter_mut().enumerate() {
            read(channel, &mut self.samples);
            for (sample, window) in self.samples.iter_mut().zip(&self.window) {
                *sample *= window;
            }
            // The lengths always fit.
            let _ = self
                .fft
                .process_with_scratch(&mut self.samples, spectrum, &mut self.scratch);
        }
        let [left, right] = &self.spectra;
        let mut heard = 0.0;
        for group in &mut self.groups {
            let bins = group.bins.clone();
            group.now = Power::default();
            for (left, right) in left[bins.clone()].iter().zip(&right[bins]) {
                group.now.left += f64::from(left.norm_sqr());
                group.now.right += f64::from(right.norm_sqr());
                group.now.common += f64::from((left * right.conj()).re);
            }
            heard += group.weight * group.now.total();
        }
        // The window leaves 3/8 of the power, and half of that is in the mirror
        // image.
        let length = self.window.len() as f64;
        let heard = heard * 2.0 / (length * length * 0.375);
        if loudness(heard) >= QUIETEST {
            let share = self.looks.next();
            for group in &mut self.groups {
                group.average.move_towards(group.now, share);
            }
            self.is_outdated = true;
        }

        let change_db = self.change_db();
        self.measured.finish(change_db);
    }

    /// The gain that makes up for the bands, in dB.
    pub fn gain_db(&mut self) -> f64 {
        let measured = if self.measured.is_on {
            self.measured.extra_db
        } else {
            0.0
        };
        // Not just a minus sign, which would turn 0 into -0.
        0.0 - (self.change_db() + measured).clamp(-MOST, MOST)
    }

    /// What the curves do to the loudness of the sound.
    fn change_db(&mut self) -> f64 {
        if std::mem::take(&mut self.is_outdated) {
            let (mut before, mut after) = (0.0, 0.0);
            for (index, group) in self.groups.iter().enumerate() {
                let mut power = group.average;
                before += group.weight * power.total();
                for curve in &self.curves {
                    if let Some((_, placement)) = curve.settings {
                        power = power.after(curve.gains[index], placement);
                    }
                }
                after += group.weight * power.total();
            }
            self.change_db = ratio_db(after, before);
        }
        self.change_db
    }
}

/// Splits the spectrum into groups. Until there is a sound, they are equally
/// strong in every octave, like a typical mix.
fn groups(length: usize, sample_rate: f64) -> Vec<Group> {
    let last = length / 2;
    let filters = Weighting::filters(sample_rate);
    let mut groups = Vec::new();
    let mut start = 1;
    while start < last {
        let end = (start as f64 * GROUP_WIDTH.exp2()) as usize;
        let end = end.clamp(start + 1, last);
        let middle = (start + end - 1) as f64 / 2.0;
        let half_sine = half_sine(middle / length as f64);
        let octaves = (end as f64 / start as f64).log2();
        groups.push(Group {
            bins: start..end,
            half_sine,
            weight: filters
                .iter()
                .map(|filter| filter.squared_gain(half_sine))
                .map(|(above, below)| above / below)
                .product(),
            now: Power::default(),
            average: Power {
                left: octaves,
                right: octaves,
                common: octaves / 2.0,
            },
        });
        start = end;
    }
    groups
}

/// How much louder the sound got than its settings explain.
#[derive(Clone)]
struct Measured {
    is_on: bool,
    /// Whether this is only known from the other version so far.
    is_borrowed: bool,
    before: Weighting,
    after: Weighting,
    /// The power of the sound since the last call of `finish`.
    sum_before: f64,
    sum_after: f64,
    samples: u32,
    expected: f64,
    found: f64,
    count: Count,
    extra_db: f64,
}

impl Measured {
    fn new(sample_rate: f64, most: u32) -> Self {
        Self {
            is_on: false,
            is_borrowed: false,
            before: Weighting::new(sample_rate),
            after: Weighting::new(sample_rate),
            sum_before: 0.0,
            sum_after: 0.0,
            samples: 0,
            expected: 0.0,
            found: 0.0,
            count: Count { value: 0, most },
            extra_db: 0.0,
        }
    }

    fn add(&mut self, before: &[[f64; 2]], after: &[[f64; 2]]) {
        let sum = |weighting: &mut Weighting, frames: &[[f64; 2]]| {
            let mut weighted = [[0.0; 2]; CHUNK];
            let weighted = &mut weighted[..frames.len()];
            weighted.copy_from_slice(frames);
            weighting.process(weighted);
            weighted.iter().copied().map(power).sum::<f64>()
        };
        for before in before.chunks(CHUNK) {
            self.sum_before += sum(&mut self.before, before);
        }
        for after in after.chunks(CHUNK) {
            self.sum_after += sum(&mut self.after, after);
        }
        self.samples += before.len() as u32;
    }

    fn start_over(&mut self) {
        (self.sum_before, self.sum_after, self.samples) = (0.0, 0.0, 0);
    }

    /// `change_db` is what the settings explain.
    fn finish(&mut self, change_db: f64) {
        let (before, after, samples) = (self.sum_before, self.sum_after, self.samples);
        self.start_over();
        if samples == 0 || loudness(before / f64::from(samples)) < QUIETEST {
            return;
        }
        self.is_borrowed = false;
        let expected = before * 10f64.powf(change_db / 10.0);
        let share = self.count.next();
        self.expected += (expected - self.expected) * share;
        self.found += (after - self.found) * share;
        self.extra_db = ratio_db(self.found, self.expected);
    }
}

fn ratio_db(power: f64, reference: f64) -> f64 {
    let ratio = power / reference;
    if ratio.is_finite() {
        10.0 * ratio.max(1e-20).log10()
    } else {
        0.0
    }
}
