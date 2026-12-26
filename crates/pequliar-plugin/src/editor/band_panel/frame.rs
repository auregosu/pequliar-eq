// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Draws the box around the settings of a band.

use std::f32::consts::{FRAC_PI_2, PI};

use egui::{
    Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Shape, Stroke, StrokeKind,
    epaint::TextShape, vec2,
};

use crate::editor::{
    skin::{self, colors},
    widgets::fill::fill_to,
};

/// The box for the settings of a band. Its top edge rises by `bump` in the middle
/// of the main part, which is as wide as `main_width`.
pub fn panel(painter: &Painter, area: Rect, main_width: f32, bump: f32) {
    if skin::panel(painter, area, area.width() > main_width) {
        return;
    }
    const RADIUS: f32 = 12.0;
    /// How wide the bump is, compared to the main part.
    const BUMP_WIDTH: f32 = 0.55;

    // From left to right, how far the edge is from the left side and how much the
    // rounded corners take away from the height.
    let corner = (0..=12).map(|step| {
        let angle = FRAC_PI_2 * step as f32 / 12.0;
        (RADIUS * (1.0 - angle.cos()), RADIUS * (1.0 - angle.sin()))
    });
    let between = area.width() - 2.0 * RADIUS;
    let straight = (1..150).map(|step| (RADIUS + between * step as f32 / 150.0, 0.0));
    let mirrored = corner.clone().rev().map(|(x, y)| (area.width() - x, y));
    let edge: Vec<(f32, f32)> = corner.chain(straight).chain(mirrored).collect();

    let raised = |x: f32| {
        let from_middle = (x / main_width - 0.5) / (BUMP_WIDTH / 2.0);
        bump * (1.0 + (PI * from_middle.clamp(-1.0, 1.0)).cos()) / 2.0
    };
    let top = edge
        .iter()
        .map(|(x, y)| area.min + vec2(*x, y + bump - raised(*x)));
    let bottom = edge.iter().map(|(x, y)| area.left_bottom() + vec2(*x, -y));
    let (top, bottom): (Vec<Pos2>, Vec<Pos2>) = (top.collect(), bottom.collect());

    let fill = colors().panel.gamma_multiply(0.95);
    fill_to(painter, &top, area.center().y, fill);
    fill_to(painter, &bottom, area.center().y, fill);
    let outline = top.into_iter().chain(bottom.into_iter().rev()).collect();
    let border = Stroke::new(1.0, colors().border);
    painter.add(Shape::closed_line(outline, border));
}

/// The background of a button that sticks out of the right side of a panel.
pub fn flap(painter: &Painter, area: Rect) {
    let corners = CornerRadius {
        ne: 6,
        se: 6,
        nw: 0,
        sw: 0,
    };
    let border = Stroke::new(1.0, colors().border);
    let fill = colors().panel.gamma_multiply(0.95);
    painter.rect(area, corners, fill, border, StrokeKind::Inside);
}

/// Text from top to bottom.
pub fn vertical_text(painter: &Painter, center: Pos2, text: &str, color: Color32) {
    let text = painter.layout_no_wrap(text.to_owned(), FontId::proportional(10.0), color);
    let corner = center - text.size() / 2.0;
    let text = TextShape::new(corner, text, color);
    painter.add(text.with_angle_and_anchor(FRAC_PI_2, Align2::CENTER_CENTER));
}
