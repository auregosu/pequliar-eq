// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! The choices that parameters offer. Like those, they are saved by id, so never
//! change an id that has been released.

use std::ops::RangeInclusive;

use nice_plug::prelude::*;
use pequliar_dsp::{Curve, Placement, Shape, Slope};
use serde::{Deserialize, Serialize};

use crate::params::AUXILIARY_COUNT;

/// How the bands are run.
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    #[id = "zero"]
    #[name = "Zero Latency"]
    ZeroLatency,
    #[id = "linear"]
    #[name = "Linear Phase"]
    Linear,
}

/// How many samples the impulse response for linear phase has at 44.1 and 48
/// kHz. It has more at higher rates.
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilterLength {
    #[id = "4096"]
    #[name = "4096 samples"]
    Samples4096,
    #[id = "8192"]
    #[name = "8192 samples"]
    Samples8192,
    #[id = "16384"]
    #[name = "16384 samples"]
    Samples16384,
    #[id = "32768"]
    #[name = "32768 samples"]
    Samples32768,
    #[id = "131072"]
    #[name = "131072 samples"]
    Samples131072,
}

impl FilterLength {
    pub fn samples(self) -> usize {
        match self {
            Self::Samples4096 => 4_096,
            Self::Samples8192 => 8_192,
            Self::Samples16384 => 16_384,
            Self::Samples32768 => 32_768,
            Self::Samples131072 => 131_072,
        }
    }
}

/// The sound that the gain of a dynamic band follows. The channels are counted as
/// in REAPER, where 1 and 2 are the track itself. The others can come from other
/// tracks.
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Sound {
    #[id = "track"]
    #[name = "This Track"]
    Track,
    #[id = "3+4"]
    #[name = "Channels 3+4"]
    // These existed for a while. Without them, the window forgets everything.
    #[serde(
        alias = "Channels56",
        alias = "Channel5",
        alias = "Channel6",
        alias = "Channels78",
        alias = "Channel7",
        alias = "Channel8"
    )]
    Channels34,
    #[id = "3"]
    #[name = "Channel 3"]
    Channel3,
    #[id = "4"]
    #[name = "Channel 4"]
    Channel4,
}

impl Sound {
    /// Those that can come from other tracks.
    pub const AUXILIARY: [Self; 3 * AUXILIARY_COUNT] =
        [Self::Channels34, Self::Channel3, Self::Channel4];

    pub fn channels(self) -> RangeInclusive<usize> {
        match self {
            Self::Track => 1..=2,
            Self::Channels34 => 3..=4,
            Self::Channel3 => 3..=3,
            Self::Channel4 => 4..=4,
        }
    }

    pub fn is_single(self) -> bool {
        self.channels().count() == 1
    }

    /// Which auxiliary input of the plugin has it. `None` for the track itself.
    pub fn auxiliary(self) -> Option<usize> {
        ((self.channels().start() - 1) / 2).checked_sub(1)
    }

    /// Picks it from what all inputs play at one moment. A single channel counts
    /// as two equal ones.
    pub fn pick(self, track: [f64; 2], auxiliary: [[f64; 2]; AUXILIARY_COUNT]) -> [f64; 2] {
        let frame = self.auxiliary().map_or(track, |input| auxiliary[input]);
        if self.is_single() {
            [frame[(self.channels().start() - 1) % 2]; 2]
        } else {
            frame
        }
    }
}

/// Which part of the sound the gain of a dynamic band follows.
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum DetectorRange {
    /// The frequencies that the band changes.
    #[id = "band"]
    #[name = "Band Range"]
    Band,
    /// Those between `detector_low` and `detector_high`.
    #[id = "custom"]
    #[name = "Custom Range"]
    Custom,
    /// All of them.
    #[id = "full"]
    #[name = "Full Range"]
    Full,
}

/// Defines a list of choices for the DAW that mirrors one from the DSP crate,
/// which can't know about plugins.
macro_rules! choices {
    ($choice:ident => $dsp:ident { $($variant:ident: $id:literal, $name:literal;)+ }) => {
        #[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
        pub enum $choice {
            $(#[id = $id] #[name = $name] $variant,)+
        }

        impl From<$choice> for $dsp {
            fn from(choice: $choice) -> Self {
                match choice {
                    $($choice::$variant => Self::$variant,)+
                }
            }
        }
    };
}

choices!(ShapeChoice => Shape {
    Bell: "bell", "Bell";
    LowShelf: "low-shelf", "Low Shelf";
    LowCut: "low-cut", "Low Cut";
    HighShelf: "high-shelf", "High Shelf";
    HighCut: "high-cut", "High Cut";
    Notch: "notch", "Notch";
    BandPass: "band-pass", "Band Pass";
    TiltShelf: "tilt-shelf", "Tilt Shelf";
    FlatTilt: "flat-tilt", "Flat Tilt";
    AllPass: "all-pass", "All Pass";
});

choices!(SlopeChoice => Slope {
    Db6: "6", "6 dB/oct";
    Db12: "12", "12 dB/oct";
    Db24: "24", "24 dB/oct";
    Db36: "36", "36 dB/oct";
    Db48: "48", "48 dB/oct";
    Db72: "72", "72 dB/oct";
    Db96: "96", "96 dB/oct";
});

choices!(PlacementChoice => Placement {
    Stereo: "stereo", "Stereo";
    Left: "left", "Left";
    Right: "right", "Right";
    Mid: "mid", "Mid";
    Side: "side", "Side";
});

choices!(CurveChoice => Curve {
    Linear: "linear", "Linear";
    Smooth: "smooth", "Smooth";
});

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sound_is_picked_by_its_channels() {
        let auxiliary = [[3.0, 4.0]];
        for index in 0..Sound::variants().len() {
            let sound = Sound::from_index(index);
            let picked = sound.pick([1.0, 2.0], auxiliary);
            let ends = [*sound.channels().start(), *sound.channels().end()];
            assert_eq!(picked, ends.map(|channel| channel as f64), "{sound:?}");
        }
        assert_eq!(Sound::variants().len(), 1 + Sound::AUXILIARY.len());
    }
}
