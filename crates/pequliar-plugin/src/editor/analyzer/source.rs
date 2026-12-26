// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the spectra can show.

use serde::{Deserialize, Serialize};

use crate::choices::Sound;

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
    Side,
    LeftAndRight,
    MidAndSide,
    /// Another track, which plays this sound, and the track of the plugin.
    Tracks(Sound),
}

pub enum Compared {
    /// The same parts before and after the EQ.
    BeforeAndAfter(Parts),
    /// Two parts of the sound after the EQ.
    Two(Parts, Parts),
    /// Another track, and this one after the EQ.
    Tracks(Parts),
}

impl Source {
    /// The choices that only need the track itself.
    pub const OWN: [Self; 6] = [
        Self::Full,
        Self::Left,
        Self::Right,
        Self::Side,
        Self::LeftAndRight,
        Self::MidAndSide,
    ];

    pub fn compared(self) -> Compared {
        match self {
            Self::Full => Compared::BeforeAndAfter(FULL),
            Self::Left => Compared::BeforeAndAfter(LEFT),
            Self::Right => Compared::BeforeAndAfter(RIGHT),
            Self::Side => Compared::BeforeAndAfter(SIDE),
            Self::LeftAndRight => Compared::Two(LEFT, RIGHT),
            Self::MidAndSide => Compared::Two(MID, SIDE),
            Self::Tracks(_) => Compared::Tracks(FULL),
        }
    }

    pub fn is_before_and_after(self) -> bool {
        matches!(self.compared(), Compared::BeforeAndAfter(_))
    }
}
