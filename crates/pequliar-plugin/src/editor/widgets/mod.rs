// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Knobs, menus, buttons and the like.
//!
//! Many of them take several parameters: the same one of each selected band. They show the
//! first one, and change all of them together.

pub mod button;
pub mod fade;
pub mod fill;
pub mod icons;
mod knob;
pub mod menu;
mod movement;
mod number;

pub use button::{colored_button, entry, icon_button, icon_switch, pressed_button, toggle};
pub use icons::Icon;
pub use knob::{gain_knob, knob, slider};
pub use menu::{choice, choices, context_menu, dropdown};
pub use movement::{Quantity, Slide, WHEEL_PAUSE, speed, wheel, wheel_clicks};
pub use number::{typed_number, typed_value};
