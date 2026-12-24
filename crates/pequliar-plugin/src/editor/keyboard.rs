// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! Finds out whether Shift, Ctrl and Alt are held.
//!
//! A window only hears about keys while it has the keyboard, and the DAW often
//! has it instead. So on Linux this asks the display server directly.

use egui::{Id, Ui};

#[derive(Debug, Clone, Copy, Default)]
struct Held {
    shift: bool,
    ctrl: bool,
    alt: bool,
}

#[derive(Default)]
pub struct Keyboard {
    #[cfg(target_os = "linux")]
    server: Option<server::Connection>,
}

impl Keyboard {
    /// Call this when the window opens.
    pub fn connect() -> Self {
        Self {
            #[cfg(target_os = "linux")]
            server: server::Connection::open(),
        }
    }

    /// Call this at the start of every frame.
    pub fn update(&self, ui: &Ui) {
        #[cfg(target_os = "linux")]
        let held = self.server.as_ref().and_then(server::Connection::held);
        #[cfg(not(target_os = "linux"))]
        let held = None;

        // While typing a number, these keys only belong to the text.
        let held = if ui.text_edit_focused() {
            Held::default()
        } else {
            held.unwrap_or_else(|| {
                ui.input(|input| Held {
                    shift: input.modifiers.shift,
                    ctrl: input.modifiers.ctrl,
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
pub fn ctrl_held(ui: &Ui) -> bool {
    held(ui).ctrl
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
mod server {
    use super::Held;
    use x11rb::{
        connection::Connection as _,
        protocol::xproto::{ConnectionExt as _, KeyButMask, Window},
        rust_connection::RustConnection,
    };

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
                ctrl: keys.contains(KeyButMask::CONTROL),
                alt: keys.contains(KeyButMask::MOD1),
            })
        }
    }
}
