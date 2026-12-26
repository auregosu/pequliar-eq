// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Finds out whether Shift, Ctrl and Alt are held.
//!
//! A window only hears about keys while it has the keyboard, and the DAW often
//! has it instead. So this asks the system directly.
//!
//! On a Mac, Cmd does what Ctrl does elsewhere, and Alt is called Option.

use egui::{Id, Ui};

pub const COMMAND: &str = if cfg!(target_os = "macos") {
    "Cmd"
} else {
    "Ctrl"
};
pub const ALT: &str = if cfg!(target_os = "macos") {
    "Option"
} else {
    "Alt"
};

#[derive(Debug, Clone, Copy, Default)]
struct Held {
    shift: bool,
    command: bool,
    alt: bool,
}

#[derive(Default)]
pub struct Keyboard {
    system: Option<system::Connection>,
}

impl Keyboard {
    /// Call this when the window opens.
    pub fn connect() -> Self {
        Self {
            system: system::Connection::open(),
        }
    }

    /// Call this at the start of every frame.
    pub fn update(&self, ui: &Ui) {
        // While typing a number, these keys only belong to the text.
        let held = if ui.text_edit_focused() {
            Held::default()
        } else {
            let held = self.system.as_ref().and_then(system::Connection::held);
            held.unwrap_or_else(|| {
                ui.input(|input| Held {
                    shift: input.modifiers.shift,
                    command: input.modifiers.command,
                    alt: input.modifiers.alt,
                })
            })
        };
        ui.data_mut(|data| data.insert_temp(id(), held));
    }
}

/// Shift lets the user listen to a part of the spectrum.
pub fn shift_held(ui: &Ui) -> bool {
    held(ui).shift
}

/// Ctrl keeps a dragged band on one axis, and is part of shortcuts.
pub fn command_held(ui: &Ui) -> bool {
    held(ui).command
}

/// Alt makes everything move in finer steps.
pub fn alt_held(ui: &Ui) -> bool {
    held(ui).alt
}

fn held(ui: &Ui) -> Held {
    ui.data(|data| data.get_temp(id())).unwrap_or_default()
}

fn id() -> Id {
    Id::unique("held keys")
}

#[cfg(target_os = "linux")]
mod system {
    use super::Held;
    use x11rb::{
        connection::Connection as _,
        protocol::xproto::{ConnectionExt as _, KeyButMask, Window},
        rust_connection::RustConnection,
    };

    /// To the display server.
    pub struct Connection {
        connection: RustConnection,
        root: Window,
    }

    impl Connection {
        pub fn open() -> Option<Self> {
            let (connection, screen) = x11rb::connect(None).ok()?;
            let root = connection.setup().roots.get(screen)?.root;
            Some(Self { connection, root })
        }

        /// The state of the mouse includes the keys that change what it does.
        pub fn held(&self) -> Option<Held> {
            let pointer = self.connection.query_pointer(self.root).ok()?;
            let keys = pointer.reply().ok()?.mask;
            Some(Held {
                shift: keys.contains(KeyButMask::SHIFT),
                command: keys.contains(KeyButMask::CONTROL),
                alt: keys.contains(KeyButMask::MOD1),
            })
        }
    }
}

#[cfg(target_os = "windows")]
mod system {
    use super::Held;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, VIRTUAL_KEY, VK_CONTROL, VK_MENU, VK_SHIFT,
    };

    /// Windows answers without one.
    pub struct Connection;

    impl Connection {
        pub fn open() -> Option<Self> {
            Some(Self)
        }

        pub fn held(&self) -> Option<Held> {
            Some(Held {
                shift: is_down(VK_SHIFT),
                command: is_down(VK_CONTROL),
                alt: is_down(VK_MENU),
            })
        }
    }

    fn is_down(key: VIRTUAL_KEY) -> bool {
        // SAFETY: this only reads a number and accepts every key.
        let state = unsafe { GetAsyncKeyState(key.into()) };
        // The highest bit says that the key is down, which makes it negative.
        state < 0
    }
}

#[cfg(target_os = "macos")]
mod system {
    use super::Held;
    use objc2_app_kit::{NSEvent, NSEventModifierFlags};

    /// macOS answers without one.
    pub struct Connection;

    impl Connection {
        pub fn open() -> Option<Self> {
            Some(Self)
        }

        pub fn held(&self) -> Option<Held> {
            let keys = NSEvent::modifierFlags_class();
            Some(Held {
                shift: keys.contains(NSEventModifierFlags::Shift),
                command: keys.contains(NSEventModifierFlags::Command),
                alt: keys.contains(NSEventModifierFlags::Option),
            })
        }
    }
}
