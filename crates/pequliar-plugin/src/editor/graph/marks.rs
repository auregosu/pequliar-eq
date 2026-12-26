// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Draws what lies on top of the curves: handles, lines and labels.

use egui::{
    Align, Align2, FontId, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2, pos2,
    text::LayoutJob, vec2,
};
use pequliar_dsp::{FrequencyRange, Placement, Shape as FilterShape};

use super::{
    axes::{Axes, HANDLE_RADIUS, LOWEST},
    curves::DrawnBand,
    detector_lines::DetectorLine,
};
use crate::{editor::skin::colors, params::BandParams};

pub fn handle(painter: &Painter, band: &DrawnBand, is_selected: bool, is_hovered: bool) {
    let color = colors().band(band.index);
    let radius = HANDLE_RADIUS + if is_hovered { 1.5 } else { 0.0 };
    if is_selected {
        painter.circle_stroke(band.handle, radius + 3.0, Stroke::new(1.5, colors().text));
    }
    let (fill, border, text_color) = if band.is_on {
        (color, color, colors().graph)
    } else {
        (colors().graph, color.gamma_multiply(0.6), colors().text_dim)
    };
    painter.circle_filled(band.handle, radius, fill);
    if !band.is_on {
        painter.circle_stroke(band.handle, radius, Stroke::new(1.5, border));
    }
    let arc = Stroke::new(2.0, border);
    placement_arcs(painter, band.handle, band.placement, arc);
    // Name the placement on the handle, since a dashed line can't.
    let text = match band.placement {
        Placement::Stereo => (band.index + 1).to_string(),
        Placement::Left => "L".to_owned(),
        Placement::Right => "R".to_owned(),
        Placement::Mid => "M".to_owned(),
        Placement::Side => "S".to_owned(),
    };
    painter.text(
        band.handle,
        Align2::CENTER_CENTER,
        text,
        FontId::proportional(10.0),
        text_color,
    );
}

/// Shows which part of the stereo signal a band changes, with an arc on each
/// side of the handle that stands for it.
fn placement_arcs(painter: &Painter, handle: Pos2, placement: Placement, stroke: Stroke) {
    const RADIUS: f32 = HANDLE_RADIUS + 11.0;
    /// Half the length of an arc, as an angle.
    const REACH: f32 = 0.7;

    let sides: &[Vec2] = match placement {
        Placement::Stereo => &[],
        Placement::Left => &[Vec2::LEFT],
        Placement::Right => &[Vec2::RIGHT],
        Placement::Mid => &[Vec2::UP, Vec2::DOWN],
        Placement::Side => &[Vec2::LEFT, Vec2::RIGHT],
    };
    for side in sides {
        let points = (-8..=8)
            .map(|step| {
                let angle = side.angle() + REACH * step as f32 / 8.0;
                handle + RADIUS * Vec2::angled(angle)
            })
            .collect();
        painter.add(Shape::line(points, stroke));
    }
}

/// The part of the end of a dynamic range that the user can drag.
pub fn range_end(painter: &Painter, position: Pos2, index: usize, is_hovered: bool) {
    let color = colors().band(index);
    let half = if is_hovered { 7.0 } else { 5.5 };
    let corners = [
        vec2(0.0, -half),
        vec2(half, 0.0),
        vec2(0.0, half),
        vec2(-half, 0.0),
    ];
    painter.add(Shape::convex_polygon(
        corners.map(|corner| position + corner).to_vec(),
        colors().graph,
        Stroke::new(2.0, color),
    ));
}

/// An end of the frequencies that a band reacts to.
pub fn detector_line(painter: &Painter, axes: &Axes, line: DetectorLine) {
    let DetectorLine { band, x, text } = line;
    let color = colors().band(band);
    let ends = [pos2(x, axes.area.top()), pos2(x, axes.area.bottom())];
    let width = if text.is_some() { 2.0 } else { 1.0 };
    painter.extend(Shape::dashed_line(
        &ends,
        Stroke::new(width, color),
        3.0,
        3.0,
    ));
    if let Some(text) = text {
        label(painter, axes, x, text);
    }
}

