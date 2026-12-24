// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! Runs the bands on the audio, following the parameters.

use pequliar_dsp::{Meter, MovedBand, Placement};

use crate::{
    auto_gain::{AllDynamics, Leveler, Wanted},
    choices::Sound,
    follower::Follower,
    linear::{Linear, Mix},
    listen::Listener,
    params::{AUXILIARY_COUNT, BAND_COUNT, EqParams, advance},
    ramp::{Gain, Ramp},
    runner::Runner,
    shared::{Listen, ListenSource, Shared, Tap},
};

/// How often to look at the parameters while they rest, in samples.
const LONG_STEP: usize = 64;
/// The same while something moves. Working out a filter takes far longer than running
/// it, and the filters glide from one step to the next.
const SHORT_STEP: usize = 16;

/// Some samples from every auxiliary input.
type Auxiliary = [[[f64; 2]; LONG_STEP]; AUXILIARY_COUNT];
const SILENCE: Auxiliary = [[[0.0; 2]; LONG_STEP]; AUXILIARY_COUNT];

/// A sample louder than this isn't sound, but a mistake of another plugin. It is about
/// 180 dB above full scale.
const LOUDEST: f32 = 1e9;

/// How long bypassing or inverting the phase takes, in seconds.
const RAMP_TIME: f64 = 0.01;

pub struct Engine {
    sample_rate: f64,
    followers: [Follower; BAND_COUNT],
    /// What each band does now. `None` if it does nothing.
    bands: [Option<MovedBand>; BAND_COUNT],
    /// These run the bands one after another, without any delay.
    runners: [Runner; BAND_COUNT],
    /// Runs the bands instead of `runners` if the user wants linear phase.
    linear: Option<Box<Linear>>,
    switch: Switch,
    output_gain: Gain,
    /// 1 when the EQ is on, 0 when it is bypassed.
    wet: Ramp,
    /// 1 normally, -1 when the phase is inverted.
    polarity: Ramp,
    leveler: Leveler,
    listener: Listener,
    meter: Meter,
    /// Whether the meter knows what was played just before.
    is_measuring: bool,
}

/// A change between `runners` and `linear`. They have different delays, so a
/// direct change would click. Instead, the sound is off for a moment.
struct Switch {
    /// What comes after the change, while there is one.
    next: Option<Option<Box<Linear>>>,
    /// What was used before. The audio thread can't free its memory.
    old: Option<Box<Linear>>,
    volume: Ramp,
    /// How many samples to stay silent until the new way has something to play.
    silence: usize,
}

impl Default for Engine {
    fn default() -> Self {
        Self {
            sample_rate: 48_000.0,
            followers: Default::default(),
            bands: [None; BAND_COUNT],
            runners: Default::default(),
            linear: None,
            switch: Switch {
                next: None,
                old: None,
                volume: Ramp::at(1.0),
                silence: 0,
            },
            output_gain: Gain::at(0.0),
            wet: Ramp::at(1.0),
            polarity: Ramp::at(1.0),
            leveler: Leveler::new(48_000.0),
            listener: Listener::default(),
            meter: Meter::new(48_000.0),
            is_measuring: false,
        }
    }
}

impl Engine {
    pub fn set_sample_rate(&mut self, sample_rate: f64) {
        self.sample_rate = sample_rate;
        for runner in &mut self.runners {
            runner.set_sample_rate(sample_rate);
        }
        for follower in &mut self.followers {
            follower.set_sample_rate(sample_rate);
        }
        self.leveler.set_sample_rate(sample_rate);
        self.listener.set_sample_rate(sample_rate);
        self.meter = Meter::new(sample_rate);
    }

    /// Forgets old audio and jumps straight to the current parameters.
    pub fn reset(&mut self, params: &EqParams, shared: &Shared) {
        params.finish_moving();
        self.followers.iter_mut().for_each(Follower::reset);
        self.follow(params, shared, &[], &SILENCE);
        self.finish_switch();
        // Now the bands can be heard at once, and the auto gain has to know that.
        self.follow(params, shared, &[], &SILENCE);
        self.leveler.finish();
        self.switch.volume = Ramp::at(1.0);
        self.switch.silence = 0;
        self.output_gain = Gain::at(params.output_gain.value().into());
        self.wet.finish();
        self.polarity.finish();
        self.listener.set_sample_rate(self.sample_rate);
    }

