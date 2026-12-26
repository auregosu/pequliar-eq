// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The font of the window, and what all skins have in common.

use std::borrow::Cow;

use egui::{
    Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontTweak, Stroke, Visuals,
    epaint::text::VariationCoords,
};

use super::colors::Colors;
use crate::editor::assets;

/// For fonts that can have any weight. Thin letters are hard to read on a dark
/// background.
const WEIGHT: f32 = 450.0;

/// Text is written in the font in `assets/fonts`. All of its digits are equally wide, so
/// that a number doesn't shake while it changes. The fonts that come with egui have the
/// letters that it lacks.
fn fonts() -> FontDefinitions {
    const NAME: &str = "window";

    let mut fonts = FontDefinitions::default();
    if let Some(bytes) = assets::file("fonts/window") {
        let mut font = match bytes {
            Cow::Borrowed(bytes) => FontData::from_static(bytes),
            Cow::Owned(bytes) => FontData::from_owned(bytes),
        };
        font.tweak = FontTweak {
            coords: VariationCoords::new([(b"wght", WEIGHT)]),
            ..FontTweak::default()
        };
        fonts.font_data.insert(NAME.to_owned(), font.into());
        let order = fonts.families.entry(FontFamily::Proportional).or_default();
        order.insert(0, NAME.to_owned());
    }
    fonts
}

/// How long menus, tooltips and the panel take to fade in or out, in seconds.
const FADE_TIME: f32 = 0.15;

/// Call this once for every window.
pub fn prepare(context: &Context) {
    context.set_fonts(fonts());
    context.all_styles_mut(|style| style.animation_time = FADE_TIME);
}

/// Gives the menus and buttons of egui the colors of a skin.
pub fn apply(context: &Context, colors: &Colors) {
    let mut visuals = Visuals::dark();
    visuals.panel_fill = colors.background;
    visuals.window_fill = colors.panel;
    visuals.window_stroke = Stroke::new(1.0, colors.border);
    visuals.extreme_bg_color = colors.graph;
    visuals.selection.bg_fill = colors.button_on;
    visuals.selection.stroke = Stroke::new(1.0, colors.accent);
    let widgets = &mut visuals.widgets;
    for (state, fill) in [
        (&mut widgets.noninteractive, colors.panel),
        (&mut widgets.inactive, colors.button),
        (&mut widgets.hovered, colors.button_hover),
        (&mut widgets.active, colors.button_pressed),
        (&mut widgets.open, colors.button_hover),
    ] {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke = Stroke::NONE;
        state.fg_stroke = Stroke::new(1.0, colors.text);
        state.corner_radius = CornerRadius::same(4);
        state.expansion = 0.0;
    }
    context.set_visuals(visuals);
}
