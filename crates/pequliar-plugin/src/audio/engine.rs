// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Runs the whole EQ on the audio, following the parameters.

use arrayvec::ArrayVec;
use pequliar_dsp::{AutoGain, Band, BandSettings, BandState, Dynamics, EqState, Gain, Meter, Ramp};

use super::{
    buffers::{Auxiliary, MAX_FRAMES, NO_AUXILIARY, peaks, pick, read, solo, write},
    linear::{LinearMode, Mix},
    listener::Listener,
};
use crate::{
    choices::Sound,
    params::{AUXILIARY_COUNT, BAND_COUNT, BandParams, EqParams, advance},
    shared::{ListenSource, Shared, Tap},
};

/// How often to look at the parameters while something moves, in samples. Working out a
/// filter takes far longer than running it, and the filters move evenly from one step to the
/// next. While everything rests, a step has [`MAX_FRAMES`].
const SHORT_STEP: usize = 16;

/// How long bypassing or inverting the phase takes, in seconds.
const RAMP_TIME: f64 = 0.01;

pub struct Engine {
    sample_rate: f64,
    bands: [EngineBand; BAND_COUNT],
    /// What all of these do together.
    state: EqState,

    /// Runs the bands with linear phase. This stays here while the user doesn't want that,
    /// because the audio thread can't free its memory.
    linear: Option<Box<LinearMode>>,
    /// Whether `linear` runs the bands, and not each band itself.
    is_linear: bool,
    /// 0 while the engine changes between these two, and 1 otherwise.
    volume: Ramp,
    /// How many samples to stay silent after that, until there is something to play.
    silence: usize,

    output_gain: Gain,
    /// 1 when the EQ is on, 0 when it is bypassed.
    amount: Ramp,
    /// 1 normally, -1 when the phase is inverted.
    polarity: Ramp,
    auto_gain: AutoGain,
    listener: Listener,
    meter: Meter,
    /// Whether the meter knows what was played just before.
    is_measuring: bool,
}

/// One band while it plays.
struct EngineBand {
    dynamics: Dynamics,
    /// Whether the gain follows the sound.
    is_dynamic: bool,
    /// What the band does now, with the dynamics. `None` if it does nothing.
    settings: Option<BandSettings>,
    /// Runs the band without any delay. Linear phase doesn't use this.
    band: Band,
}

