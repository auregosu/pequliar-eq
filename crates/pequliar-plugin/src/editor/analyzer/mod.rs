// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The two spectra behind the curves: what they show, and how they follow the sound.

use egui::Ui;

use super::state::AnalyzerSettings;
use crate::{choices::Sound, shared::Shared};
use source::Compared;

mod menu;
mod smoothing;
mod source;
mod spectrum;

pub use smoothing::SMOOTHING_WIDTHS;
pub use source::Source;
pub use spectrum::{Spectrum, WINDOW_SIZES};

#[derive(Default)]
pub struct Analyzer {
    pub spectra: [Spectrum; 2],
    /// What the spectra show now.
    source: Source,
    pub is_frozen: bool,
    /// The sound of another track, while the graph shows one, and how much of it had been
    /// played when that started.
    auxiliary: Option<(Sound, usize)>,
}

impl Analyzer {
    pub fn source(&self) -> Source {
        self.source
    }

    /// Call this in every frame. `auxiliary` are the sounds from other tracks that it could
    /// show.
    pub fn update(
        &mut self,
        ui: &Ui,
        settings: &AnalyzerSettings,
        auxiliary: &[Sound],
        shared: &Shared,
    ) {
        if self.is_frozen {
            return;
        }
        self.source = settings.source(auxiliary);
        let sound = match self.source {
            Source::Tracks(sound) => Some(sound),
            _ => None,
        };
        if self.auxiliary.map(|(sound, _)| sound) != sound {
            self.auxiliary = sound.map(|sound| (sound, shared.auxiliary.written()));
            shared.show_auxiliary(sound);
        }

        let (input, output) = (&shared.input, &shared.output);
        let sounds = match self.source.compared() {
            Compared::BeforeAndAfter(parts) => [(input, parts), (output, parts)],
            Compared::Two(first, second) => [(output, first), (output, second)],
            Compared::Tracks(parts) => [(&shared.auxiliary, parts), (output, parts)],
        };
        let seconds = ui.input(|input| input.stable_dt).min(0.1);
        for (spectrum, (tap, parts)) in self.spectra.iter_mut().zip(sounds) {
            spectrum.update(tap, (self.source, parts), settings, seconds);
        }
        // Don't show the sound that was in there before.
        if let Some((_, start)) = self.auxiliary
            && !shared.auxiliary.is_new_since(start)
        {
            self.spectra[0] = Spectrum::default();
        }
    }
}