    /// How many samples the output is behind the input.
    pub fn latency(&self) -> u32 {
        let latency = self.linear.as_ref().map(|linear| linear.latency());
        latency.unwrap_or(0) as u32
    }

    /// The length of the impulse response, or `None` without linear phase.
    pub fn linear_length(&self) -> Option<usize> {
        self.linear.as_ref().map(|linear| linear.length())
    }

    pub fn take_linear(&mut self) -> Option<Box<Linear>> {
        self.linear.take()
    }

    /// Changes at once. Only while nothing is playing, because this can free
    /// memory.
    pub fn set_linear(&mut self, linear: Option<Box<Linear>>) {
        self.linear = linear;
        self.switch.next = None;
        self.switch.old = None;
    }

    /// Changes to linear phase, or back, with a short pause.
    pub fn switch_to(&mut self, linear: Option<Box<Linear>>) {
        self.switch.next = Some(linear);
    }

    pub fn is_switching(&self) -> bool {
        self.switch.next.is_some()
    }

    pub fn take_old(&mut self) -> Option<Box<Linear>> {
        self.switch.old.take()
    }

    pub fn keep_old(&mut self, old: Box<Linear>) {
        self.switch.old = Some(old);
    }

    /// Processes the buffer of the DAW: the channels of the track, and those of
    /// each auxiliary input, which dynamic bands can react to.
    pub fn process(
        &mut self,
        params: &EqParams,
        shared: &Shared,
        channels: &mut [&mut [f32]],
        auxiliary: [&[&mut [f32]]; AUXILIARY_COUNT],
    ) {
        let samples = channels.first().map_or(0, |channel| channel.len());
        let mut frames = [[0.0; 2]; LONG_STEP];
        let mut auxiliary_frames = SILENCE;
        let mut start = 0;
        while start < samples {
            let is_moving =
                params.is_moving() || shared.listen.is_set() || !self.listener.is_idle();
            let step = if is_moving { SHORT_STEP } else { LONG_STEP };
            let frames = &mut frames[..step.min(samples - start)];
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

    /// Processes at most [`LONG_STEP`] samples. The parameters stay the same for so
    /// long, or move evenly to their next value.
    fn process_step(
        &mut self,
        params: &EqParams,
        shared: &Shared,
        frames: &mut [[f64; 2]],
        auxiliary: &Auxiliary,
    ) {
        let count = frames.len();
        self.follow(params, shared, frames, auxiliary);
        self.advance_switch(count);
        let listen = shared.listen.get(count as u32);
        self.follow_listener(params, listen, count as u32);

        // From here on, `frames` is what the bands make of `input`.
        let mut input = [[0.0; 2]; LONG_STEP];
        let input = &mut input[..count];
        input.copy_from_slice(frames);
        let mut mixes = self.mixes(count);
        let mixes = &mut mixes[..count];
        match &mut self.linear {
            Some(linear) => linear.process(input, frames, mixes, wanted_auto_gain(params, shared)),
            None => {
                let runners = self.runners.iter_mut().filter(|runner| !runner.is_idle());
                runners.for_each(|runner| runner.process(frames));
            }
        }
        self.leveler.measure(input, frames);
        self.mix(input, frames, mixes);

        let is_listening = !self.listener.is_idle();
        if is_listening {
            let mut sound = detected(params, listen, input, auxiliary);
            self.listener.process(&mut sound[..count], frames);
        }
        let auxiliary = shared
            .shown_auxiliary()
            .map(|sound| picked(sound, input, auxiliary));
        let auxiliary = auxiliary.as_ref().map(|frames| &frames[..count]);
        self.show(shared, input, frames, auxiliary, !is_listening);
    }

    /// What the output gain, the phase button and the bypass want for each of the next
    /// samples.
    fn mixes(&mut self, count: usize) -> [Mix; LONG_STEP] {
        let mut gains = [1.0; LONG_STEP];
        self.output_gain.apply(&mut gains[..count]);
        self.polarity.apply(&mut gains[..count]);
        let mut amounts = [1.0; LONG_STEP];
        self.wet.apply(&mut amounts[..count]);
        std::array::from_fn(|n| Mix {
            gain: gains[n],
            amount: amounts[n],
        })
    }

    /// Puts the sound before and after the bands together. The result goes to `wet`.
    fn mix(&mut self, dry: &[[f64; 2]], wet: &mut [[f64; 2]], mixes: &[Mix]) {
        let mut gains = [1.0; LONG_STEP];
        self.leveler.apply(&mut gains[..wet.len()]);
        let mut volumes = [1.0; LONG_STEP];
        self.switch.volume.apply(&mut volumes[..wet.len()]);
        let amounts = mixes.iter().zip(gains).zip(volumes);
        for ((wet, dry), ((mix, gain), volume)) in wet.iter_mut().zip(dry).zip(amounts) {
            let gain = mix.gain * gain;
            for (wet, dry) in wet.iter_mut().zip(dry) {
                *wet = (dry + (*wet * gain - dry) * mix.amount) * volume;
            }
        }
    }

    /// Passes everything on that the window shows, if it is open. `counts` says whether
    /// the output belongs to the mix.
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
            Some(sound) => tap.push(sound),
            None => tap.interrupt(),
        };
        let needs_input = is_open || self.leveler.is_listening();
        pass_on(&shared.input, needs_input.then_some(input));
        pass_on(&shared.output, is_open.then_some(output));
        pass_on(&shared.auxiliary, auxiliary.filter(|_| is_open));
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
            shared.set_auto_gain(self.leveler.shown());
            for (follower, activity) in self.followers.iter().zip(&shared.activity) {
                follower.show(activity);
            }
        }
    }

    /// Brings everything up to date with the parameters and with the sound that
    /// is about to be processed.
    fn follow(
        &mut self,
        params: &EqParams,
        shared: &Shared,
        frames: &[[f64; 2]],
        auxiliary: &Auxiliary,
    ) {
        let samples = frames.len() as u32;
        let allows_dynamics = params.allows_dynamics();
        let scale = params.advance_scale(samples);
        let mut all_dynamics: AllDynamics = [None; BAND_COUNT];
        let bands = params.bands.iter().zip(&mut self.bands);
        for (index, (params, band)) in bands.enumerate() {
            let follower = &mut self.followers[index];
            if !params.is_active() {
                *band = None;
                follower.follow(None, frames);
                continue;
            }
            if band.is_none() {
                // Nobody has heard where the band was before.
                params.finish_moving();
            }
            let mut filter = params.advance(samples);
            // This also scales what the dynamics do.
            filter.scale = scale;
            let dynamics = params
                .advance_dynamics(&filter, samples)
                .filter(|_| allows_dynamics);
            let shift_db = match &dynamics {
                Some(_) => {
                    let sound = params.dynamics.sound.value();
                    let sound = picked(sound, frames, auxiliary);
                    follower.follow(dynamics.as_ref(), &sound[..frames.len()])
                }
                None => follower.follow(None, frames),
            };
            *band = Some(MovedBand {
                settings: (filter, params.placement.value().into()),
                shift_db,
            });
            all_dynamics[index] = dynamics;
        }
        self.apply_bands();
        self.level(params, shared, &all_dynamics, frames.len());

        let output_gain = advance(&params.output_gain, samples);
        self.output_gain.glide(output_gain.into(), frames.len());
        let step = self.ramp_step();
        self.wet.set_target(f64::from(!params.bypass.value()), step);
        let polarity = if params.invert_phase.value() {
            -1.0
        } else {
            1.0
        };
        self.polarity.set_target(polarity, 2.0 * step);
    }

    /// Passes `bands` on to what runs them.
    fn apply_bands(&mut self) {
        match &mut self.linear {
            Some(linear) => linear.set_bands(self.bands.iter().flatten().copied()),
            None => {
                for (runner, band) in self.runners.iter_mut().zip(self.bands) {
                    runner.follow(band.map(|band| band.now()), self.sample_rate);
                }
            }
        }
    }

    fn follow_listener(&mut self, params: &EqParams, listen: Option<Listen>, samples: u32) {
        let band = match listen.map(|listen| listen.source) {
            // A bypassed EQ changes nothing, so then there is only the range.
            Some(ListenSource::Band(index)) if !params.bypass.value() => {
                self.bands[index].map(|band| (index, band.now()))
            }
            _ => None,
        };
        let range = listen.map(|listen| listen.range);
        self.listener.follow(range, band, self.sample_rate, samples);
    }

    /// Lets the auto gain follow the bands.
    fn level(
        &mut self,
        params: &EqParams,
        shared: &Shared,
        dynamics: &AllDynamics,
        samples: usize,
    ) {
        let (leveler, input) = (&mut self.leveler, &shared.input);
        if shared.take_version_copied() {
            leveler.copy_version();
        }
        let wanted = wanted_auto_gain(params, shared);
        match &self.linear {
            // The bands need a while until they can be heard, and the gain has to
            // change together with them.
            Some(linear) => {
                let heard = linear.heard_auto_gain().unwrap_or(wanted);
                let dynamics = (heard.is_b == wanted.is_b).then_some(dynamics);
                leveler.follow(heard, linear.heard_bands(), dynamics, input, samples);
            }
            None => {
                let bands = self.bands.iter().flatten();
                leveler.follow(wanted, bands, Some(dynamics), input, samples);
            }
        }
    }

    /// Fades the sound out, changes to the new way, and fades back in.
    fn advance_switch(&mut self, samples: usize) {
        self.switch.silence = self.switch.silence.saturating_sub(samples);
        let is_silent = self.switch.volume.is_at(0.0);
        if self.is_switching() && is_silent {
            self.finish_switch();
            self.switch.silence = self.latency() as usize;
        }
        let should_play = !self.is_switching() && self.switch.silence == 0;
        let step = self.ramp_step();
        self.switch.volume.set_target(f64::from(should_play), step);
    }

    /// How far a [`Ramp`] from 0 to 1 moves per sample.
    fn ramp_step(&self) -> f64 {
        1.0 / (RAMP_TIME * self.sample_rate)
    }

    /// Changes to the new way, if there is one, and lets it start without any
    /// old audio.
    fn finish_switch(&mut self) {
        if let Some(next) = self.switch.next.take() {
            self.switch.old = std::mem::replace(&mut self.linear, next);
        }
        self.apply_bands();
        match &mut self.linear {
            Some(linear) => linear.reset(),
            None => self.runners.iter_mut().for_each(Runner::reset),
        }
    }
}

