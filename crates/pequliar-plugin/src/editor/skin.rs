// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the window looks like. Every folder in `assets/skin` is a skin that the user can
//! choose, and its name is the name of the skin. It has pictures that replace the plain
//! shapes of the window, and a file with colors. All of them are optional: the window
//! draws the shape itself if there is no picture for it.

use std::sync::{Arc, LazyLock, Mutex};

use egui::{Color32, Context, Id, Painter, Rect, Response, Shape, Ui, Vec2, vec2};

use super::{assets, colors::Colors, theme};
use crate::{preferences::Preferences, shared::lock};

/// The skin for everybody who hasn't chosen one.
pub const DEFAULT: &str = "default";

pub struct Skin {
    pub name: String,
    colors: Arc<Colors>,
    /// What is wrong with the file with the colors.
    pub problem: Option<String>,
}

/// All windows have the same skin.
static CURRENT: LazyLock<Mutex<Arc<Skin>>> =
    LazyLock::new(|| Mutex::new(Arc::new(Skin::load(DEFAULT))));
/// What to show from the next frame on. Changing [`CURRENT`] at once would draw one frame
/// half in the old skin and half in the new one.
static NEXT: Mutex<Option<Arc<Skin>>> = Mutex::new(None);

impl Skin {
    fn load(name: &str) -> Self {
        let colors = match assets::file(&format!("skin/{name}/colors")) {
            Some(file) => Colors::read(&file),
            None => Ok(Colors::default()),
        };
        let (colors, problem) = match colors {
            Ok(colors) => (colors, None),
            Err(problem) => {
                // The font of the window puts these quotes on top of the letters.
                let problem = problem.to_string().replace('`', "\"");
                (Colors::default(), Some(format!("colors.json: {problem}")))
            }
        };
        Self {
            name: name.to_owned(),
            colors: Arc::new(colors),
            problem,
        }
    }
}

pub fn current() -> Arc<Skin> {
    lock(&CURRENT).clone()
}

pub fn colors() -> Arc<Colors> {
    lock(&CURRENT).colors.clone()
}

/// Switches all windows to another skin, and remembers it for all projects.
pub fn choose(name: &str) {
    *lock(&NEXT) = Some(Arc::new(Skin::load(name)));
    let mut preferences = Preferences::load();
    preferences.skin = name.to_owned();
    preferences.save();
}

/// Gets the skin that the user chose, maybe in another DAW. Call this when a window opens.
pub fn restore() {
    let mut name = Preferences::load().skin;
    if !assets::skins().contains(&name) {
        name = DEFAULT.to_owned();
    }
    // Someone who is making a skin wants to see what has changed in it.
    if cfg!(feature = "paint") || current().name != name {
        *lock(&NEXT) = Some(Arc::new(Skin::load(&name)));
    }
}

/// Gives a window the current skin. Call this before drawing it. Returns whether
/// anything has changed.
pub fn apply(context: &Context) -> bool {
    if let Some(next) = lock(&NEXT).take() {
        *lock(&CURRENT) = next;
    }
    let id = Id::unique("skin");
    let skin = current();
    let old: Option<Arc<Skin>> = context.data(|data| data.get_temp(id));
    if old.is_some_and(|old| Arc::ptr_eq(&old, &skin)) {
        return false;
    }
    theme::apply(context, &skin.colors);
    assets::forget(context, "skin/");
    context.data_mut(|data| data.insert_temp(id, skin));
    true
}

/// The name of one of the pictures of the current skin.
fn picture(name: &str) -> String {
    format!("skin/{}/{name}", lock(&CURRENT).name)
}

/// How large the corners of a painted button are. They are never stretched.
const BUTTON_CORNER: Vec2 = vec2(6.0, 6.0);
/// Only the ends on the left and on the right stay as they are.
const BAR_END: Vec2 = vec2(24.0, 0.0);

/// Puts a painted frame behind whatever `add` adds, which should be something that can
/// be clicked.
pub fn framed(ui: &mut Ui, is_on: bool, add: impl FnOnce(&mut Ui) -> Response) -> Response {
    let exists = |ui: &Ui, name: &str| assets::size(ui.ctx(), name).is_some();
    let plain = picture("button");
    if !exists(ui, &plain) {
        return add(ui);
    }
    // The frame belongs behind the text, but its size is only known afterwards.
    let behind = ui.painter().add(Shape::Noop);
    let response = ui.scope(|ui| {
        let visuals = ui.visuals_mut();
        let widgets = &mut visuals.widgets;
        for state in [
            &mut widgets.inactive,
            &mut widgets.hovered,
            &mut widgets.active,
            &mut widgets.open,
        ] {
            state.weak_bg_fill = Color32::TRANSPARENT;
        }
        visuals.selection.bg_fill = Color32::TRANSPARENT;
        add(ui)
    });
    let response = response.inner;
    let wanted = if is_on {
        picture("button-on")
    } else if response.hovered() {
        picture("button-hover")
    } else {
        plain.clone()
    };
    let name = if exists(ui, &wanted) { wanted } else { plain };
    if let Some(frame) = assets::stretched(ui.ctx(), &name, response.rect, BUTTON_CORNER) {
        ui.painter().set(behind, frame);
    }
    response
}

/// The round face of a knob. Returns whether there is one.
pub fn knob(painter: &Painter, area: Rect) -> bool {
    assets::paint(painter, &picture("knob"), area)
}

/// The box with the settings of a band, with or without the part for the dynamics.
/// Returns whether there is one.
pub fn panel(painter: &Painter, area: Rect, is_dynamic: bool) -> bool {
    let name = if is_dynamic { "panel-dynamic" } else { "panel" };
    assets::paint(painter, &picture(name), area)
}

/// The lower bar. Returns whether there is one.
pub fn footer(painter: &Painter, area: Rect) -> bool {
    let bar = assets::stretched(painter.ctx(), &picture("footer"), area, BAR_END);
    let exists = bar.is_some();
    painter.extend(bar);
    exists
}

/// The background of the graph. Returns whether there is one.
pub fn graph(painter: &Painter, area: Rect) -> bool {
    assets::cover(painter, &picture("graph"), area)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_skin_is_right() {
        const FILES: [&str; 9] = [
            "button",
            "button-hover",
            "button-on",
            "colors",
            "footer",
            "graph",
            "knob",
            "panel",
            "panel-dynamic",
        ];
        let skins = assets::skins();
        assert_eq!(skins.first().map(String::as_str), Some(DEFAULT));
        for name in &skins {
            assert_eq!(Skin::load(name).problem, None, "{name}");
        }
        for (file, _) in assets::FILES {
            if let Some((skin, file)) = in_skin(file) {
                assert!(FILES.contains(&file), "{skin} has an unknown file: {file}");
            }
        }
    }

    fn in_skin(file: &str) -> Option<(&str, &str)> {
        file.strip_prefix("skin/")?.split_once('/')
    }

    #[test]
    fn a_window_follows_the_current_skin() {
        let context = Context::default();
        assert!(apply(&context));
        assert!(!apply(&context), "nothing has changed");
        *lock(&NEXT) = Some(Arc::new(Skin::load(DEFAULT)));
        assert!(apply(&context));
        let visuals = context.global_style().visuals.clone();
        assert_eq!(visuals.window_fill, colors().panel);
    }
}
