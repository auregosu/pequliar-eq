//! The thin layer between the DAW and `pequliar-dsp`: parameters, setup and buffers.

use std::sync::Arc;

use pequliar_dsp::{Biquad, Coefficients};
use nice_plug::prelude::*;

const MAX_CHANNELS: usize = 2;

struct Eq {
    params: Arc<EqParams>,
    sample_rate: f64,
    coefficients: Coefficients,
    filters: [Biquad; MAX_CHANNELS],
}

#[derive(Params)]
struct EqParams {
    // Saved projects and automation refer to these ids, so never change one
    // after you have used the plugin in a real project.
    #[id = "freq"]
    frequency: FloatParam,
    #[id = "gain"]
    gain: FloatParam,
    #[id = "q"]
    q: FloatParam,
}

impl Default for EqParams {
    fn default() -> Self {
        // Smoothing spreads a knob movement over 20 ms. Without it, the sudden
        // jumps in the filter's settings can be heard as clicks.
        let smoothing = || SmoothingStyle::Logarithmic(20.0);
        Self {
            frequency: FloatParam::new(
                "Frequency",
                1_000.0,
                FloatRange::Skewed {
                    min: 10.0,
                    max: 20_000.0,
                    factor: FloatRange::skew_factor(-2.0),
                },
            )
            .with_smoother(smoothing())
            .with_value_to_string(formatters::v2s_f32_hz_then_khz(2))
            .with_string_to_value(formatters::s2v_f32_hz_then_khz()),
            gain: FloatParam::new(
                "Gain",
                0.0,
                FloatRange::Linear {
                    min: -30.0,
                    max: 30.0,
                },
            )
            // Decibels are already logarithmic, and can be zero or negative.
            .with_smoother(SmoothingStyle::Linear(20.0))
            .with_step_size(0.01)
            .with_unit(" dB"),
            q: FloatParam::new(
                "Q",
                1.0,
                FloatRange::Skewed {
                    min: 0.1,
                    max: 30.0,
                    factor: FloatRange::skew_factor(-2.0),
                },
            )
            .with_smoother(smoothing())
            .with_value_to_string(formatters::v2s_f32_rounded(2)),
        }
    }
}

impl Default for Eq {
    fn default() -> Self {
        Self {
            params: Arc::new(EqParams::default()),
            sample_rate: 48_000.0,
            coefficients: Coefficients::IDENTITY,
            filters: Default::default(),
        }
    }
}

impl Eq {
    fn update_coefficients(&mut self) {
        // A digital filter can't be centred at or above half the sample rate.
        let highest = self.sample_rate * 0.49;
        self.coefficients = Coefficients::bell(
            self.sample_rate,
            f64::from(self.params.frequency.smoothed.next()).min(highest),
            f64::from(self.params.gain.smoothed.next()),
            f64::from(self.params.q.smoothed.next()),
        );
    }
}

impl Plugin for Eq {
    const NAME: &'static str = "Pequliar";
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

    type Editor = ();
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn activate(
        &mut self,
        _audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        _context: &mut impl ActivateContext<Self>,
    ) -> bool {
        self.sample_rate = f64::from(buffer_config.sample_rate);
        true
    }

    /// Called before playback starts, and whenever old audio should be dropped.
    fn reset(&mut self) {
        self.filters.iter_mut().for_each(Biquad::reset);
        self.update_coefficients();
    }

    /// Runs on the audio thread, which must finish on time or the sound drops
    /// out. So: no allocating, no locking, no files, no printing in here.
    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        _context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        for channels in buffer.iter_samples() {
            // Both channels hear the same settings, so this runs once per
            // moment in time, not once per channel.
            if self.params.frequency.smoothed.is_smoothing()
                || self.params.gain.smoothed.is_smoothing()
                || self.params.q.smoothed.is_smoothing()
            {
                self.update_coefficients();
            }
            for (sample, filter) in channels.into_iter().zip(&mut self.filters) {
                *sample = filter.process(&self.coefficients, f64::from(*sample)) as f32;
            }
        }
        ProcessStatus::Normal
    }
}

impl ClapPlugin for Eq {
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

nice_export_clap!(Eq);