/// Fills `frames` with the samples from `start` on. A mono track counts as two
/// equal channels.
fn read(channels: &[&mut [f32]], start: usize, frames: &mut [[f64; 2]]) {
    let range = start..start + frames.len();
    let left = channels.first().and_then(|left| left.get(range.clone()));
    let right = channels.last().and_then(|right| right.get(range));
    let (Some(left), Some(right)) = (left, right) else {
        frames.fill([0.0; 2]);
        return;
    };
    // Not even infinity is smaller than itself, and NaN isn't smaller than anything.
    // One of these would stay in the filters forever.
    let clean = |sample: f32| if sample.abs() < LOUDEST { sample } else { 0.0 };
    for ((frame, left), right) in frames.iter_mut().zip(left).zip(right) {
        *frame = [clean(*left).into(), clean(*right).into()];
    }
}

/// The opposite of [`read`].
fn write(frames: &[[f64; 2]], channels: &mut [&mut [f32]], start: usize) {
    for (side, channel) in channels.iter_mut().enumerate().take(2) {
        for (sample, frame) in channel[start..].iter_mut().zip(frames) {
            *sample = frame[side] as f32;
        }
    }
}

/// The loudest sample of each channel.
fn peaks(frames: &[[f64; 2]]) -> [f32; 2] {
    let louder = |[left, right]: [f64; 2], frame: &[f64; 2]| {
        [left.max(frame[0].abs()), right.max(frame[1].abs())]
    };
    frames.iter().fold([0.0; 2], louder).map(|peak| peak as f32)
}

