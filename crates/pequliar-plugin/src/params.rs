// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! Everything the DAW can automate and save.

use std::sync::{Arc, Mutex};

use nice_plug::{plugin::ParamValue, prelude::*};
use pequliar_dsp::{DynamicsSettings, FilterSettings, FrequencyRange, Placement, Shape};

use crate::{
    choices::{
        CurveChoice, DetectorRange, FilterLength, Phase, PlacementChoice, ShapeChoice, SlopeChoice,
        Sound,
    },
    editor::UiState,
    linear::LONGEST_WITH_DYNAMICS,
};

pub const BAND_COUNT: usize = 24;
pub const MIN_FREQUENCY: f32 = 10.0;
pub const MAX_FREQUENCY: f32 = 20_000.0;
/// Bands can lower the sound just as much, in dB.
pub const MAX_GAIN: f32 = 30.0;

/// In percent.
const MAX_SCALE: f32 = 200.0;

/// How many stereo sounds from other tracks the plugin can take.
pub const AUXILIARY_COUNT: usize = 1;

pub const MIN_THRESHOLD: f32 = -80.0;
pub const MAX_THRESHOLD: f32 = 0.0;
// The attack and release choose a time by themselves at the top of their range.
/// In milliseconds.
const AUTO_ATTACK: f32 = 250.0;
/// In milliseconds.
const AUTO_RELEASE: f32 = 2_500.0;

// Saved projects and automation refer to parameters by id, so never change one that
// has been released. Some DAWs may also count them, so new ones go at the end.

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
    /// Makes up for what the bands do to the loudness.
    #[id = "auto_gain"]
    pub auto_gain: BoolParam,
    /// How strong all bands are, in percent. Their own settings stay the same.
    #[id = "scale"]
    pub scale: FloatParam,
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
    /// The frequencies that the gain follows.
    #[id = "det_range"]
    pub detector_range: EnumParam<DetectorRange>,
    #[id = "trig_low"]
    pub detector_low: FloatParam,
    #[id = "trig_high"]
    pub detector_high: FloatParam,
}

impl Default for EqParams {
    fn default() -> Self {
        let bands = std::array::from_fn(|index| BandParams::new(index + 1));
        Self {
            ui: Default::default(),
            // Not `make_bypass`: that makes it the DAW's own bypass button, and
            // REAPER then turns it off again as soon as it is turned on here.
            bypass: BoolParam::new("Bypass", false),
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
            auto_gain: BoolParam::new("Auto Gain", false),
            scale: FloatParam::new(
                "Scale",
                100.0,
                FloatRange::Linear {
                    min: 0.0,
                    max: MAX_SCALE,
                },
            )
            .with_smoother(SmoothingStyle::Linear(20.0))
            .with_step_size(1.0)
            .with_value_to_string(formatters::v2s_f32_rounded(0))
            .with_unit("%"),
        }
    }
}

impl EqParams {
    /// The number of one of these bands, starting from 0.
    pub fn index_of(&self, band: &BandParams) -> usize {
        let is_same = |other: &BandParams| std::ptr::eq(other, band);
        self.bands.iter().position(is_same).unwrap_or_default()
    }

    /// The sounds from other tracks that dynamic bands react to.
    pub fn auxiliary_sounds(&self) -> Vec<Sound> {
        let mut sounds = Sound::AUXILIARY.to_vec();
        sounds.retain(|sound| {
            self.bands.iter().any(|band| {
                band.used.value() && band.is_dynamic() && band.dynamics.sound.value() == *sound
            })
        });
        sounds
    }

    /// The length of the impulse response for linear phase, or `None` for
    /// zero latency.
    pub fn linear_length(&self) -> Option<usize> {
        match self.phase.value() {
            Phase::ZeroLatency => None,
            Phase::Linear => Some(self.filter_length.value().samples()),
        }
    }

    /// How strong the bands should be drawn, as a multiplier.
    pub fn scale_factor(&self) -> f32 {
        self.scale.value() / 100.0
    }

    /// How strong they should be heard, `samples` after the last call.
    pub fn advance_scale(&self, samples: u32) -> f64 {
        f64::from(advance(&self.scale, samples)) / 100.0
    }

    /// Whether anything that can be heard is changing right now, or could change at
    /// any time because it follows the sound.
    pub fn is_moving(&self) -> bool {
        let is_moving = |band: &BandParams| band.is_active() && band.is_moving();
        [&self.output_gain, &self.scale]
            .iter()
            .any(|param| param.smoothed.is_smoothing())
            || self.bands.iter().any(is_moving)
    }

