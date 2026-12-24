// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! The layer between the DAW and `pequliar-dsp`: parameters, audio buffers and
//! the interface.

use std::sync::Arc;

use nice_plug::prelude::*;

mod auto_gain;
mod choices;
mod editor;
mod engine;
mod entry;
mod follower;
mod linear;
mod listen;
mod params;
mod ramp;
mod reaper;
mod runner;
mod shared;

use editor::EqEditor;
use engine::{BLOCK_SIZE, Engine, SILENCE};
use linear::{Linear, Workshop};
use params::{AUXILIARY_COUNT, EqParams};
use reaper::Daw;
use shared::Shared;

pub struct Pequliar {
    params: Arc<EqParams>,
    shared: Arc<Shared>,
    engine: Engine,
    workshop: Arc<Workshop>,
    /// What the workshop is building, by its length.
    ordered: Option<usize>,
    daw: Arc<Daw>,
}

/// What the plugin can do outside of the audio thread.
pub enum Task {
    /// On a thread that has time.
    Linear(linear::Task),
    /// Only on the main thread.
    AskForRouting,
}

impl Default for Pequliar {
    fn default() -> Self {
        Self {
            params: Default::default(),
            shared: Default::default(),
            engine: Default::default(),
            workshop: Default::default(),
            ordered: None,
            // SAFETY: This is null, or a host that the DAW keeps alive longer than
            // the plugin.
            daw: Arc::new(unsafe { Daw::new(entry::host()) }),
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
        let ask_for_routing = Box::new(move || executor.execute_gui(Task::AskForRouting));
        editor::create(self.params.clone(), self.shared.clone(), ask_for_routing)
    }

    fn task_executor(&mut self) -> TaskExecutor<Self> {
        let workshop = self.workshop.clone();
        let (daw, shared) = (self.daw.clone(), self.shared.clone());
        Box::new(move |task| match task {
            Task::Linear(task) => workshop.run(task),
            Task::AskForRouting => {
                // SAFETY: `editor` sends this to the main thread, and there is
                // no editor before the plugin is initialized.
                let routing = unsafe { daw.routing() };
                *shared.routing() = routing;
            }
        })
    }

    /// Called with the saved settings of a project before they are used.
    fn filter_state(state: &mut PluginState) {
        params::update_state(state);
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
        let sample_rate = f64::from(buffer_config.sample_rate);
        self.engine.set_sample_rate(sample_rate);
        // This isn't the audio thread, so there is time to do it right here.
        let linear = self.params.linear_length().map(|length| {
            let current = self.engine.take_linear();
            current
                .filter(|current| current.is_for(length, sample_rate))
                .unwrap_or_else(|| Box::new(Linear::new(length, sample_rate)))
        });
        self.engine.set_linear(linear);
        self.ordered = None;
        context.set_latency_samples(self.engine.latency());
        true
    }

    /// Called before playback starts, and whenever old audio should be dropped.
    fn reset(&mut self) {
        self.engine.reset(&self.params, &self.shared);
    }

    /// Runs on the audio thread, which must finish on time or the sound drops
    /// out. So: no allocating, no locking, no files, no printing in here.
    fn process(
        &mut self,
        buffer: &mut Buffer,
        aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        self.follow_phase(context);
        let samples = buffer.samples();
        let channels = buffer.as_slice();
        let mut frames = [[0.0; 2]; BLOCK_SIZE];
        let mut auxiliary = SILENCE;

        for start in (0..samples).step_by(BLOCK_SIZE) {
            let count = BLOCK_SIZE.min(samples - start);
            let frames = &mut frames[..count];
            read(channels, start, frames);
            for (input, frames) in aux.inputs.iter().zip(&mut auxiliary) {
                read(input.as_slice_immutable(), start, &mut frames[..count]);
            }
            self.engine
                .process(&self.params, &self.shared, frames, &auxiliary);
            for (offset, frame) in frames.iter().enumerate() {
                for (channel, sample) in channels.iter_mut().zip(frame) {
                    channel[start + offset] = *sample as f32;
                }
            }
        }
        ProcessStatus::Normal
    }
}

impl Pequliar {
    /// Switches between zero latency and linear phase once the user wants that.
    fn follow_phase(&mut self, context: &mut impl ProcessContext<Self>) {
        if self.engine.is_switching() {
            return;
        }
        if let Some(old) = self.engine.take_old() {
            match self.workshop.give_back(old) {
                Some(old) => self.engine.keep_old(old),
                None => context.execute_background(Task::Linear(linear::Task::CleanUp)),
            }
            return;
        }
        let wanted = self.params.linear_length();
        if wanted == self.engine.linear_length() {
            // The DAW shifts the track by this much, to keep it in time.
            context.set_latency_samples(self.engine.latency());
            return;
        }
        let Some(length) = wanted else {
            self.engine.switch_to(None);
            return;
        };
        let sample_rate = f64::from(self.shared.sample_rate());
        if let Some(linear) = self.workshop.take(length, sample_rate) {
            self.ordered = None;
            self.engine.switch_to(Some(linear));
        } else if self.ordered != Some(length) {
            self.ordered = Some(length);
            let build = linear::Task::Build {
                length,
                sample_rate,
            };
            context.execute_background(Task::Linear(build));
        }
    }
}

/// Fills `frames` with the samples from `start` on. A mono track counts as two
/// equal channels.
fn read(channels: &[&mut [f32]], start: usize, frames: &mut [[f64; 2]]) {
    let (Some(left), Some(right)) = (channels.first(), channels.last()) else {
        return;
    };
    for (offset, frame) in frames.iter_mut().enumerate() {
        // The DAW may leave out the auxiliary inputs.
        *frame = [left, right].map(|channel| {
            let sample = channel.get(start + offset).copied();
            f64::from(sample.unwrap_or(0.0))
        });
    }
}

impl ClapPlugin for Pequliar {
    // DAWs find the plugin by this id. Like the parameter ids, keep it stable.
    const CLAP_ID: &'static str = "dev.pequliar.eq";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("A parametric equalizer");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Equalizer,
        ClapFeature::Stereo,
        ClapFeature::Mono,
    ];
}

impl Vst3Plugin for Pequliar {
    // Like the CLAP id, this can never change after a release.
    const VST3_CLASS_ID: [u8; 16] = *b"auregosuPequliar";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Eq];
}

// The CLAP has its entry in `entry.rs`.
nice_export_vst3!(Pequliar);