/// What a dynamic band hears if it reacts to `sound`.
fn picked(sound: Sound, input: &[[f64; 2]], auxiliary: &Auxiliary) -> [[f64; 2]; LONG_STEP] {
    let mut picked = [[0.0; 2]; LONG_STEP];
    for (n, (picked, frame)) in picked.iter_mut().zip(input).enumerate() {
        *picked = sound.pick(*frame, auxiliary.each_ref().map(|input| input[n]));
    }
    picked
}

/// The sound that the user listens to a part of: the original one, or what a dynamic band
/// reacts to.
fn detected(
    params: &EqParams,
    listen: Option<Listen>,
    input: &[[f64; 2]],
    auxiliary: &Auxiliary,
) -> [[f64; 2]; LONG_STEP] {
    let Some(ListenSource::Detector(index)) = listen.map(|listen| listen.source) else {
        return picked(Sound::Track, input, auxiliary);
    };
    let band = &params.bands[index];
    let sound = picked(band.dynamics.sound.value(), input, auxiliary);
    sound.map(|frame| only(band.detected_placement(), frame))
}

fn wanted_auto_gain(params: &EqParams, shared: &Shared) -> Wanted {
    Wanted {
        is_on: params.auto_gain.value(),
        is_b: shared.is_b_active(),
    }
}

