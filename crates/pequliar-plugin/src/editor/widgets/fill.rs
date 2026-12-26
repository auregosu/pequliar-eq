// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Fills the space beside curves.

use egui::{Color32, Mesh, Painter, Pos2, Shape, pos2};

/// Fills the space between a curve and a horizontal line.
pub fn fill_to(painter: &Painter, points: &[Pos2], y: f32, color: Color32) {
    fill(painter, points, y, |_| color);
}

/// Fills the space between a curve and a horizontal line with a color that fades
/// away towards the line.
pub fn fade_to(painter: &Painter, points: &[Pos2], y: f32, color: Color32) {
    /// How strong the color is where the curve is farthest from the line.
    const STRONGEST: f32 = 0.4;

    let visible = painter.clip_rect().y_range();
    let distances = points
        .iter()
        .map(|point| (visible.clamp(point.y) - y).abs());
    // Small changes should be visible too, so each curve gets the full contrast.
    let farthest = distances.fold(1.0, f32::max);
    fill(painter, points, y, |at| {
        let share = STRONGEST * (at - y).abs() / farthest;
        color.gamma_multiply(share.min(1.0))
    });
}

/// Fills the space between a curve and a horizontal line. The color depends on
/// the height.
fn fill(painter: &Painter, points: &[Pos2], y: f32, color: impl Fn(f32) -> Color32) {
    let line = points.iter().map(|point| pos2(point.x, y));
    fill_columns(painter, points.iter().copied().zip(line), color);
}

/// Fills the space between two curves.
pub fn fill_between(painter: &Painter, one: &[Pos2], other: &[Pos2], color: Color32) {
    let columns = one.iter().copied().zip(other.iter().copied());
    fill_columns(painter, columns, |_| color);
}

/// Fills the space between two curves, given as the points above each other.
fn fill_columns(
    painter: &Painter,
    columns: impl ExactSizeIterator<Item = (Pos2, Pos2)>,
    color: impl Fn(f32) -> Color32,
) {
    let count = columns.len() as u32;
    let mut mesh = Mesh::default();
    for (one, other) in columns {
        mesh.colored_vertex(one, color(one.y));
        mesh.colored_vertex(other, color(other.y));
    }
    for column in 1..count {
        let right = column * 2;
        mesh.add_triangle(right - 2, right - 1, right);
        mesh.add_triangle(right - 1, right, right + 1);
    }
    painter.add(Shape::mesh(mesh));
}
