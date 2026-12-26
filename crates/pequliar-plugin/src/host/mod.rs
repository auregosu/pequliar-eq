// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What Pequliar has to know about the DAW, beyond what nice-plug offers.

mod clap_entry;
mod reaper;

pub use clap_entry::clap_host;
#[cfg(test)]
pub use reaper::Receive;
pub use reaper::{Daw, Routing};