impl Engine {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            sample_rate,
            bands: std::array::from_fn(|_| EngineBand::new(sample_rate)),
            state: EqState::default(),
            linear: None,
            is_linear: false,
            volume: Ramp::at(1.0),
            silence: 0,
            output_gain: Gain::at(0.0),
            amount: Ramp::at(1.0),
            polarity: Ramp::at(1.0),
            auto_gain: AutoGain::new(sample_rate),
            listener: Listener::new(sample_rate),
            meter: Meter::new(sample_rate),
            is_measuring: false,
        }
    }

    /// Gets ready for a sample rate, and for linear phase with this length of the impulse
    /// response. Call this before anything plays, because it can allocate and free memory.
    pub fn prepare(&mut self, sample_rate: f64, linear_length: Option<usize>) {
        // Otherwise the auto gain still knows how loud the sound is.
        if sample_rate != self.sample_rate {
            *self = Self::new(sample_rate);
        }
        self.meter.reset();
        self.is_linear = linear_length.is_some();
        self.linear = linear_length.map(|length| {
            let current = self.linear.take();
            current
                .filter(|current| current.is_for(length, sample_rate))
                .unwrap_or_else(|| Box::new(LinearMode::new(length, sample_rate)))
        });
    }

    /// Forgets old audio and jumps straight to the current parameters.
    pub fn reset(&mut self, params: &EqParams, shared: &Shared) {
        params.finish_moving();
        self.bands.iter_mut().for_each(|band| band.dynamics.reset());
        self.update(params, shared, &[], &NO_AUXILIARY);
        self.reset_bands();
        self.auto_gain.set_state(&self.state);
        self.auto_gain.finish();
        self.volume = Ramp::at(1.0);
        self.silence = 0;
        self.output_gain = Gain::at(params.output_gain.value().into());
        self.amount.finish();
        self.polarity.finish();
        self.listener = Listener::new(self.sample_rate);
    }

    /// Lets the bands start without any old audio.
    fn reset_bands(&mut self) {
        match &mut self.linear {
            Some(linear) if self.is_linear => {
                linear.set_state(&self.state);
                linear.reset();
            }
            _ => {
                for band in &mut self.bands {
                    band.band.set(band.settings);
                    band.band.reset();
                }
            }
        }
    }

    /// How many samples the output is behind the input.
    pub fn latency(&self) -> usize {
        self.linear().map_or(0, LinearMode::latency)
    }

    /// The length of the impulse response, or `None` without linear phase.
    pub fn linear_length(&self) -> Option<usize> {
        self.linear().map(LinearMode::length)
    }

    fn linear(&self) -> Option<&LinearMode> {
        self.linear.as_deref().filter(|_| self.is_linear)
    }

    /// Whether it has a [`LinearMode`] of this length, even if that isn't used now.
    pub fn has_linear(&self, length: usize) -> bool {
        let linear = self.linear.as_ref();
        linear.is_some_and(|linear| linear.is_for(length, self.sample_rate))
    }

    /// Processes the buffer of the DAW: the channels of the track, and those of each
    /// auxiliary input, which dynamic bands can react to.
    pub fn process(
        &mut self,
        params: &EqParams,
        shared: &Shared,
        channels: &mut [&mut [f32]],
        auxiliary: [&[&mut [f32]]; AUXILIARY_COUNT],
    ) {
        let samples = channels.first().map_or(0, |channel| channel.len());
        let mut frames = [[0.0; 2]; MAX_FRAMES];
        let mut auxiliary_frames = NO_AUXILIARY;
        let mut start = 0;
        while start < samples {
            let is_moving =
                params.is_moving() || shared.listen.is_set() || !self.listener.is_idle();
            let step = if is_moving { SHORT_STEP } else { MAX_FRAMES };
            // The auto gain has to move at the same moment as the bands.
            let rest = self.linear().map_or(step, LinearMode::rest_of_block);
            let frames = &mut frames[..step.min(rest).min(samples - start)];
            read(channels, start, frames);
            // While everything rests, no band follows the sound.
            if is_moving || shared.shown_auxiliary().is_some() {
                for (input, auxiliary) in auxiliary.iter().zip(&mut auxiliary_frames) {
                    read(input, start, &mut auxiliary[..frames.len()]);
                }
            }
            self.process_step(params, shared, frames, &auxiliary_frames);
            write(frames, channels, start);
            start += frames.len();
        }
    }

    /// Processes at most [`MAX_FRAMES`]. The parameters stay the same for so long, or move
    /// evenly to their next value.
    fn process_step(
        &mut self,
        params: &EqParams,
        shared: &Shared,
        frames: &mut [[f64; 2]],
        auxiliary: &Auxiliary,
    ) {
        let count = frames.len();
        self.update(params, shared, frames, auxiliary);
        self.follow_mode(params, shared, count);
        self.update_auto_gain(shared);

        // From here on, `frames` is what the bands make of `input`.
        let mut input = [[0.0; 2]; MAX_FRAMES];
        let input = &mut input[..count];
        input.copy_from_slice(frames);
        let mut mixes = self.mixes(count);
        self.run_bands(input, frames, &mut mixes[..count]);
        self.auto_gain.process(input, frames);
        self.mix(input, frames, &mixes);

        let is_listening = self.listen(params, shared, input, frames, auxiliary);
        let shown = shared.shown_auxiliary();
        let shown = shown.map(|sound| pick(sound, input, auxiliary));
        let shown = shown.as_ref().map(|frames| &frames[..count]);
        self.show(shared, input, frames, shown, !is_listening);
    }

    /// Brings everything up to date with the parameters and with the sound that is about to
    /// be processed.
    fn update(
        &mut self,
        params: &EqParams,
        shared: &Shared,
        frames: &[[f64; 2]],
        auxiliary: &Auxiliary,
    ) {
        let samples = frames.len() as u32;
        let scale = params.advance_scale(samples);
        let allows_dynamics = params.allows_dynamics();
        self.state.version = shared.version();
        self.state.has_auto_gain = params.auto_gain.value();
        self.state.bands.clear();
        for (band, params) in self.bands.iter_mut().zip(&params.bands) {
            if let Some(state) = band.update(params, scale, allows_dynamics, frames, auxiliary) {
                self.state.bands.push(state);
            }
        }

        let output_gain = advance(&params.output_gain, samples);
        self.output_gain.move_to(output_gain.into(), frames.len());
        let step = self.ramp_step();
        let amount = if params.bypass.value() { 0.0 } else { 1.0 };
        self.amount.set_target(amount, step);
        let polarity = if params.invert_phase.value() {
            -1.0
        } else {
            1.0
        };
        self.polarity.set_target(polarity, 2.0 * step);
    }

    /// How far a [`Ramp`] from 0 to 1 moves per sample.
    fn ramp_step(&self) -> f64 {
        1.0 / (RAMP_TIME * self.sample_rate)
    }

    /// Changes between zero latency and linear phase, or to another length. These have
    /// different delays, so a direct change would click. Instead, the sound is off for a
    /// moment.
    fn follow_mode(&mut self, params: &EqParams, shared: &Shared, samples: usize) {
        let wanted = params.linear_length();
        let is_changing = wanted != self.linear_length() && self.can_change(wanted, shared);
        if is_changing && self.volume.is_at(0.0) {
            self.change_mode(wanted, shared);
        }
        self.silence = self.silence.saturating_sub(samples);
        let is_silent = is_changing || self.silence > 0;
        let volume = if is_silent { 0.0 } else { 1.0 };
        self.volume.set_target(volume, self.ramp_step());
    }

    /// A background thread needs a while to make a new [`LinearMode`].
    fn can_change(&self, linear_length: Option<usize>, shared: &Shared) -> bool {
        linear_length.is_none_or(|length| {
            self.has_linear(length)
                || shared.linear_mode.try_lock().is_ok_and(|new| {
                    let new = new.as_ref();
                    new.is_some_and(|new| new.is_for(length, self.sample_rate))
                })
        })
    }

    fn change_mode(&mut self, linear_length: Option<usize>, shared: &Shared) {
        if linear_length.is_some_and(|length| !self.has_linear(length))
            && let Ok(mut new) = shared.linear_mode.try_lock()
        {
            // The background thread frees the old one when it makes the next one.
            std::mem::swap(&mut self.linear, &mut new);
        }
        self.is_linear = linear_length.is_some();
        self.reset_bands();
        self.silence = self.latency();
    }

    /// What the output gain, the phase button and the bypass want for each of the next
    /// `count` samples.
    fn mixes(&mut self, count: usize) -> [Mix; MAX_FRAMES] {
        let mut gains = [1.0; MAX_FRAMES];
        self.output_gain.apply(&mut gains[..count]);
        self.polarity.apply(&mut gains[..count]);
        let mut amounts = [1.0; MAX_FRAMES];
        self.amount.apply(&mut amounts[..count]);
        std::array::from_fn(|n| Mix {
            gain: gains[n],
            amount: amounts[n],
        })
    }

    /// Runs the bands on `frames`, which are the same as `input`. With linear phase, `input`
    /// and `mixes` are delayed just as much as the result.
    fn run_bands(&mut self, input: &mut [[f64; 2]], frames: &mut [[f64; 2]], mixes: &mut [Mix]) {
        match &mut self.linear {
            Some(linear) if self.is_linear => {
                linear.set_state(&self.state);
                linear.process(input, frames, mixes);
            }
            _ => {
                let mut bands = ArrayVec::<&mut Band, BAND_COUNT>::new();
                for EngineBand { band, settings, .. } in &mut self.bands {
                    band.set(*settings);
                    if !band.is_idle() {
                        bands.push(band);
                    }
                }
                // The processor begins with a band while it still finishes the one before. The
                // shorter the pieces, the more both overlap, which makes many bands faster.
                // But a band changes during a single piece, and would click if that was short.
                let is_changing = bands.iter().any(|band| band.is_changing());
                let piece = if is_changing { MAX_FRAMES } else { SHORT_STEP };
                for frames in frames.chunks_mut(piece) {
                    for band in &mut bands {
                        band.process(frames);
                    }
                }
            }
        }
    }

    /// Tells the auto gain what it has to make up for.
    fn update_auto_gain(&mut self, shared: &Shared) {
        if shared.take_version_copied() {
            self.auto_gain.copy_version();
        }
        // The gain has to change together with what can be heard.
        let state = match &self.linear {
            Some(linear) if self.is_linear => linear.heard_state(),
            _ => &self.state,
        };
        self.auto_gain.set_state(state);
    }

    /// Puts the sound before and after the bands together. The result goes to `wet`.
    fn mix(&mut self, dry: &[[f64; 2]], wet: &mut [[f64; 2]], mixes: &[Mix]) {
        let mut volumes = [1.0; MAX_FRAMES];
        self.volume.apply(&mut volumes[..wet.len()]);
        for (((wet, dry), mix), volume) in wet.iter_mut().zip(dry).zip(mixes).zip(volumes) {
            for (wet, dry) in wet.iter_mut().zip(dry) {
                *wet = (dry + (*wet * mix.gain - dry) * mix.amount) * volume;
            }
        }
    }

    /// Lets the user hear only a part of the sound, if they want that. Returns whether they
    /// do.
    fn listen(
        &mut self,
        params: &EqParams,
        shared: &Shared,
        input: &[[f64; 2]],
        output: &mut [[f64; 2]],
        auxiliary: &Auxiliary,
    ) -> bool {
        let samples = output.len();
        let listen = shared.listen.get(samples as u32);
        let source = listen.map(|listen| listen.source);
        let band = match source {
            // A bypassed EQ changes nothing, so then there is only the range.
            Some(ListenSource::Band(index)) if !params.bypass.value() => {
                self.bands[index].settings.map(|settings| (index, settings))
            }
            _ => None,
        };
        self.listener
            .follow(listen.map(|listen| listen.range), band, samples);
        if self.listener.is_idle() {
            return false;
        }
        let mut sound = match source {
            Some(ListenSource::Detector(index)) => {
                let band = &params.bands[index];
                let sound = pick(band.dynamics.sound.value(), input, auxiliary);
                sound.map(|frame| solo(band.detected_placement(), frame))
            }
            _ => pick(Sound::Track, input, auxiliary),
        };
        self.listener.process(&mut sound[..samples], output);
        true
    }

    /// Passes everything on that the window shows, if it is open. `counts` says whether the
    /// output belongs to the mix.
    fn show(
        &mut self,
        shared: &Shared,
        input: &[[f64; 2]],
        output: &[[f64; 2]],
        auxiliary: Option<&[[f64; 2]]>,
        counts: bool,
    ) {
        let is_open = shared.window.is_alive(output.len() as u32);
        let pass_on = |tap: &Tap, sound: Option<&[[f64; 2]]>| match sound {
            Some(sound) if is_open => tap.push(sound),
            _ => tap.interrupt(),
        };
        pass_on(&shared.input, Some(input));
        pass_on(&shared.output, Some(output));
        pass_on(&shared.auxiliary, auxiliary);
        shared.add_peaks(peaks(output));

        let was_measuring = self.is_measuring;
        self.is_measuring = is_open || shared.measures_always();
        if self.is_measuring {
            if !was_measuring {
                self.meter.reset();
            }
            if shared.take_restart_integrated() {
                self.meter.restart_integrated();
            }
            self.meter.process(output, counts);
        }
        if is_open {
            shared.set_readings(self.meter.readings());
            shared.set_auto_gain(self.auto_gain.gain_db());
            for (band, activity) in self.bands.iter().zip(&shared.activity) {
                activity.set(&band.dynamics, band.is_dynamic);
            }
        }
    }
}

