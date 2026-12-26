// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Makes a jagged spectrum smoother, by the same amount for the ear at all frequencies.
//!
//! Every frequency gets the average power of those around it, up to a fixed part of an octave
//! away. This is called fractional-octave smoothing. An octave is few Hz wide at low
//! frequencies and thousands at high ones, so this calms the treble and still keeps low notes
//! apart. A shorter FFT window can't do that, because it blurs all frequencies by the same
//! number of Hz.
//!
//! The idea is described in Hatziantoniou and Mourjopoulos, "Generalized Fractional-Octave
//! Smoothing of Audio and Acoustic Responses":
//! <https://aes.org/publications/elibrary-page/?id=12070>

/// The parts of an octave that the user can choose, and their names.
pub const SMOOTHING_WIDTHS: [(f32, &str); 7] = [
    (0.0, "Off"),
    (1.0 / 24.0, "1/24"),
    (1.0 / 12.0, "1/12"),
    (1.0 / 6.0, "1/6"),
    (1.0 / 3.0, "1/3"),
    (1.0 / 2.0, "1/2"),
    (1.0, "1"),
];

/// How often to take the average. A single one turns a note into a block with steep sides,
/// but several in a row come close to a bell-shaped curve.
const PASSES: usize = 3;

#[derive(Default)]
pub struct Smoothing {
    /// The power of all bins before each one, and of all together at the end.
    sums: Vec<f64>,
}

impl Smoothing {
    /// `power` has evenly spaced frequencies from zero on. `width` is in octaves.
    pub fn apply(&mut self, power: &mut [f32], width: f32) {
        if width <= 0.0 {
            return;
        }
        // Several averages in a row reach further than one, by the square root of their number.
        let width = f64::from(width) / (PASSES as f64).sqrt();
        let reach = 2.0_f64.powf(width / 2.0);
        for _ in 0..PASSES {
            self.average(power, reach);
        }
    }

    /// Averages from each frequency divided by `reach` to the same one times `reach`.
    ///
    /// The power between two frequencies is the difference of two sums, so this takes equally
    /// long for every width.
    fn average(&mut self, power: &mut [f32], reach: f64) {
        self.sums.clear();
        self.sums.push(0.0);
        let mut sum = 0.0;
        self.sums.extend(power.iter().map(|power| {
            sum += f64::from(*power);
            sum
        }));

        // Each bin reaches half a bin to both sides, and its power is spread evenly over that.
        let last = power.len() - 1;
        let end = last as f64 + 0.5;
        let sum_below = |position: f64| {
            let position = position + 0.5;
            let bin = (position as usize).min(last);
            let [before, after] = [self.sums[bin], self.sums[bin + 1]];
            before + (after - before) * (position - bin as f64)
        };
        // The first bin is 0 Hz, which has no octave around it.
        for (bin, power) in power.iter_mut().enumerate().skip(1) {
            let from = bin as f64 / reach;
            let to = (bin as f64 * reach).min(end);
            *power = ((sum_below(to) - sum_below(from)) / (to - from)) as f32;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BINS: usize = 2_049;

    /// The smoothed power, which is this function of the number of the bin before.
    fn smoothed(width: f32, power: impl Fn(usize) -> f32) -> Vec<f32> {
        let mut power: Vec<f32> = (0..BINS).map(power).collect();
        Smoothing::default().apply(&mut power, width);
        power
    }

    #[test]
    fn a_smooth_spectrum_stays_as_it_is() {
        // Falls by 4.5 dB per octave, like a lot of music.
        let music = |bin: usize| (bin.max(1) as f32).powf(-1.5);
        for (width, name) in SMOOTHING_WIDTHS {
            let smoothed = smoothed(width, music);
            // Near the end, there is nothing above to average with.
            for (bin, power) in smoothed.iter().enumerate().take(BINS / 2) {
                let change = 10.0 * (power / music(bin)).log10();
                assert!(change.abs() < 0.2, "{name}, bin {bin}: {change} dB");
            }
        }
    }

    #[test]
    fn a_note_gets_equally_wide_at_all_frequencies() {
        for (width, name) in &SMOOTHING_WIDTHS[3..] {
            for note in [200, 1_000] {
                let smoothed = smoothed(*width, |bin| if bin == note { 1.0 } else { 0.0 });
                let half = smoothed.iter().copied().fold(0.0, f32::max) / 2.0;
                let first = smoothed.iter().position(|power| *power > half).unwrap();
                let last = smoothed.iter().rposition(|power| *power > half).unwrap();
                // A bell-shaped curve that spreads as far as an even average over the whole
                // width is this wide at half of its height.
                let expected = 0.68 * width;
                let octaves = (last as f32 / first as f32).log2();
                let error = octaves / expected - 1.0;
                assert!(error.abs() < 0.1, "{name}, note {note}: {octaves} octaves");
            }
        }
    }

    #[test]
    fn low_notes_stay_apart() {
        // Every other bin is empty. A third of an octave is less than one bin here.
        let notes = |bin: usize| (bin % 2) as f32;
        let smoothed = smoothed(1.0 / 3.0, notes);
        for (bin, power) in smoothed.iter().enumerate().take(7) {
            assert!((power - notes(bin)).abs() < 1e-6, "bin {bin}");
        }
        assert!((smoothed[1_000] - 0.5).abs() < 0.01);
    }
}
