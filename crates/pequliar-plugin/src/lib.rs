// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Pequliar EQ as a plugin. The calculations with sound are in the crate `pequliar-dsp`.
//!
//! This file is where the DAW calls in. It connects:
//!
//! - `params.rs`: everything that the DAW can automate and save. `choices.rs` has the lists
//!   that some of these parameters offer.
//! - `audio/`: what happens on the audio thread.
//! - `editor/`: the window.
//! - `shared.rs`: what the audio thread and the window tell each other.
//! - `host/`: special questions to the DAW.
//! - `preferences.rs`: what the user wants in every project.
//! - `updates.rs`: looks for a newer version.
//! - `manual.rs`: the manual, for reading it offline.

use std::sync::Arc;

use nice_plug::prelude::*;

mod audio;
mod choices;
mod editor;
mod host;
mod manual;
mod params;
mod preferences;
mod shared;
#[cfg(test)]
mod tests;
mod updates;

use audio::{Engine, LinearMode};
use editor::EqEditor;
use host::Daw;
use params::{AUXILIARY_COUNT, EqParams};
use shared::{Shared, lock};

pub struct Pequliar {
    params: Arc<EqParams>,
    shared: Arc<Shared>,
    engine: Engine,
    /// The filter length that a background thread was last asked to prepare.
    prepared_length: Option<usize>,
    daw: Arc<Daw>,
}

/// What the plugin can do outside of the audio thread.
pub enum Task {
    /// Prepares linear phase, on a background thread.
    PrepareLinearMode,
    /// Asks the DAW which tracks send their sound here. Only on the main thread.
    AskForRouting,
    /// Looks for a newer version, on a background thread.
    LookForUpdate,
}

impl Default for Pequliar {
    fn default() -> Self {
        Self {
            params: Default::default(),
            shared: Default::default(),
            engine: Engine::new(48_000.0),
            prepared_length: None,
            // SAFETY: This is null, or a host that the DAW keeps alive longer than the
            // plugin.
            daw: Arc::new(unsafe { Daw::new(host::clap_host()) }),
        }
    }
}

impl Plugin for Pequliar {
    const NAME: &'static str = "Pequliar EQ";
    const VENDOR: &'static str = "auregosu";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    // The other inputs are for the sound of other tracks. In REAPER, they get
    // the channels from 3 on.
    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(2),
            main_output_channels: NonZeroU32::new(2),
            aux_input_ports: &[new_nonzero_u32(2); AUXILIARY_COUNT],
            ..AudioIOLayout::const_default()
        },
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(1),
            main_output_channels: NonZeroU32::new(1),
            aux_input_ports: &[new_nonzero_u32(1); AUXILIARY_COUNT],
            ..AudioIOLayout::const_default()
        },
    ];

    type Editor = EqEditor;
    type SysExMessage = ();
    type BackgroundTask = Task;

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        editor::create(self.params.clone(), self.shared.clone(), executor)
    }

    fn task_executor(&mut self) -> TaskExecutor<Self> {
        let (params, shared, daw) = (self.params.clone(), self.shared.clone(), self.daw.clone());
        Box::new(move |task| match task {
            Task::PrepareLinearMode => prepare_linear_mode(&params, &shared),
            Task::AskForRouting => {
                // SAFETY: `editor` sends this to the main thread, and there is no editor
                // before the plugin is initialized.
                let routing = unsafe { daw.routing() };
                *shared.routing() = routing;
            }
            Task::LookForUpdate => updates::look(),
        })
    }

    /// Called when the DAW starts the plugin, and again if the audio device gets
    /// another sample rate.
    fn activate(
        &mut self,
        _audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        context: &mut impl ActivateContext<Self>,
    ) -> bool {
        self.shared.set_sample_rate(buffer_config.sample_rate);
        // SAFETY: CLAP only activates plugins on the main thread, and after they
        // were initialized. A VST3 has no CLAP host to ask.
        let project_rate = unsafe { self.daw.project_rate() };
        self.shared.set_project_rate(project_rate);
        // The window may stay closed for now.
        let needs_whole_track = lock(&self.params.ui).needs_whole_track();
        self.shared.measure_always(needs_whole_track);
        let linear_length = self.params.linear_length();
        self.engine
            .prepare(buffer_config.sample_rate.into(), linear_length);
        self.prepared_length = linear_length;
        context.set_latency_samples(self.engine.latency() as u32);
        true
    }

    /// Called before playback starts, and whenever old audio should be dropped.
    fn reset(&mut self) {
        self.engine.reset(&self.params, &self.shared);
    }

    /// Runs on the audio thread. See `audio/mod.rs` for what isn't allowed in here.
    fn process(
        &mut self,
        buffer: &mut Buffer,
        aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        // The DAW shifts the track by this much, to keep it in time.
        context.set_latency_samples(self.engine.latency() as u32);
        let linear_length = self.params.linear_length();
        if self.prepared_length != linear_length {
            self.prepared_length = linear_length;
            if linear_length.is_some_and(|length| !self.engine.has_linear(length)) {
                context.execute_background(Task::PrepareLinearMode);
            }
        }
        let auxiliary = std::array::from_fn(|input| {
            // The DAW may leave out the auxiliary inputs.
            let input = aux.inputs.get(input);
            input.map_or(&[][..], |input| input.as_slice_immutable())
        });
        self.engine
            .process(&self.params, &self.shared, buffer.as_slice(), auxiliary);
        ProcessStatus::Normal
    }
}

/// Makes a new [`LinearMode`], unless the right one is already there. The engine uses it as
/// soon as it can.
fn prepare_linear_mode(params: &EqParams, shared: &Shared) {
    let Some(length) = params.linear_length() else {
        return;
    };
    let sample_rate = shared.sample_rate().into();
    let is_there = lock(&shared.linear_mode)
        .as_ref()
        .is_some_and(|linear| linear.is_for(length, sample_rate));
    if !is_there {
        let new = Box::new(LinearMode::new(length, sample_rate));
        // This also frees the one that was there before.
        *lock(&shared.linear_mode) = Some(new);
    }
}

impl ClapPlugin for Pequliar {
    // DAWs find the plugin by this id, so it can never change.
    const CLAP_ID: &'static str = "dev.pequliar.eq";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("A parametric equalizer");
    const CLAP_MANUAL_URL: Option<&'static str> = Some(manual::WIKI);
    const CLAP_SUPPORT_URL: Option<&'static str> =
        Some("https://github.com/auregosu/pequliar-eq/issues");
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Equalizer,
        ClapFeature::Stereo,
        ClapFeature::Mono,
    ];
}

impl Vst3Plugin for Pequliar {
    // Like the CLAP id, this can never change.
    const VST3_CLASS_ID: [u8; 16] = *b"auregosuPequliar";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Eq];
}

// The CLAP has its entry in `host/clap_entry.rs`.
nice_export_vst3!(Pequliar);