/// Lets the user hear a part of a stereo signal on both sides.
fn only(placement: Placement, [left, right]: [f64; 2]) -> [f64; 2] {
    match placement {
        Placement::Stereo => [left, right],
        Placement::Left => [left; 2],
        Placement::Right => [right; 2],
        Placement::Mid => [(left + right) / 2.0; 2],
        Placement::Side => [(left - right) / 2.0; 2],
    }
}

#[cfg(test)]
mod tests {
    use std::f64::consts::TAU;

    use super::*;
    use crate::{
        choices::{DetectorRange, FilterLength, Phase, PlacementChoice, ShapeChoice, Sound},
        params::DynamicsParams,
        testing::{SAMPLE_RATE, engine, set, unused},
    };

    /// An EQ with one bell at 1 kHz.
    fn params() -> EqParams {
        let params = unused();
        set(&params.bands[0].used, true);
        set(&params.bands[0].frequency, 1_000.0);
        params
    }

    fn make_dynamic(params: &EqParams, range: f32) -> &DynamicsParams {
        let dynamics = &params.bands[0].dynamics;
        set(&dynamics.range, range);
        set(&dynamics.auto_thresholds, false);
        set(&dynamics.min_threshold, -30.0);
        set(&dynamics.max_threshold, -15.0);
        dynamics
    }

    /// Runs the engine on what `input` gives for each sample: the sound of the
    /// track, and that on channel 4. Returns the left output.
    fn run(
        engine: &mut Engine,
        params: &EqParams,
        samples: usize,
        input: impl Fn(usize) -> (f64, f64),
    ) -> Vec<f64> {
        run_with(&Shared::default(), engine, params, samples, input)
    }

    /// The same, but this can go on with the sound that came before.
    fn run_with(
        shared: &Shared,
        engine: &mut Engine,
        params: &EqParams,
        samples: usize,
        input: impl Fn(usize) -> (f64, f64),
    ) -> Vec<f64> {
        let mut output = Vec::new();
        for start in (0..samples).step_by(SHORT_STEP) {
            let sound: [_; SHORT_STEP] = std::array::from_fn(|n| input(start + n));
            let mut frames = sound.map(|(sample, _)| [sample; 2]);
            let mut auxiliary = SILENCE;
            for (frame, (_, sample)) in auxiliary[0].iter_mut().zip(sound) {
                *frame = [0.0, sample];
            }
            engine.process_step(params, shared, &mut frames, &auxiliary);
            output.extend(frames.map(|[left, _]| left));
        }
        output
    }

