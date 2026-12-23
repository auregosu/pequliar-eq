// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! Everything the DAW can automate and save.

use std::{
    ops::RangeInclusive,
    sync::{Arc, Mutex},
};

use nice_plug::prelude::*;
use pequliar_dsp::{
    Curve, DynamicsSettings, FilterSettings, FrequencyRange, Placement, Shape, Slope,
};

use crate::{editor::UiState, linear::LONGEST_WITH_DYNAMICS};

pub const BAND_COUNT: usize = 24;
pub const MIN_FREQUENCY: f32 = 10.0;
pub const MAX_FREQUENCY: f32 = 20_000.0;
/// Bands can lower the sound just as much, in dB.
pub const MAX_GAIN: f32 = 30.0;

/// How many stereo sounds from other tracks the plugin can take.
pub const AUXILIARY_COUNT: usize = 3;

pub const MIN_THRESHOLD: f32 = -80.0;
pub const MAX_THRESHOLD: f32 = 0.0;
// The attack and release choose a time by themselves at the top of their range.
/// In milliseconds.
pub const AUTO_ATTACK: f32 = 250.0;
/// In milliseconds.
pub const AUTO_RELEASE: f32 = 2_500.0;

// Saved projects and automation refer to parameters by id, and to choices such
// as "bell" by theirs. Never change one that has been released. Some DAWs may
// also count them, so new ones go at the end.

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

    /// The same as in `bands`.
    #[nested(array, group = "Band")]
    dynamics: [Arc<DynamicsParams>; BAND_COUNT],
    #[id = "phase"]
    pub phase: EnumParam<Phase>,
    #[id = "length"]
    pub filter_length: EnumParam<FilterLength>,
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
    /// These come after all other parameters, so the DAW gets them from
    /// `EqParams`.
    pub dynamics: Arc<DynamicsParams>,
}

/// How the gain of a band follows the sound.
#[derive(Params)]
pub struct DynamicsParams {
    /// How far the gain moves at most. Zero for a normal band.
    #[id = "range"]
    pub range: FloatParam,
    #[id = "dyn_on"]
    pub on: BoolParam,
    /// Whether the thresholds follow the average level.
    #[id = "auto"]
    pub auto_thresholds: BoolParam,
    /// The level at which the gain starts to move.
    #[id = "thresh_min"]
    pub min_threshold: FloatParam,
    /// The level at which the gain has moved by the whole range.
    #[id = "thresh_max"]
    pub max_threshold: FloatParam,
    #[id = "curve"]
    pub curve: EnumParam<CurveChoice>,
    /// In milliseconds.
    #[id = "attack"]
    pub attack: FloatParam,
    /// In milliseconds.
    #[id = "release"]
    pub release: FloatParam,
    #[id = "sound"]
    pub sound: EnumParam<Sound>,
    /// Whether the gain follows other frequencies than those of the band.
    #[id = "custom"]
    pub custom_range: BoolParam,
    #[id = "trig_low"]
    pub trigger_low: FloatParam,
    #[id = "trig_high"]
    pub trigger_high: FloatParam,
}

impl Default for EqParams {
    fn default() -> Self {
        let bands = std::array::from_fn(|index| BandParams::new(index + 1));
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
            dynamics: std::array::from_fn(|index| bands[index].dynamics.clone()),
            bands,
            // Automating these would interrupt the sound at every change.
            phase: EnumParam::new("Phase", Phase::ZeroLatency).non_automatable(),
            filter_length: EnumParam::new("Filter Length", FilterLength::Samples8192)
                .non_automatable(),
        }
    }
}

impl EqParams {
    /// The length of the impulse response for linear phase, or `None` for
    /// zero latency.
    pub fn linear_length(&self) -> Option<usize> {
        match self.phase.value() {
            Phase::ZeroLatency => None,
            Phase::Linear => Some(self.filter_length.value().samples()),
        }
    }