impl EngineBand {
    fn new(sample_rate: f64) -> Self {
        Self {
            dynamics: Dynamics::new(sample_rate),
            is_dynamic: false,
            settings: None,
            band: Band::new(sample_rate),
        }
    }

    /// Finds out what the band should do to `frames`, but doesn't change them. `None` if it
    /// does nothing.
    fn update(
        &mut self,
        params: &BandParams,
        scale: f64,
        allows_dynamics: bool,
        frames: &[[f64; 2]],
        auxiliary: &Auxiliary,
    ) -> Option<BandState> {
        if !params.is_active() {
            self.dynamics.release(frames.len());
            self.is_dynamic = false;
            self.settings = None;
            return None;
        }
        if self.settings.is_none() {
            // Nobody has heard where the band was before.
            params.finish_moving();
        }
        let samples = frames.len() as u32;
        let mut filter = params.advance(samples);
        // This also scales what the dynamics do.
        filter.scale = scale;
        let dynamics = params
            .advance_dynamics(&filter, samples)
            .filter(|_| allows_dynamics);
        match &dynamics {
            Some(settings) => {
                let sound = pick(params.dynamics.sound.value(), frames, auxiliary);
                self.dynamics.process(settings, &sound[..frames.len()]);
            }
            None => self.dynamics.release(frames.len()),
        }
        self.is_dynamic = dynamics.is_some();
        let state = BandState {
            settings: BandSettings {
                filter,
                placement: params.placement.value().into(),
            },
            dynamics,
            dynamic_gain_db: self.dynamics.gain_db(),
        };
        self.settings = Some(state.with_dynamics());
        Some(state)
    }
}
