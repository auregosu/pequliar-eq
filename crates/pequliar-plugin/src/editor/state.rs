// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! What a project remembers about the window. None of this changes the sound.
//!
//! Saved projects contain these fields by name, so renaming one resets it.

use serde::{Deserialize, Serialize};

use super::{
    DEFAULT_SIZE,
    edit::SavedValues,
    meter::Mode,
    spectrum::{Compared, Source},
};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct UiState {
    pub size: [f32; 2],
    /// How far the graph reaches up and down, in dB.
    pub gain_range: f32,
    pub analyzer: AnalyzerSettings,
    pub meter: Mode,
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
    /// The same for the two spectra when they are parts of the sound, such as
    /// mid and side.
    pub show_parts: [bool; 2],
    /// The distance between the top and the bottom of the graph, in dB.
    pub range: f32,
    /// Raises high frequencies, in dB per octave. Music gets quieter towards
    /// the top, so this makes a balanced mix look level.
    pub tilt: f32,
    /// In samples.
    pub window_size: usize,
    /// How fast the picture falls after a loud moment, in dB per second.
    pub fall_rate: f32,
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

impl AnalyzerSettings {
    /// The sample rate that the graph is for. It reaches up to half of this, in
    /// Hz, because audio with this rate can't hold higher frequencies.
    pub fn graph_rate(&self, project_rate: f32) -> f32 {
        self.chosen_rate
            .filter(|chosen| chosen.project_rate == project_rate)
            .map_or(project_rate, |chosen| chosen.rate)
    }

    /// Which of the two spectra to show.
    pub fn shown(&mut self) -> [&mut bool; 2] {
        match self.source.compared() {
            Compared::BeforeAndAfter(_) => [&mut self.show_input, &mut self.show_output],
            Compared::Two(..) => self.show_parts.each_mut(),
        }
    }
}

impl Default for UiState {
    fn default() -> Self {
        Self {
            size: DEFAULT_SIZE,
            gain_range: 12.0,
            analyzer: Default::default(),
            meter: Default::default(),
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
            fall_rate: 40.0,
            source: Source::Full,
            chosen_rate: None,
        }
    }
}
