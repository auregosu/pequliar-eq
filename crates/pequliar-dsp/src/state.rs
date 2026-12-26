// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the whole EQ does at one moment.

use arrayvec::ArrayVec;

use crate::{MAX_BANDS, band::BandSettings, dynamics::DynamicsSettings};

/// Everything that belongs together. With linear phase, all of it can be heard later than it
/// was set.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct EqState {
    pub version: Version,
    /// Whether the auto gain is on.
    pub has_auto_gain: bool,
    /// Those that do something, in the order in which they are applied.
    pub bands: ArrayVec<BandState, MAX_BANDS>,
}

/// The user can compare two versions of the EQ.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Version {
    #[default]
    A,
    B,
}

impl Version {
    pub fn other(self) -> Self {
        match self {
            Self::A => Self::B,
            Self::B => Self::A,
        }
    }
}

/// What a band does at one moment, while its gain may follow the sound.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BandState {
    /// Without the dynamics.
    pub settings: BandSettings,
    /// `None` if the gain doesn't follow the sound.
    pub dynamics: Option<DynamicsSettings>,
    /// How far the dynamics have moved the gain, in dB.
    pub dynamic_gain_db: f64,
}

impl BandState {
    /// The settings together with what the dynamics do.
    pub fn with_dynamics(&self) -> BandSettings {
        let mut settings = self.settings;
        settings.filter.gain_db += self.dynamic_gain_db;
        settings
    }
}
