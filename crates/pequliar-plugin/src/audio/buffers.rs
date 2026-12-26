// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Turns the buffers of the DAW, which have one list of samples per channel, into frames
//! with a left and a right sample, and back.

use pequliar_dsp::Placement;

use crate::{choices::Sound, params::AUXILIARY_COUNT};

/// The most frames that the engine processes in one go.
pub const MAX_FRAMES: usize = 64;

/// Some samples from every auxiliary input.
pub type Auxiliary = [[[f64; 2]; MAX_FRAMES]; AUXILIARY_COUNT];
pub const NO_AUXILIARY: Auxiliary = [[[0.0; 2]; MAX_FRAMES]; AUXILIARY_COUNT];

/// A sample louder than this isn't sound, but a mistake of another plugin. It is about 180 dB
/// above full scale.
const LOUDEST: f32 = 1e9;

/// Fills `frames` with the samples from `start` on. A mono track counts as two equal
/// channels, and an input without channels as silence.
pub fn read(channels: &[&mut [f32]], start: usize, frames: &mut [[f64; 2]]) {
    let (Some(left), Some(right)) = (channels.first(), channels.last()) else {
        frames.fill([0.0; 2]);
        return;
    };
    // Not even infinity is smaller than itself, and NaN isn't smaller than anything. One of
    // these would stay in the filters forever.
    let clean = |sample: f32| if sample.abs() < LOUDEST { sample } else { 0.0 };
    let samples = left[start..].iter().zip(&right[start..]);
    for (frame, (left, right)) in frames.iter_mut().zip(samples) {
        *frame = [clean(*left).into(), clean(*right).into()];
    }
}

/// The opposite of [`read`].
pub fn write(frames: &[[f64; 2]], channels: &mut [&mut [f32]], start: usize) {
    for (side, channel) in channels.iter_mut().enumerate().take(2) {
        for (sample, frame) in channel[start..].iter_mut().zip(frames) {
            *sample = frame[side] as f32;
        }
    }
}

/// Picks one of the sounds that a dynamic band can react to.
pub fn pick(sound: Sound, track: &[[f64; 2]], auxiliary: &Auxiliary) -> [[f64; 2]; MAX_FRAMES] {
    let mut picked = [[0.0; 2]; MAX_FRAMES];
    for (n, (picked, frame)) in picked.iter_mut().zip(track).enumerate() {
        *picked = sound.pick(*frame, auxiliary.each_ref().map(|input| input[n]));
    }
    picked
}

/// Lets the user hear a part of a stereo signal on both sides.
pub fn solo(placement: Placement, [left, right]: [f64; 2]) -> [f64; 2] {
    match placement {
        Placement::Stereo => [left, right],
        Placement::Left => [left; 2],
        Placement::Right => [right; 2],
        Placement::Mid => [(left + right) / 2.0; 2],
        Placement::Side => [(left - right) / 2.0; 2],
    }
}

/// The loudest sample of each channel.
pub fn peaks(frames: &[[f64; 2]]) -> [f32; 2] {
    let louder = |[left, right]: [f64; 2], frame: &[f64; 2]| {
        [left.max(frame[0].abs()), right.max(frame[1].abs())]
    };
    frames.iter().fold([0.0; 2], louder).map(|peak| peak as f32)
}