    fn sine(level_db: f64) -> impl Fn(usize) -> f64 {
        let peak = 10f64.powf(level_db / 20.0);
        move |n| peak * (TAU * 1_000.0 * n as f64 / SAMPLE_RATE).sin()
    }

    /// The level of the last part of a sine, in dB.
    fn level_db(output: &[f64]) -> f64 {
        let end = &output[output.len() - 4_800..];
        let power = end.iter().map(|x| x * x).sum::<f64>() / end.len() as f64;
        10.0 * (2.0 * power).log10()
    }

    fn use_linear_phase(params: &EqParams, length: FilterLength) {
        set(&params.phase, Phase::Linear);
        set(&params.filter_length, length);
    }

    #[test]
    fn a_dynamic_band_changes_only_loud_sound() {
        for linear in [false, true] {
            let params = params();
            make_dynamic(&params, -9.0);
            if linear {
                use_linear_phase(&params, FilterLength::Samples4096);
            }
            for (level, change) in [(-50.0, 0.0), (-10.0, -9.0)] {
                let sound = sine(level);
                let output = run(&mut engine(&params), &params, 96_000, |n| (sound(n), 0.0));
                let measured = level_db(&output) - level;
                assert!(
                    (measured - change).abs() < 0.1,
                    "{measured} dB, not {change}"
                );
            }
        }
    }

    #[test]
    fn another_track_can_move_the_gain() {
        use {PlacementChoice::*, Sound::*};
        let params = params();
        let dynamics = make_dynamic(&params, -9.0);
        let (loud, quiet) = (sine(-10.0), sine(-50.0));
        for (sound, placement, change) in [
            (Track, Stereo, 0.0),
            (Channels34, Stereo, -9.0),
            // The left one of these two is silent.
            (Channels34, Left, 0.0),
            (Channel3, Left, 0.0),
            (Channel4, Left, -9.0),
        ] {
            set(&dynamics.sound, sound);
            set(&params.bands[0].placement, placement);
            let output = run(&mut engine(&params), &params, 96_000, |n| {
                (quiet(n), loud(n))
            });
            let measured = level_db(&output) + 50.0;
            assert!(
                (measured - change).abs() < 0.1,
                "{measured} dB with {sound:?}, {placement:?}"
            );
        }
    }

    #[test]
    fn the_full_range_takes_the_other_track_as_it_is() {
        use {DetectorRange::*, PlacementChoice::*};
        let params = params();
        let band = &params.bands[0];
        // This filter has nothing to do with the sound at 1 kHz.
        set(&band.shape, ShapeChoice::HighShelf);
        set(&band.frequency, 10_000.0);
        set(&band.gain, 6.0);
        let dynamics = make_dynamic(&params, -9.0);
        set(&dynamics.sound, Sound::Channels34);
        for (range, placement, shift) in [
            (Band, Stereo, 0.0),
            (Full, Stereo, -9.0),
            // The left channel of the other track is silent.
            (Full, Left, -9.0),
        ] {
            set(&dynamics.detector_range, range);
            set(&band.placement, placement);
            let mut engine = engine(&params);
            let loud = sine(-10.0);
            run(&mut engine, &params, 48_000, |n| (0.0, loud(n)));
            let moved = engine.bands[0].unwrap().shift_db;
            assert!(
                (moved - shift).abs() < 0.1,
                "{moved} dB with {range:?}, {placement:?}"
            );
        }
    }

