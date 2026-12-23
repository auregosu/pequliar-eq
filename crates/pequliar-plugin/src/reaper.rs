// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! Asks REAPER for the sample rate of the project.
//!
//! CLAP only tells a plugin at which rate it runs. That is the rate of the audio
//! device, which can differ from the one in REAPER's project settings. But
//! REAPER lets CLAP plugins call its own functions, as described in
//! `reaper_plugin.h` of its SDK.

use std::{
    ffi::{CStr, c_char, c_int, c_void},
    ptr,
};

use nice_plug::wrapper::clap::clap_host;

/// The start of `reaper_plugin_info_t`.
#[repr(C)]
struct ReaperInfo {
    caller_version: c_int,
    main_window: *mut c_void,
    register: *const c_void,
    get_function: Option<unsafe extern "C" fn(*const c_char) -> *const c_void>,
}

type GetProjectInfo =
    unsafe extern "C" fn(project: *mut c_void, name: *const c_char, value: f64, set: bool) -> f64;
type GetContext = unsafe extern "C" fn(host: *const clap_host, what: c_int) -> *mut c_void;

/// Tells `clap_get_reaper_context` to return the project.
const PROJECT: c_int = 3;

/// The DAW, which may or may not be REAPER.
pub struct Daw(*const clap_host);

// SAFETY: The DAW keeps the host alive as long as the plugin, and `project_rate`
// demands the main thread.
unsafe impl Send for Daw {}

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
        // SAFETY: The names and types below are the ones from REAPER's SDK.
        unsafe {
            let host = self.0.as_ref()?;
            let info = (host.get_extension?)(host, c"cockos.reaper_extension".as_ptr());
            let get_function = info.cast::<ReaperInfo>().as_ref()?.get_function?;
            let function = |name: &CStr| {
                let function = get_function(name.as_ptr());
                (!function.is_null()).then_some(function)
            };

            let get_info: GetProjectInfo = std::mem::transmute(function(c"GetSetProjectInfo")?);
            // Several projects can be open. Null stands for the visible one.
            let project =
                function(c"clap_get_reaper_context").map_or(ptr::null_mut(), |function| {
                    let get_context: GetContext = std::mem::transmute(function);
                    get_context(host, PROJECT)
                });
            let get = |name: &CStr| get_info(project, name.as_ptr(), 0.0, false);

            let is_used = get(c"PROJECT_SRATE_USE") != 0.0;
            let rate = get(c"PROJECT_SRATE") as f32;
            (is_used && (8_000.0..=1_000_000.0).contains(&rate)).then_some(rate)
        }
    }
}
