// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! Runs the bands on the audio, following the parameters.

use pequliar_dsp::{Band, Cascade, FilterSettings, Meter, Placement};

use crate::{
    listen::Listener,
    params::{BAND_COUNT, EqParams},
    ramp::Ramp,
    shared::Shared,
};

/// How often moving parameters are looked at, in samples. Working out a filter
/// takes far longer than running it, and steps this short can't be heard.
pub const BLOCK_SIZE: usize = 16;

/// How long bypassing or inverting the phase takes, in seconds.
const RAMP_TIME: f64 = 0.01;

pub struct Engine {
    sample_rate: f64,
    bands: [Band; BAND_COUNT],
    /// What each band is running now, or `None` if it does nothing.
    applied: [Option<(FilterSettings, Placement)>; BAND_COUNT],
    /// 1 when the EQ is on, 0 when it is bypassed.
    wet: Ramp,
    /// 1 normally, -1 when the phase is inverted.
    polarity: Ramp,
    listener: Listener,
    meter: Meter,
}

impl Default for Engine {
    fn default() -> Self {
        Self {
            sample_rate: 48_000.0,
            bands: Default::default(),
            applied: [None; BAND_COUNT],
            wet: Ramp::at(1.0),
            polarity: Ramp::at(1.0),
            listener: Listener::default(),
            meter: Meter::new(48_000.0),
        }
    }
}

impl Engine {
    pub fn set_sample_rate(&mut self, sample_rate: f64) {
        self.sample_rate = sample_rate;
        self.applied = [None; BAND_COUNT];
        for band in &mut self.bands {
            *band = Band::default();
            band.set_sample_rate(sample_rate);
        }
        self.listener.set_sample_rate(sample_rate);
        self.meter = Meter::new(sample_rate);
    }

    /// Forgets old audio and jumps straight to the current parameters.
    pub fn reset(&mut self, params: &EqParams) {
        self.follow(params, 0);
        self.bands.iter_mut().for_each(Band::reset);
        self.wet.finish();
        self.polarity.finish();
        self.listener.set_sample_rate(self.sample_rate);
    }

    /// Processes at most [`BLOCK_SIZE`] samples.
    pub fn process(&mut self, params: &EqParams, shared: &Shared, frames: &mut [[f64; 2]]) {
        let samples = frames.len() as u32;
        self.follow(params, samples);
        self.listener
            .follow(shared.listen.get(samples), self.sample_rate, samples);

        if shared.take_restart_integrated() {
            self.meter.restart_integrated();
        }

        for frame in frames {
            let input = *frame;
            shared.input.push(frame.map(|sample| sample as f32));

            let mut wet = *frame;
            for band in self.bands.iter_mut().filter(|band| !band.is_idle()) {
                wet = band.process(wet);
            }
            let gain = 10f64.powf(f64::from(params.output_gain.smoothed.next()) / 20.0)
                * self.polarity.next();
            let amount = self.wet.next();
            for (dry, wet) in frame.iter_mut().zip(wet) {
                *dry += (wet * gain - *dry) * amount;
            }
            let is_listening = !self.listener.is_idle();
            if is_listening {
                self.listener.process(input, frame);
            }
            // Listening to a part of the sound shouldn't count as the mix.
            self.meter.process(*frame, !is_listening);

            let output = frame.map(|sample| sample as f32);
            shared.output.push(output);
            shared.add_peak(output);
        }
        shared.set_readings(self.meter.readings());
    }

    fn follow(&mut self, params: &EqParams, samples: u32) {
        for ((params, band), applied) in params
            .bands
            .iter()
            .zip(&mut self.bands)
            .zip(&mut self.applied)
        {
            // Advance unused bands too, so they are ready when switched on.
            let settings = params.advance(samples);
            let wanted = params
                .is_active()
                .then(|| (settings, Placement::from(params.placement.value())));
            if wanted == *applied {
                continue;
            }

            let same_kind = match (&wanted, &*applied) {
                (Some((new, _)), Some((old, _))) => {
                    new.shape == old.shape && new.slope == old.slope
                }
                _ => false,
            };
            let (cascade, placement) = match wanted {
                Some((settings, placement)) => (settings.design(self.sample_rate), placement),
                None => (Cascade::default(), Placement::Stereo),
            };
            band.set_filter(cascade, placement, same_kind);
            *applied = wanted;
        }

        let step = 1.0 / (RAMP_TIME * self.sample_rate);
        self.wet.set_target(f64::from(!params.bypass.value()), step);
        let polarity = if params.invert_phase.value() {
            -1.0
        } else {
            1.0
        };
        self.polarity.set_target(polarity, 2.0 * step);
    }
}