    pub fn allows_dynamics(&self) -> bool {
        self.linear_length()
            .is_none_or(|length| length <= LONGEST_WITH_DYNAMICS)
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
            frequency: FloatParam::new(name("Frequency"), 1_000.0, frequencies())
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
            dynamics: Arc::new(DynamicsParams::new(number)),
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

    /// The filter to hear, `samples` after the last call, without its dynamics.
    pub fn advance(&self, samples: u32) -> FilterSettings {
        self.settings(
            advance(&self.frequency, samples),
            advance(&self.gain, samples),
            advance(&self.q, samples),
        )
    }

    /// Whether the gain can follow the sound, even if that is turned off now.
    pub fn is_dynamic(&self) -> bool {
        self.dynamics.range.value() != 0.0 && self.filter_shape().uses_gain()
    }

    /// The dynamic range, as far as the gain leaves space for it.
    pub fn dynamic_range(&self) -> f32 {
        limit_range(self.gain.value(), self.dynamics.range.value())
    }

    /// The frequencies that the gain follows.
    pub fn trigger(&self, filter: &FilterSettings) -> FrequencyRange {
        if !self.dynamics.custom_range.value() {
            return filter.range();
        }
        let ends = [&self.dynamics.trigger_low, &self.dynamics.trigger_high];
        let [one, other] = ends.map(|end| f64::from(end.value()));
        FrequencyRange {
            low: one.min(other),
            high: one.max(other),
        }
    }

    /// The part of the sound that the gain follows.
    pub fn trigger_placement(&self) -> Placement {
        if self.dynamics.sound.value().is_single() {
            // One channel has no sides.
            Placement::Stereo
        } else {
            self.placement.value().into()
        }
    }

    /// How the gain of `filter` follows the sound, `samples` after the last call.
    /// `None` if it doesn't.
    pub fn advance_dynamics(
        &self,
        filter: &FilterSettings,
        samples: u32,
    ) -> Option<DynamicsSettings> {
        let params = &self.dynamics;
        let range = advance(&params.range, samples);
        if range == 0.0 || !params.on.value() || !filter.shape.uses_gain() {
            return None;
        }
        let unless_auto = |param: &FloatParam, auto: f32| {
            let value = param.value();
            (value < auto).then_some(f64::from(value))
        };
        let seconds = |milliseconds: f64| milliseconds / 1_000.0;
        Some(DynamicsSettings {
            range_db: limit_range(filter.gain_db as f32, range).into(),
            thresholds_db: (!params.auto_thresholds.value())
                .then(|| params.thresholds().map(f64::from)),
            curve: params.curve.value().into(),
            attack: unless_auto(&params.attack, AUTO_ATTACK).map(seconds),
            release: unless_auto(&params.release, AUTO_RELEASE).map(seconds),
            trigger: self.trigger(filter),
            placement: self.trigger_placement(),
        })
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

impl DynamicsParams {
    fn new(number: usize) -> Self {
        let name = |name: &str| format!("Band {number} {name}");
        let time = |name, shortest, auto| {
            let range = FloatRange::Skewed {
                min: shortest,
                max: auto,
                factor: FloatRange::skew_factor(-2.0),
            };
            FloatParam::new(name, auto, range)
                .with_value_to_string(Arc::new(move |value| match value {
                    _ if value >= auto => "Auto".to_owned(),
                    ..10.0 => format!("{value:.1} ms"),
                    ..1_000.0 => format!("{value:.0} ms"),
                    _ => format!("{:.2} s", value / 1_000.0),
                }))
                .with_string_to_value(Arc::new(move |text| read_time(text, auto)))
        };
        let threshold = |name, default| {
            let range = FloatRange::Linear {
                min: MIN_THRESHOLD,
                max: MAX_THRESHOLD,
            };
            FloatParam::new(name, default, range)
                .with_step_size(0.01)
                .with_value_to_string(formatters::v2s_f32_rounded(1))
                .with_unit(" dB")
        };
        let frequency = |name, default| {
            FloatParam::new(name, default, frequencies())
                .with_value_to_string(formatters::v2s_f32_hz_then_khz(2))
                .with_string_to_value(Arc::new(read_frequency))
        };
        Self {
            range: FloatParam::new(
                name("Dynamic Range"),
                0.0,
                FloatRange::Linear {
                    min: -MAX_GAIN,
                    max: MAX_GAIN,
                },
            )
            .with_smoother(SmoothingStyle::Linear(20.0))
            .with_step_size(0.01)
            .with_unit(" dB"),
            on: BoolParam::new(name("Dynamics On"), true),
            auto_thresholds: BoolParam::new(name("Auto Thresholds"), true),
            min_threshold: threshold(name("Min Threshold"), -40.0),
            max_threshold: threshold(name("Max Threshold"), -20.0),
            curve: EnumParam::new(name("Curve"), CurveChoice::Linear),
            attack: time(name("Attack"), 0.1, AUTO_ATTACK),
            release: time(name("Release"), 5.0, AUTO_RELEASE),
            sound: EnumParam::new(name("Detector Sound"), Sound::Track),
            custom_range: BoolParam::new(name("Custom Range"), false),
            trigger_low: frequency(name("Custom Range Low"), 500.0),
            trigger_high: frequency(name("Custom Range High"), 2_000.0),
        }
    }
}

impl DynamicsParams {
    /// Both thresholds, the lower one first. Automation could turn them around.
    pub fn thresholds(&self) -> [f32; 2] {
        let [one, other] = [self.min_threshold.value(), self.max_threshold.value()];
        [one.min(other), one.max(other)]
    }
}

/// The value of a parameter `samples` after the last call.
fn advance(param: &FloatParam, samples: u32) -> f32 {
    if param.smoothed.is_smoothing() {
        param.smoothed.next_step(samples)
    } else {
        param.smoothed.previous_value()
    }
}

/// Keeps the gain within its limits at both ends of the dynamic range.
fn limit_range(gain: f32, range: f32) -> f32 {
    (gain + range).clamp(-MAX_GAIN, MAX_GAIN) - gain
}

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
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sound {
    #[id = "track"]
    #[name = "This Track"]
    Track,
    #[id = "3+4"]
    #[name = "Channels 3+4"]
    Channels34,
    #[id = "3"]
    #[name = "Channel 3"]
    Channel3,
    #[id = "4"]
    #[name = "Channel 4"]
    Channel4,
    #[id = "5+6"]
    #[name = "Channels 5+6"]
    Channels56,
    #[id = "5"]
    #[name = "Channel 5"]
    Channel5,
    #[id = "6"]
    #[name = "Channel 6"]
    Channel6,
    #[id = "7+8"]
    #[name = "Channels 7+8"]
    Channels78,
    #[id = "7"]
    #[name = "Channel 7"]
    Channel7,
    #[id = "8"]
    #[name = "Channel 8"]
    Channel8,
}

impl Sound {
    /// Those that can come from other tracks.
    pub const AUXILIARY: [Self; 3 * AUXILIARY_COUNT] = [
        Self::Channels34,
        Self::Channel3,
        Self::Channel4,
        Self::Channels56,
        Self::Channel5,
        Self::Channel6,
        Self::Channels78,
        Self::Channel7,
        Self::Channel8,
    ];

    pub fn channels(self) -> RangeInclusive<usize> {
        match self {
            Self::Track => 1..=2,
            Self::Channels34 => 3..=4,
            Self::Channel3 => 3..=3,
            Self::Channel4 => 4..=4,
            Self::Channels56 => 5..=6,
            Self::Channel5 => 5..=5,
            Self::Channel6 => 6..=6,
            Self::Channels78 => 7..=8,
            Self::Channel7 => 7..=7,
            Self::Channel8 => 8..=8,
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

fn frequencies() -> FloatRange {
    FloatRange::Skewed {
        min: MIN_FREQUENCY,
        max: MAX_FREQUENCY,
        factor: FloatRange::skew_factor(-2.0),
    }
}

fn read_auto(text: &str, auto: f32) -> Option<f32> {
    text.trim().eq_ignore_ascii_case("auto").then_some(auto)
}

/// Reads "20", "20 ms", "1.5 s" and "auto". The result is in milliseconds.
fn read_time(text: &str, auto: f32) -> Option<f32> {
    let text = text.trim().to_ascii_lowercase();
    let (number, unit) = match text.strip_suffix("ms") {
        Some(number) => (number, 1.0),
        None => match text.strip_suffix('s') {
            Some(number) => (number, 1_000.0),
            None => (text.as_str(), 1.0),
        },
    };
    let read = || number.trim_end().parse::<f32>().ok();
    read_auto(&text, auto).or_else(|| read().map(|number| number * unit))
}

/// Reads "440", "440 Hz", "3 kHz", "3k" and note names such as "A4".
fn read_frequency(text: &str) -> Option<f32> {
    let read = formatters::s2v_f32_hz_then_khz();
    match text.trim_end().strip_suffix(['k', 'K']) {
        Some(number) => read(&format!("{number} kHz")),
        None => read(text),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_can_be_typed_in_several_ways() {
        for (text, time) in [
            ("20", 20.0),
            ("20ms", 20.0),
            ("1.5 s", 1_500.0),
            ("Auto", 250.0),
        ] {
            assert_eq!(read_time(text, 250.0), Some(time), "{text}");
        }
        assert_eq!(read_time("fast", 250.0), None);
    }

    #[test]
    fn a_sound_is_picked_by_its_channels() {
        let auxiliary = [[3.0, 4.0], [5.0, 6.0], [7.0, 8.0]];
        for index in 0..Sound::variants().len() {
            let sound = Sound::from_index(index);
            let picked = sound.pick([1.0, 2.0], auxiliary);
            let ends = [*sound.channels().start(), *sound.channels().end()];
            assert_eq!(picked, ends.map(|channel| channel as f64), "{sound:?}");
        }
        assert_eq!(Sound::variants().len(), 1 + Sound::AUXILIARY.len());
    }

    /// Automation in old projects may depend on it.
    #[test]
    fn new_parameters_come_after_the_old_ones() {
        let ids: Vec<String> = EqParams::default()
            .param_map()
            .into_iter()
            .map(|(id, ..)| id)
            .collect();
        // Three for the whole EQ and eight for each band.
        let old = 3 + 8 * BAND_COUNT;
        assert_eq!(ids[..5], ["bypass", "output", "invert", "used_1", "on_1"]);
        assert_eq!(ids[old - 1], "q_24");
        assert_eq!(ids[old], "range_1");
        assert_eq!(ids.last().map(String::as_str), Some("length"));
    }
}