    #[test]
    fn the_scale_multiplies_what_a_band_does() {
        for linear in [false, true] {
            // A gain of 6 dB, and up to 2 dB less for loud sounds.
            for (scale, gain) in [(0.0, 0.0), (50.0, 2.0), (100.0, 4.0), (200.0, 8.0)] {
                let params = params();
                set(&params.bands[0].gain, 6.0);
                make_dynamic(&params, -2.0);
                set(&params.scale, scale);
                if linear {
                    use_linear_phase(&params, FilterLength::Samples4096);
                }
                let sound = sine(-10.0);
                let output = run(&mut engine(&params), &params, 96_000, |n| (sound(n), 0.0));
                let measured = level_db(&output) + 10.0;
                assert!((measured - gain).abs() < 0.1, "{measured} dB at {scale} %");
            }
        }
    }

    #[test]
    fn dynamics_can_be_turned_off() {
        let params = params();
        let dynamics = make_dynamic(&params, -9.0);
        let sound = sine(-10.0);
        let mut engine = engine(&params);
        run(&mut engine, &params, 48_000, |n| (sound(n), 0.0));
        set(&dynamics.on, false);
        let output = run(&mut engine, &params, 48_000, |n| (sound(n), 0.0));
        assert!((level_db(&output) + 10.0).abs() < 0.01);
    }

    /// The goal of the reported latency: a track with linear phase plays exactly
    /// together with a copy that has no EQ.
    #[test]
    fn linear_phase_only_delays_what_it_does_not_change() {
        for bypass in [false, true] {
            let params = params();
            use_linear_phase(&params, FilterLength::Samples8192);
            set(&params.bypass, bypass);
            // Bypassed, even a large gain should change nothing.
            set(&params.bands[0].gain, if bypass { 12.0 } else { 0.0 });
            let mut engine = engine(&params);
            let latency = engine.latency() as usize;
            assert_eq!(latency, 5_120);
            let sound = |n: usize| ((n * n) as f64 * 1e-4).sin();
            let output = run(&mut engine, &params, 24_000, |n| (sound(n), 0.0));
            for (n, output) in output.iter().enumerate() {
                let expected = n.checked_sub(latency).map_or(0.0, sound);
                assert!((output - expected).abs() < 1e-9, "{output} at {n}");
            }
        }
    }

    #[test]
    fn auto_gain_keeps_the_level() {
        for (linear, is_dynamic) in [(false, false), (true, false), (false, true), (true, true)] {
            let params = params();
            set(&params.auto_gain, true);
            set(&params.bands[0].gain, 12.0);
            if is_dynamic {
                make_dynamic(&params, -9.0);
            }
            if linear {
                use_linear_phase(&params, FilterLength::Samples4096);
            }
            let sound = sine(-10.0);
            let mut engine = engine(&params);
            // The output gain still works.
            for (output_gain, bypass, wanted) in
                [(0.0, false, -10.0), (6.0, false, -4.0), (6.0, true, -10.0)]
            {
                set(&params.output_gain, output_gain);
                set(&params.bypass, bypass);
                let output = run(&mut engine, &params, 96_000, |n| (sound(n), 0.0));
                let level = level_db(&output);
                assert!(
                    (level - wanted).abs() < 0.2,
                    "{level} dB, not {wanted}, linear: {linear}, dynamic: {is_dynamic}"
                );
            }
        }
    }

    /// Turning a deep cut on and off also moves the auto gain far. At the wrong
    /// moment, that would make a loud bang.
    #[test]
    fn auto_gain_does_not_bang() {
        for linear in [false, true] {
            let params = params();
            set(&params.auto_gain, true);
            set(&params.bands[0].gain, -24.0);
            if linear {
                use_linear_phase(&params, FilterLength::Samples4096);
            }
            let mut engine = engine(&params);
            let sound = sine(0.0);
            run(&mut engine, &params, 48_000, |n| (sound(n), 0.0));
            for on in [false, true, false, true] {
                set(&params.bands[0].on, on);
                let output = run(&mut engine, &params, 48_000, |n| (sound(n), 0.0));
                let loudest = output.iter().fold(0.0, |most: f64, x| most.max(x.abs()));
                assert!(loudest < 1.25, "{loudest}, linear: {linear}, on: {on}");
                assert!(level_db(&output).abs() < 0.1);
            }
        }
    }

