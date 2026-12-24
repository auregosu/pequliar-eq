// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! The colors of the window.

use egui::{Color32, Context, CornerRadius, Stroke, Visuals};

pub const BACKGROUND: Color32 = Color32::from_rgb(0x15, 0x17, 0x1c);
pub const PANEL: Color32 = Color32::from_rgb(0x1e, 0x21, 0x28);
/// The middle of the graph. It fades to black from there.
pub const GRAPH: Color32 = Color32::from_rgb(0x0f, 0x11, 0x15);
pub const GRID: Color32 = Color32::from_rgb(0x23, 0x27, 0x2f);
pub const GRID_CENTER: Color32 = Color32::from_rgb(0x3a, 0x40, 0x4c);
pub const TEXT: Color32 = Color32::from_rgb(0xd8, 0xdc, 0xe4);
pub const DIM: Color32 = Color32::from_rgb(0x8a, 0x91, 0x9e);
pub const CURVE: Color32 = Color32::from_rgb(0xf4, 0xc9, 0x5d);
pub const METER: Color32 = Color32::from_rgb(0x4f, 0x9d, 0xa6);
/// The two spectra: before and after the EQ, or two parts of the sound.
pub const SPECTRA: [Color32; 2] = [Color32::from_rgb(0xc9, 0x7b, 0xe8), METER];
/// The ends of the range that Shift lets the user listen to.
pub const LISTEN: Color32 = Color32::from_rgb(0xff, 0x3b, 0x3b);
pub const WARNING: Color32 = Color32::from_rgb(0xe8, 0x5d, 0x5d);

const BANDS: [Color32; 8] = [
    Color32::from_rgb(0x6f, 0xc3, 0xdf),
    Color32::from_rgb(0xe8, 0x8d, 0x67),
    Color32::from_rgb(0x9b, 0xd1, 0x7a),
    Color32::from_rgb(0xc7, 0x8b, 0xe0),
    Color32::from_rgb(0xe5, 0xc0, 0x5c),
    Color32::from_rgb(0x7d, 0x9c, 0xf0),
    Color32::from_rgb(0xe8, 0x7f, 0xa6),
    Color32::from_rgb(0x5f, 0xc9, 0xa8),
];

pub fn band_color(index: usize) -> Color32 {
    BANDS[index % BANDS.len()]
}

pub fn apply(context: &Context) {
    let mut visuals = Visuals::dark();
    visuals.panel_fill = BACKGROUND;
    visuals.window_fill = PANEL;
    visuals.extreme_bg_color = GRAPH;
    visuals.selection.bg_fill = CURVE.gamma_multiply(0.28);
    visuals.selection.stroke = Stroke::new(1.0, CURVE);
    let widgets = &mut visuals.widgets;
    for (state, fill) in [
        (&mut widgets.noninteractive, PANEL),
        (&mut widgets.inactive, Color32::from_rgb(0x2a, 0x2e, 0x37)),
        (&mut widgets.hovered, Color32::from_rgb(0x36, 0x3b, 0x46)),
        (&mut widgets.active, Color32::from_rgb(0x42, 0x48, 0x55)),
        (&mut widgets.open, Color32::from_rgb(0x36, 0x3b, 0x46)),
    ] {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke = Stroke::NONE;
        state.fg_stroke = Stroke::new(1.0, TEXT);
        state.corner_radius = CornerRadius::same(4);
        state.expansion = 0.0;
    }
    context.set_visuals(visuals);
}