    /// Lets every parameter arrive at once where it was going.
    pub fn finish_moving(&self) {
        finish(&self.output_gain);
        finish(&self.scale);
        self.bands.iter().for_each(BandParams::finish_moving);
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

    fn is_moving(&self) -> bool {
        self.is_dynamic() || self.smoothed().iter().any(|p| p.smoothed.is_smoothing())
    }

    /// Lets every parameter arrive at once where it was going.
    pub fn finish_moving(&self) {
        self.smoothed().into_iter().for_each(finish);
    }

    fn smoothed(&self) -> [&FloatParam; 4] {
        [&self.frequency, &self.gain, &self.q, &self.dynamics.range]
    }

    pub fn filter_shape(&self) -> Shape {
        self.shape.value().into()
    }

    /// The filter to draw: where the knobs are now, without smoothing. All bands
    /// share a scale, so that isn't included here.
    pub fn target(&self) -> FilterSettings {
        self.settings(self.frequency.value(), self.gain.value(), self.q.value())
    }

    /// The filter to hear, `samples` after the last call, without its dynamics and
    /// without the scale.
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
    pub fn detected_range(&self, filter: &FilterSettings) -> FrequencyRange {
        match self.dynamics.detector_range.value() {
            DetectorRange::Band => return filter.range(),
            DetectorRange::Full => return FrequencyRange::FULL,
            DetectorRange::Custom => {}
        }
        let ends = [&self.dynamics.detector_low, &self.dynamics.detector_high];
        let [one, other] = ends.map(|end| f64::from(end.value()));
        FrequencyRange {
            low: one.min(other),
            high: one.max(other),
        }
    }

    /// The part of the sound that the gain follows.
    pub fn detected_placement(&self) -> Placement {
        let sound = self.dynamics.sound.value();
        let is_full = self.dynamics.detector_range.value() == DetectorRange::Full;
        // One channel has no sides. And the full sound of another track means all
        // of it: a band on the side should also react to a kick in the middle.
        if sound.is_single() || is_full && sound != Sound::Track {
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
            detector: self.detected_range(filter),
            placement: self.detected_placement(),
        })
    }

    fn settings(&self, frequency: f32, gain: f32, q: f32) -> FilterSettings {
        FilterSettings {
            shape: self.filter_shape(),
            slope: self.slope.value().into(),
            frequency: f64::from(frequency),
            gain_db: f64::from(gain),
            q: f64::from(q),
            scale: 1.0,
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
            detector_range: EnumParam::new(name("Detector Range"), DetectorRange::Band),
            detector_low: frequency(name("Custom Range Low"), 500.0),
            detector_high: frequency(name("Custom Range High"), 2_000.0),
        }
    }

    /// Both thresholds, the lower one first. Automation could turn them around.
    pub fn thresholds(&self) -> [f32; 2] {
        let [one, other] = [self.min_threshold.value(), self.max_threshold.value()];
        [one.min(other), one.max(other)]
    }
}

fn finish(param: &FloatParam) {
    param.smoothed.reset(param.value());
}

/// The value of a parameter `samples` after the last call.
pub fn advance(param: &FloatParam, samples: u32) -> f32 {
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

/// Brings a saved project up to date before it is loaded.
pub fn update_state(state: &mut PluginState) {
    for number in 1..=BAND_COUNT {
        // This was a switch until the detector got a third range.
        let was_custom = state.params.remove(&format!("custom_{number}"));
        if matches!(was_custom, Some(ParamValue::Bool(true))) {
            let custom = ParamValue::String("custom".to_owned());
            state.params.insert(format!("det_range_{number}"), custom);
        }
    }
}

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
        let newest = ["phase", "length", "auto_gain", "scale"];
        assert_eq!(ids[ids.len() - newest.len()..], newest);
    }

    #[test]
    fn old_projects_keep_their_custom_ranges() {
        let params = [("custom_1", true), ("custom_2", false)]
            .map(|(id, is_on)| (id.to_owned(), ParamValue::Bool(is_on)));
        let mut state = PluginState {
            version: String::new(),
            params: params.into(),
            fields: Default::default(),
        };
        update_state(&mut state);
        let saved: Vec<&String> = state.params.keys().collect();
        assert_eq!(saved, ["det_range_1"]);
        let ParamValue::String(range) = &state.params["det_range_1"] else {
            panic!("not saved as a choice");
        };
        assert_eq!(DetectorRange::ids().unwrap()[1], range);
    }

    /// REAPER would turn its own bypass off again.
    #[test]
    fn the_daw_leaves_the_bypass_alone() {
        let flags = EqParams::default().bypass.flags();
        assert!(!flags.contains(ParamFlags::BYPASS));
    }
}