    /// Switching between A and B should never change the loudness, not even for a
    /// moment while the auto gain gets to know the other version.
    #[test]
    fn auto_gain_knows_both_versions() {
        for linear in [false, true] {
            let params = params();
            set(&params.auto_gain, true);
            // One version takes 9 dB away from the sound, the other one adds 6.
            let choose = |is_b: bool| {
                make_dynamic(&params, if is_b { 6.0 } else { -9.0 });
            };
            choose(false);
            if linear {
                use_linear_phase(&params, FilterLength::Samples4096);
            }
            let (shared, mut engine) = (Shared::default(), engine(&params));
            let sound = sine(-10.0);
            let mut play =
                |samples| run_with(&shared, &mut engine, &params, samples, |n| (sound(n), 0.0));
            play(96_000);
            for (turn, is_b) in [true, false, true, false].into_iter().enumerate() {
                shared.set_b_active(is_b);
                choose(is_b);
                let output = play(24_000);
                for (n, part) in output.chunks(480).enumerate() {
                    let level = part.iter().fold(0.0, |most: f64, x| most.max(x.abs()));
                    let wrong = 20.0 * level.log10() + 10.0;
                    // The gain falls within a few milliseconds. The very first time, it
                    // also needs a moment to find out what the other version does.
                    let delay = if linear { 7 } else { 0 };
                    let is_known = n >= delay + if turn == 0 { 4 } else { 2 };
                    // Getting louder takes a while, so that nothing bangs.
                    let is_settled = n >= 20;
                    assert!(
                        (wrong < 1.0 || !is_known) && (wrong > -1.0 || !is_settled),
                        "{wrong} dB after {} ms, turn: {turn}, linear: {linear}",
                        n * 10
                    );
                }
                play(48_000);
            }
        }
    }

    /// While the auto gain is off in one version, the sound can change. Back in the
    /// other version, the gain should be right for that.
    #[test]
    fn auto_gain_listens_while_only_the_other_version_uses_it() {
        let params = params();
        set(&params.auto_gain, true);
        set(&params.bands[0].gain, 12.0);
        let (shared, mut engine) = (Shared::default(), engine(&params));
        // The band doesn't change 100 Hz.
        let low = |n: usize| 0.3 * (TAU * 100.0 * n as f64 / SAMPLE_RATE).sin();
        run_with(&shared, &mut engine, &params, 480_000, |n| (low(n), 0.0));
        assert!(engine.leveler.shown().unwrap().abs() < 0.5);

        shared.set_b_active(true);
        set(&params.auto_gain, false);
        let sound = sine(-10.0);
        let output = run_with(&shared, &mut engine, &params, 960_000, |n| (sound(n), 0.0));
        assert!((level_db(&output) - 2.0).abs() < 0.1);
        assert_eq!(engine.leveler.shown(), None);

        shared.set_b_active(false);
        set(&params.auto_gain, true);
        let output = run_with(&shared, &mut engine, &params, 9_600, |n| (sound(n), 0.0));
        assert!((level_db(&output) + 10.0).abs() < 0.3);
    }

    #[test]
    fn switching_the_phase_does_not_click() {
        let params = params();
        set(&params.bands[0].gain, 6.0);
        let mut engine = engine(&params);
        let sound = sine(0.0);
        let mut output = run(&mut engine, &params, 24_000, |n| (sound(n), 0.0));
        for length in [Some(4_096), Some(8_192), None] {
            let linear = length.map(|length| Box::new(Linear::new(length, SAMPLE_RATE)));
            engine.switch_to(linear);
            let start = output.len();
            let more = run(&mut engine, &params, 24_000, |n| (sound(start + n), 0.0));
            output.extend(more);
            assert_eq!(engine.linear_length(), length);
            assert!((level_db(&output) - 6.0).abs() < 0.05);
        }
        // Between two samples, the sine itself moves at most this far.
        let steepest = 1.995 * TAU * 1_000.0 / SAMPLE_RATE;
        for pair in output[12_000..].windows(2) {
            assert!((pair[1] - pair[0]).abs() < steepest * 1.02);
        }
    }
}
