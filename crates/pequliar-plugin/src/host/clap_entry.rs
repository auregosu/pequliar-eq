// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Where a DAW enters the library.
//!
//! This does the same as `nice_export_clap!`, except that it also lets the
//! plugin know its host. nice-plug keeps that to itself, but `reaper.rs` needs
//! it.

use std::{
    cell::Cell,
    ffi::{CStr, c_char, c_void},
    ptr,
    sync::{Arc, OnceLock},
};

use nice_plug::wrapper::{
    clap::{
        CLAP_PLUGIN_FACTORY_ID, CLAP_VERSION, PluginDescriptor, Wrapper, clap_host as ClapHost,
        clap_plugin, clap_plugin_descriptor, clap_plugin_entry, clap_plugin_factory,
    },
    setup_logger,
};

use crate::Pequliar;

thread_local! {
    /// The host of the plugin that is being created on this thread.
    static HOST: Cell<*const ClapHost> = const { Cell::new(ptr::null()) };
}

/// Only [`Pequliar::default`] can use this. It is null in a VST3 and outside of a DAW.
pub fn clap_host() -> *const ClapHost {
    HOST.get()
}

/// The CLAP plugin's entry point.
#[unsafe(no_mangle)]
#[used]
pub static clap_entry: clap_plugin_entry = clap_plugin_entry {
    clap_version: CLAP_VERSION,
    init: Some(init),
    deinit: Some(deinit),
    get_factory: Some(get_factory),
};

static FACTORY: clap_plugin_factory = clap_plugin_factory {
    get_plugin_count: Some(get_plugin_count),
    get_plugin_descriptor: Some(get_plugin_descriptor),
    create_plugin: Some(create_plugin),
};

fn descriptor() -> &'static PluginDescriptor {
    static DESCRIPTOR: OnceLock<PluginDescriptor> = OnceLock::new();
    DESCRIPTOR.get_or_init(PluginDescriptor::for_plugin::<Pequliar>)
}

extern "C" fn init(_path: *const c_char) -> bool {
    setup_logger::<Pequliar>();
    true
}

extern "C" fn deinit() {}

unsafe extern "C" fn get_factory(id: *const c_char) -> *const c_void {
    // SAFETY: The DAW passes null or a valid string.
    if !id.is_null() && unsafe { CStr::from_ptr(id) } == CLAP_PLUGIN_FACTORY_ID {
        (&raw const FACTORY).cast()
    } else {
        ptr::null()
    }
}

unsafe extern "C" fn get_plugin_count(_factory: *const clap_plugin_factory) -> u32 {
    1
}

unsafe extern "C" fn get_plugin_descriptor(
    _factory: *const clap_plugin_factory,
    index: u32,
) -> *const clap_plugin_descriptor {
    if index == 0 {
        descriptor().clap_plugin_descriptor()
    } else {
        ptr::null()
    }
}

unsafe extern "C" fn create_plugin(
    _factory: *const clap_plugin_factory,
    host: *const ClapHost,
    id: *const c_char,
) -> *const clap_plugin {
    // SAFETY: The DAW passes null or a valid string, and a host that outlives
    // the plugin.
    unsafe {
        if id.is_null() || CStr::from_ptr(id) != descriptor().clap_id() {
            return ptr::null();
        }
        HOST.set(host);
        let wrapper = Wrapper::<Pequliar>::new(host);
        HOST.set(ptr::null());
        // nice-plug takes this back when the DAW destroys the plugin.
        (*Arc::into_raw(wrapper)).clap_plugin.as_ptr()
    }
}
