// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! Asks REAPER for the sample rate of the project, and for the name and the channels
//! of the track.
//!
//! CLAP only tells a plugin at which rate it runs. That is the rate of the audio
//! device, which can differ from the one in REAPER's project settings. It also
//! doesn't tell which track sends its sound to which input. But REAPER lets CLAP
//! plugins call its own functions, as described in `reaper_plugin.h` of its SDK.

use std::{
    ffi::{CStr, c_char, c_int, c_void},
    ops::RangeInclusive,
    ptr,
};

use nice_plug::wrapper::clap::clap_host;

/// The start of `reaper_plugin_info_t`.
#[repr(C)]
struct ReaperInfo {
    caller_version: c_int,
    main_window: *mut c_void,
    register: *const c_void,
    get_function: Option<GetFunction>,
}

type GetFunction = unsafe extern "C" fn(name: *const c_char) -> *const c_void;
type GetContext = unsafe extern "C" fn(host: *const clap_host, what: c_int) -> *mut c_void;
type GetProjectInfo =
    unsafe extern "C" fn(project: *mut c_void, name: *const c_char, value: f64, set: bool) -> f64;
type CountSends = unsafe extern "C" fn(track: *mut c_void, category: c_int) -> c_int;
type GetSendInfo = unsafe extern "C" fn(
    track: *mut c_void,
    category: c_int,
    index: c_int,
    name: *const c_char,
) -> f64;
type GetReceiveName =
    unsafe extern "C" fn(track: *mut c_void, index: c_int, name: *mut c_char, size: c_int) -> bool;
type GetTrackName =
    unsafe extern "C" fn(track: *mut c_void, name: *mut c_char, size: c_int) -> bool;

// What `clap_get_reaper_context` can return.
const TRACK: c_int = 1;
const PROJECT: c_int = 3;
const CHANNEL_COUNT: c_int = 5;

/// The sends that arrive at a track.
const RECEIVES: c_int = -1;

/// The track that the plugin is on, and its channels.
#[derive(Debug, Clone, PartialEq)]
pub struct Routing {
    /// REAPER numbers the tracks that the user hasn't named. `None` for a plugin
    /// on an item.
    pub track_name: Option<String>,
    pub channel_count: usize,
    pub receives: Vec<Receive>,
}

/// A send that arrives at the track.
#[derive(Debug, Clone, PartialEq)]
pub struct Receive {
    /// Where it arrives, counted from 1.
    pub channels: RangeInclusive<usize>,
    /// The name of the track that it comes from.
    pub name: String,
}

impl Routing {
    pub fn has(&self, channels: &RangeInclusive<usize>) -> bool {
        *channels.end() <= self.channel_count
    }

    /// The names of the tracks that can be heard on these channels.
    pub fn sources(&self, channels: &RangeInclusive<usize>) -> Vec<&str> {
        self.receives
            .iter()
            .filter(|receive| {
                receive.channels.start() <= channels.end()
                    && channels.start() <= receive.channels.end()
            })
            .map(|receive| receive.name.as_str())
            .collect()
    }
}

/// The DAW, which may or may not be REAPER.
pub struct Daw(*const clap_host);

// SAFETY: The DAW keeps the host alive as long as the plugin, and everything
// that uses it demands the main thread.
unsafe impl Send for Daw {}
unsafe impl Sync for Daw {}

impl Daw {
    /// `host` must be null or stay valid for as long as this exists.
    pub unsafe fn new(host: *const clap_host) -> Self {
        Self(host)
    }

    /// The sample rate in the project settings. `None` if the project just uses
    /// the one of the audio device, or if this isn't REAPER.
    ///
    /// # Safety
    ///
    /// Only call this on the main thread, after the plugin was initialized.
    pub unsafe fn project_rate(&self) -> Option<f32> {
        // SAFETY: The names and types are the ones from REAPER's SDK.
        unsafe {
            let reaper = self.reaper()?;
            let get_info: GetProjectInfo = reaper.function(c"GetSetProjectInfo")?;
            // Several projects can be open. Null stands for the visible one.
            let project = reaper.context(PROJECT).unwrap_or(ptr::null_mut());
            let get = |name: &CStr| get_info(project, name.as_ptr(), 0.0, false);

            let is_used = get(c"PROJECT_SRATE_USE") != 0.0;
            let rate = get(c"PROJECT_SRATE") as f32;
            (is_used && (8_000.0..=1_000_000.0).contains(&rate)).then_some(rate)
        }
    }

    /// `None` if this isn't REAPER.
    ///
    /// # Safety
    ///
    /// Only call this on the main thread, after the plugin was initialized.
    pub unsafe fn routing(&self) -> Option<Routing> {
        // SAFETY: The names and types are the ones from REAPER's SDK.
        unsafe {
            let reaper = self.reaper()?;
            // This one is a number that comes as a pointer.
            let channel_count = reaper.context(CHANNEL_COUNT)? as usize;
            if channel_count == 0 {
                return None;
            }
            // A plugin on an item has no track, so nothing sends to it.
            let track = reaper.context(TRACK).filter(|track| !track.is_null());
            Some(Routing {
                track_name: track.and_then(|track| reaper.track_name(track)),
                channel_count,
                receives: track
                    .and_then(|track| reaper.receives(track))
                    .unwrap_or_default(),
            })
        }
    }