/// Shows what the handle under the mouse is set to.
pub fn values(painter: &Painter, axes: &Axes, band: &BandParams, is_linear: bool) {
    let shape = band.filter_shape();
    let mut text = format!("{}\n{}", band.shape, band.frequency);
    if shape.uses_gain() {
        text += &format!("\n{}", band.gain);
        if axes.scale != 1.0 {
            let scaled = band.gain.value() * axes.scale;
            text += &format!("\nScaled {scaled:.2} dB");
        }
    }
    if band.is_dynamic() {
        text += &format!("\nRange {}", band.dynamics.range);
    }
    if shape.uses_q() {
        text += &format!("\nQ {}", band.q);
    }
    if shape == FilterShape::AllPass && is_linear {
        text += "\nNo effect with linear phase";
    }
    let font = FontId::proportional(12.0);
    let mut text = LayoutJob::simple(text, font, colors().text, f32::INFINITY);
    text.halign = Align::Center;
    let galley = painter.layout_job(text);

    let handle = axes.handle(band);
    let size = galley.size() + vec2(16.0, 10.0);
    let above = handle.y - axes.top > size.y + 24.0;
    let y = if above {
        handle.y - 18.0 - size.y
    } else {
        handle.y + 18.0
    };
    let x =
        (handle.x - size.x / 2.0).clamp(axes.area.left() + 4.0, axes.area.right() - size.x - 4.0);
    let area = Rect::from_min_size(pos2(x, y), size);
    painter.rect_filled(area, 4.0, colors().panel);
    painter.galley(area.center_top() + vec2(0.0, 5.0), galley, colors().text);
}

/// Shows how wide the range is that the user listens to, at the top.
pub fn octaves(painter: &Painter, axes: &Axes, center: f64, octaves: f64) {
    let text = format!("{octaves:.2} octaves");
    label(painter, axes, axes.x(center as f32), text);
}

/// Text at the top of the graph.
fn label(painter: &Painter, axes: &Axes, x: f32, text: String) {
    let text = painter.layout_no_wrap(text, FontId::proportional(12.0), colors().text);
    let size = text.size() + vec2(12.0, 6.0);
    let middles = axes.area.x_range().shrink(size.x / 2.0 + 4.0);
    let x = middles.clamp(x);
    let area = Rect::from_center_size(pos2(x, axes.top + 16.0), size);
    painter.rect_filled(area, 4.0, colors().panel);
    painter.galley(area.min + vec2(6.0, 3.0), text, colors().text);
}

/// Marks the ends of the range that the user listens to.
pub fn range(painter: &Painter, axes: &Axes, range: FrequencyRange) {
    // A range without an end reaches the edge of the graph.
    let visible = axes.area.x_range().shrink(1.0);
    for frequency in [range.low, range.high] {
        let x = axes.x((frequency as f32).clamp(LOWEST, axes.highest));
        let stroke = Stroke::new(1.5, colors().listen);
        painter.vline(visible.clamp(x), axes.area.y_range(), stroke);
    }
}

pub fn selection_box(painter: &Painter, area: Rect) {
    let fill = colors().text.gamma_multiply(0.08);
    let border = Stroke::new(1.0, colors().text.gamma_multiply(0.7));
    painter.rect(area, 0.0, fill, border, StrokeKind::Inside);
}

/// Makes it impossible to miss that the EQ does nothing.
pub fn bypassed(painter: &Painter, area: Rect) {
    painter.rect_filled(area, 0.0, colors().graph_edge.gamma_multiply(0.7));
    let text = painter.layout_no_wrap(
        "BYPASSED".to_owned(),
        FontId::proportional(44.0),
        colors().warning,
    );
    let label = Rect::from_center_size(area.center(), text.size() + vec2(48.0, 20.0));
    let border = Stroke::new(2.0, colors().warning);
    painter.rect(label, 8.0, colors().graph, border, StrokeKind::Inside);
    painter.galley(label.min + vec2(24.0, 10.0), text, colors().warning);
}
