// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! Everything the DAW can automate and save.

use std::sync::{Arc, Mutex};

use nice_plug::prelude::*;
use pequliar_dsp::{FilterSettings, Placement, Shape, Slope};

use crate::editor::UiState;

pub const BAND_COUNT: usize = 24;
pub const MIN_FREQUENCY: f32 = 10.0;
pub const MAX_FREQUENCY: f32 = 20_000.0;
/// Bands can lower the sound just as much, in dB.
pub const MAX_GAIN: f32 = 30.0;

// Saved projects and automation refer to parameters by id, and to choices such
// as "bell" by theirs. Never change one that has been released.

#[derive(Params)]
pub struct EqParams {
    #[persist = "ui"]
    pub ui: Arc<Mutex<UiState>>,

    #[id = "bypass"]
    pub bypass: BoolParam,
    #[id = "output"]
    pub output_gain: FloatParam,
    #[id = "invert"]
    pub invert_phase: BoolParam,

    // The ids inside get the band's number, such as "freq_1".
    #[nested(array, group = "Band")]
    pub bands: [BandParams; BAND_COUNT],
}

#[derive(Params)]
pub struct BandParams {
    /// Whether the band exists. Unused bands are not shown.
    #[id = "used"]
    pub used: BoolParam,
    /// Lets you hear the sound without the band, but keeps its settings.
    #[id = "on"]
    pub on: BoolParam,
    #[id = "shape"]
    pub shape: EnumParam<ShapeChoice>,
    #[id = "slope"]
    pub slope: EnumParam<SlopeChoice>,
    #[id = "place"]
    pub placement: EnumParam<PlacementChoice>,
    #[id = "freq"]
    pub frequency: FloatParam,
    #[id = "gain"]
    pub gain: FloatParam,
    #[id = "q"]
    pub q: FloatParam,
}

impl Default for EqParams {
    fn default() -> Self {
        Self {
            ui: Default::default(),
            bypass: BoolParam::new("Bypass", false).make_bypass(),
            output_gain: FloatParam::new(
                "Output Gain",
                0.0,
                FloatRange::Linear {
                    min: -36.0,
                    max: 36.0,
                },
            )
            .with_smoother(SmoothingStyle::Linear(20.0))
            .with_step_size(0.01)
            .with_unit(" dB"),
            invert_phase: BoolParam::new("Invert Phase", false),
            bands: std::array::from_fn(|index| BandParams::new(index + 1)),
        }
    }
}

impl BandParams {
    fn new(number: usize) -> Self {
        let name = |name: &str| format!("Band {number} {name}");
        // Smoothing spreads a knob movement over 20 ms. Without it, the sudden
        // jumps in the filter's settings can be heard as clicks.
        let smoothing = || SmoothingStyle::Logarithmic(20.0);
        Self {
            used: BoolParam::new(name("Used"), false),
            on: BoolParam::new(name("On"), true),
            shape: EnumParam::new(name("Shape"), ShapeChoice::Bell),
            slope: EnumParam::new(name("Slope"), SlopeChoice::Db12),
            placement: EnumParam::new(name("Placement"), PlacementChoice::Stereo),
            frequency: FloatParam::new(
                name("Frequency"),
                1_000.0,
                FloatRange::Skewed {
                    min: MIN_FREQUENCY,
                    max: MAX_FREQUENCY,
                    factor: FloatRange::skew_factor(-2.0),
                },
            )
            .with_smoother(smoothing())
            .with_value_to_string(formatters::v2s_f32_hz_then_khz(2))
            .with_string_to_value(Arc::new(read_frequency)),
            gain: FloatParam::new(
                name("Gain"),
                0.0,
                FloatRange::Linear {
                    min: -MAX_GAIN,
                    max: MAX_GAIN,
                },
            )
            // Decibels are already logarithmic, and can be zero or negative.
            .with_smoother(SmoothingStyle::Linear(20.0))
            .with_step_size(0.01)
            .with_unit(" dB"),
            q: FloatParam::new(
                name("Q"),
                1.0,
                FloatRange::Skewed {
                    min: 0.025,
                    max: 40.0,
                    factor: FloatRange::skew_factor(-2.5),
                },
            )
            .with_smoother(smoothing())
            .with_value_to_string(formatters::v2s_f32_rounded(3)),
        }
    }

    pub fn is_active(&self) -> bool {
        self.used.value() && self.on.value()
    }

    pub fn filter_shape(&self) -> Shape {
        self.shape.value().into()
    }

    /// The filter to draw: where the knobs are now, without smoothing.
    pub fn target(&self) -> FilterSettings {
        self.settings(self.frequency.value(), self.gain.value(), self.q.value())
    }

    /// The filter to hear, `samples` after the last call.
    pub fn advance(&self, samples: u32) -> FilterSettings {
        let advance = |param: &FloatParam| {
            if param.smoothed.is_smoothing() {
                param.smoothed.next_step(samples)
            } else {
                param.smoothed.previous_value()
            }
        };
        self.settings(
            advance(&self.frequency),
            advance(&self.gain),
            advance(&self.q),
        )
    }

    fn settings(&self, frequency: f32, gain: f32, q: f32) -> FilterSettings {
        FilterSettings {
            shape: self.filter_shape(),
            slope: self.slope.value().into(),
            frequency: f64::from(frequency),
            gain_db: f64::from(gain),
            q: f64::from(q),
        }
    }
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

/// Reads "440", "440 Hz", "3 kHz", "3k" and note names such as "A4".
fn read_frequency(text: &str) -> Option<f32> {
    let read = formatters::s2v_f32_hz_then_khz();
    match text.trim_end().strip_suffix(['k', 'K']) {
        Some(number) => read(&format!("{number} kHz")),
        None => read(text),
    }
}