    unsafe fn reaper(&self) -> Option<Reaper> {
        // SAFETY: The host is valid, and only REAPER knows this extension.
        unsafe {
            let host = self.0.as_ref()?;
            let info = (host.get_extension?)(host, c"cockos.reaper_extension".as_ptr());
            Some(Reaper {
                host: self.0,
                get_function: info.cast::<ReaperInfo>().as_ref()?.get_function?,
            })
        }
    }
}

struct Reaper {
    host: *const clap_host,
    get_function: GetFunction,
}

impl Reaper {
    /// `F` must be the type of a pointer to the function with this name.
    unsafe fn function<F: Copy>(&self, name: &CStr) -> Option<F> {
        const { assert!(size_of::<F>() == size_of::<*const c_void>()) };
        // SAFETY: The caller knows the type, and the pointers are equally large.
        unsafe {
            let function = (self.get_function)(name.as_ptr());
            (!function.is_null()).then(|| std::mem::transmute_copy(&function))
        }
    }

    /// `None` before REAPER 6.80.
    unsafe fn context(&self, what: c_int) -> Option<*mut c_void> {
        // SAFETY: This is the type from REAPER's SDK.
        unsafe {
            let get_context: GetContext = self.function(c"clap_get_reaper_context")?;
            Some(get_context(self.host, what))
        }
    }

    unsafe fn track_name(&self, track: *mut c_void) -> Option<String> {
        // SAFETY: This is the type from REAPER's SDK, and `track` comes from REAPER
        // just now.
        unsafe {
            let get_name: GetTrackName = self.function(c"GetTrackName")?;
            read_name(|name, size| get_name(track, name, size))
        }
    }

    unsafe fn receives(&self, track: *mut c_void) -> Option<Vec<Receive>> {
        // SAFETY: These are the types from REAPER's SDK, and `track` comes from
        // REAPER just now.
        unsafe {
            let count: CountSends = self.function(c"GetTrackNumSends")?;
            let get_info: GetSendInfo = self.function(c"GetTrackSendInfo_Value")?;
            let get_name: GetReceiveName = self.function(c"GetTrackReceiveName")?;
            let receive = |index: c_int| {
                let get = |name: &CStr| get_info(track, RECEIVES, index, name.as_ptr()) as i32;
                let channels = received_channels(get(c"I_SRCCHAN"), get(c"I_DSTCHAN"))?;
                Some(Receive {
                    channels,
                    name: read_name(|name, size| get_name(track, index, name, size))?,
                })
            };
            Some((0..count(track, RECEIVES)).filter_map(receive).collect())
        }
    }
}

/// Gives `write` some space for a name, and reads what it writes there. `None` if
/// there is no name.
fn read_name(write: impl FnOnce(*mut c_char, c_int) -> bool) -> Option<String> {
    let mut name = [0; 256];
    let is_written = write(name.as_mut_ptr().cast(), name.len() as c_int);
    let name = CStr::from_bytes_until_nul(&name).ok()?;
    let name = name.to_string_lossy().into_owned();
    (is_written && !name.is_empty()).then_some(name)
}

/// Reads `I_SRCCHAN` and `I_DSTCHAN` of a send. `None` if it carries no audio.
fn received_channels(source: i32, target: i32) -> Option<RangeInclusive<usize>> {
    /// Mixes everything down to a single channel.
    const TO_MONO: i32 = 1 << 10;

    if source < 0 {
        return None;
    }
    let count = match source >> 10 {
        _ if target & TO_MONO != 0 => 1,
        // Stereo, or a single channel that arrives on both sides.
        0 | 1 => 2,
        pairs => 2 * pairs as usize,
    };
    let first = (target & 0x3ff) as usize + 1;
    Some(first..=first + count - 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sends_arrive_at_the_right_channels() {
        for (source, target, channels) in [
            (-1, 0, None),
            (0, 0, Some(1..=2)),
            (0, 2, Some(3..=4)),
            // Only channel 1 of the other track, to both sides and to one.
            (1 << 10, 2, Some(3..=4)),
            (1 << 10, 3 | 1 << 10, Some(4..=4)),
            // Four channels.
            (2 << 10, 2, Some(3..=6)),
        ] {
            assert_eq!(received_channels(source, target), channels);
        }
    }

    #[test]
    fn channels_know_where_they_come_from() {
        let receive = |channels, name: &str| Receive {
            channels,
            name: name.to_owned(),
        };
        let routing = Routing {
            track_name: Some("Bass".to_owned()),
            channel_count: 6,
            receives: vec![
                receive(3..=4, "Kick"),
                receive(4..=4, "Snare"),
                receive(5..=8, "Drums"),
            ],
        };
        assert_eq!(routing.sources(&(3..=4)), ["Kick", "Snare"]);
        assert_eq!(routing.sources(&(3..=3)), ["Kick"]);
        assert_eq!(routing.sources(&(7..=8)), ["Drums"]);
        assert!(routing.has(&(5..=6)));
        assert!(!routing.has(&(7..=7)));
    }
}
