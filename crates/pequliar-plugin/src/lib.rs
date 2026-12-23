// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! The layer between the DAW and `pequliar-dsp`: parameters, audio buffers and
//! the interface.

use std::sync::Arc;

use nice_plug::prelude::*;

mod editor;
mod engine;
mod entry;
mod listen;
mod params;
mod ramp;
mod reaper;
mod runner;
mod shared;

use editor::EqEditor;
use engine::{BLOCK_SIZE, Engine};
use params::EqParams;
use reaper::Daw;
use shared::Shared;

pub struct Pequliar {
    params: Arc<EqParams>,
    shared: Arc<Shared>,
    engine: Engine,
    daw: Daw,
}

impl Default for Pequliar {
    fn default() -> Self {
        Self {
            params: Default::default(),
            shared: Default::default(),
            engine: Default::default(),
            // SAFETY: The DAW keeps its host alive longer than the plugin.
            daw: unsafe { Daw::new(entry::host()) },
        }
    }
}

impl Plugin for Pequliar {
    const NAME: &'static str = "Pequliar EQ";
    const VENDOR: &'static str = "auregosu";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(2),
            main_output_channels: NonZeroU32::new(2),
            ..AudioIOLayout::const_default()
        },
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(1),
            main_output_channels: NonZeroU32::new(1),
            ..AudioIOLayout::const_default()
        },
    ];

    type Editor = EqEditor;
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Self::Editor> {
        editor::create(self.params.clone(), self.shared.clone())
    }

    /// Called when the DAW starts the plugin, and again if the audio device gets
    /// another sample rate.
    fn activate(
        &mut self,
        _audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        _context: &mut impl ActivateContext<Self>,
    ) -> bool {
        self.shared.set_sample_rate(buffer_config.sample_rate);
        // SAFETY: CLAP only activates plugins on the main thread, and after they
        // were initialized.
        let project_rate = unsafe { self.daw.project_rate() };
        self.shared.set_project_rate(project_rate);
        self.engine
            .set_sample_rate(f64::from(buffer_config.sample_rate));
        true
    }

    /// Called before playback starts, and whenever old audio should be dropped.
    fn reset(&mut self) {
        self.engine.reset(&self.params);
    }

    /// Runs on the audio thread, which must finish on time or the sound drops
    /// out. So: no allocating, no locking, no files, no printing in here.
    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let samples = buffer.samples();
        let channels = buffer.as_slice();
        let mut frames = [[0.0; 2]; BLOCK_SIZE];

        for start in (0..samples).step_by(BLOCK_SIZE) {
            let frames = &mut frames[..BLOCK_SIZE.min(samples - start)];
            // A mono track counts as two equal channels.
            for (offset, frame) in frames.iter_mut().enumerate() {
                let sample = |channel: usize| f64::from(channels[channel][start + offset]);
                *frame = [sample(0), sample(channels.len() - 1)];
            }
            self.engine.process(&self.params, &self.shared, frames);
            for (offset, frame) in frames.iter().enumerate() {
                for (channel, sample) in channels.iter_mut().zip(frame) {
                    channel[start + offset] = *sample as f32;
                }
            }
        }
        ProcessStatus::Normal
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
