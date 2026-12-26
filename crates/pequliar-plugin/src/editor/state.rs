// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What a project remembers about the window. None of this changes the sound.
//!
//! Saved projects contain these fields by name, so renaming one resets it.

use pequliar_dsp::Version;
use serde::{Deserialize, Serialize};

use super::{DEFAULT_SIZE, analyzer::Source, edit::SavedValues, meter::Mode};
use crate::choices::Sound;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct UiState {
    pub size: [f32; 2],
    /// How far the graph reaches up and down, in dB.
    pub gain_range: f32,
    pub analyzer: AnalyzerSettings,
    /// Whether to draw what all bands together do to the phase.
    pub show_phase: bool,
    pub meter: Mode,
    pub show_meter: bool,
    /// Which of the two versions, A or B, is playing.
    pub b_is_active: bool,
    /// The settings of the version that isn't playing.
    pub other_version: Option<SavedValues>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AnalyzerSettings {
    pub show_input: bool,
    pub show_output: bool,
    /// The same for the two spectra when they aren't before and after, but for
    /// example mid and side.
    pub show_parts: [bool; 2],
    /// The distance between the top and the bottom of the graph, in dB.
    pub range: f32,
    /// Raises high frequencies, in dB per octave. Music gets quieter towards
    /// the top, so this makes a balanced mix look level.
    pub tilt: f32,
    /// In samples.
    pub window_size: usize,
    /// Every frequency shows the average over this part of an octave around it. 0 is off.
    pub smoothing: f32,
    /// How fast the picture falls after a loud moment, in dB per second.
    pub fall_rate: f32,
    /// What the user chose. If no band uses that sound any more, the graph shows the
    /// usual spectrum until one does again.
    pub source: Source,
    pub chosen_rate: Option<ChosenRate>,
}

/// A sample rate that the user chose for the graph. It only counts until the
/// project gets another one.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ChosenRate {
    pub rate: f32,
    pub project_rate: f32,
}

impl UiState {
    pub fn version(&self) -> Version {
        if self.b_is_active {
            Version::B
        } else {
            Version::A
        }
    }

    /// Whether the meter has to listen even while the window is closed.
    pub fn needs_whole_track(&self) -> bool {
        self.meter == Mode::Integrated
    }
}

impl AnalyzerSettings {
    /// The sample rate that the graph is for. It reaches up to half of this, in
    /// Hz, because audio with this rate can't hold higher frequencies.
    pub fn graph_rate(&self, project_rate: f32) -> f32 {
        self.chosen_rate
            .filter(|chosen| chosen.project_rate == project_rate)
            .map_or(project_rate, |chosen| chosen.rate)
    }

    /// What to show now, given the sounds that bands react to.
    pub fn source(&self, auxiliary: &[Sound]) -> Source {
        match self.source {
            Source::Tracks(sound) if !auxiliary.contains(&sound) => Source::Full,
            source => source,
        }
    }

    /// Which of the two spectra of `source` to show.
    pub fn shown(&mut self, source: Source) -> [&mut bool; 2] {
        if source.is_before_and_after() {
            [&mut self.show_input, &mut self.show_output]
        } else {
            self.show_parts.each_mut()
        }
    }
}

impl Default for UiState {
    fn default() -> Self {
        Self {
            size: DEFAULT_SIZE,
            gain_range: 12.0,
            analyzer: Default::default(),
            show_phase: false,
            meter: Default::default(),
            show_meter: true,
            b_is_active: false,
            other_version: None,
        }
    }
}

impl Default for AnalyzerSettings {
    fn default() -> Self {
        Self {
            show_input: true,
            show_output: true,
            show_parts: [true, true],
            range: 90.0,
            tilt: 4.5,
            window_size: 4_096,
            smoothing: 0.0,
            fall_rate: 40.0,
            source: Source::Full,
            chosen_rate: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::analyzer::SMOOTHING_WIDTHS;

    #[test]
    fn a_project_keeps_the_exact_smoothing() {
        // Otherwise, the settings wouldn't show which one is chosen.
        for (smoothing, name) in SMOOTHING_WIDTHS {
            let settings = AnalyzerSettings {
                smoothing,
                ..Default::default()
            };
            let saved = serde_json::to_string(&settings).unwrap();
            let settings: AnalyzerSettings = serde_json::from_str(&saved).unwrap();
            assert_eq!(settings.smoothing, smoothing, "{name}");
        }
    }

    #[test]
    fn another_track_is_shown_while_a_band_reacts_to_it() {
        let mut settings = AnalyzerSettings {
            source: Source::Tracks(Sound::Channels34),
            ..Default::default()
        };
        assert_eq!(settings.source(&[]), Source::Full);
        assert_eq!(settings.source(&[Sound::Channel3]), Source::Full);
        assert_eq!(settings.source(&[Sound::Channels34]), settings.source);
        settings.source = Source::Left;
        assert_eq!(settings.source(&[Sound::Channels34]), Source::Left);
    }
}
