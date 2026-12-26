// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Everything that happens on the audio thread. It must finish on time, or the sound drops
//! out. So nothing in here allocates memory, waits for a lock or uses files.
//!
//! [`Engine`] is where to start. The filters and all other calculations with sound are in
//! the crate `pequliar-dsp`.

mod buffers;
mod engine;
mod linear;
mod listener;

pub use engine::Engine;
pub use linear::{LONGEST_WITH_DYNAMICS, LinearMode};
