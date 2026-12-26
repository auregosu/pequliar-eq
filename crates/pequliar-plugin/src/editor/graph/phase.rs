// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Draws how far filters turn the phase of each frequency.

use egui::{Align2, Color32, FontId, Painter, Pos2, Shape, pos2};
use pequliar_dsp::Cascade;

use super::axes::Axes;
use crate::editor::{skin::colors, widgets::fill::fade_to};

/// Whose phase to draw.
#[derive(Clone, Copy)]
pub struct PhaseView {
    /// That of all bands together, and not only of an all-pass that the user looks at.
    pub shows_all: bool,
    /// With linear phase, no band changes it.
    pub is_linear: bool,
}

/// How far some filters together turn the phase.
pub struct PhaseCurve<'a> {
    pub filters: Vec<&'a Cascade>,
    pub color: Color32,
    pub is_faint: bool,
    pub is_filled: bool,
}

/// Shows how far filters turn each frequency, with a scale in degrees on the left. The
/// middle stands for no change.
pub fn draw_phases(painter: &Painter, axes: &Axes, curves: &[PhaseCurve]) {
    let scale_color = match curves {
        [] => return,
        [first, others @ ..] if others.iter().all(|curve| curve.color == first.color) => {
            first.color
        }
        _ => colors().text,
    };
    // Half a turn reaches the second grid line.
    let y = |phase: f32| axes.y(phase / 180.0 * axes.gain_range * 2.0 / 3.0);
    for (phase, name) in [(180.0, "Phase 180°"), (0.0, "0°"), (-180.0, "-180°")] {
        painter.text(
            pos2(axes.area.left() + 4.0, y(phase) - 1.0),
            Align2::LEFT_BOTTOM,
            name,
            FontId::proportional(10.0),
            scale_color,
        );
    }

    for curve in curves {
        let points: Vec<Pos2> = phase_curve(axes, &curve.filters)
            .into_iter()
            .map(|(x, phase)| pos2(x, y(phase)))
            .collect();
        if curve.is_filled {
            fade_to(painter, &points, y(0.0), curve.color);
        }
        // The dashes of a yellow line stand for a placement, so this has dots.
        let strength = if curve.is_faint { 0.6 } else { 1.0 };
        let color = curve.color.gamma_multiply(strength);
        painter.extend(Shape::dotted_line(&points, color, 4.5, 1.1));
    }
}

/// The points of a phase curve, in degrees between -180 and 180.
///
/// A wave that is turned by -190 degrees looks the same as one that is turned by
/// 170. So where the phase passes -180, the curve goes straight up and continues
/// from 180. Where it rises past 180, it does the opposite.
fn phase_curve(axes: &Axes, filters: &[&Cascade]) -> Vec<(f32, f32)> {
    /// A curve that ends exactly at half a turn shouldn't jump because of rounding.
    const EDGE: f32 = 180.001;

    let phase_at = |x: f32| {
        let frequency = axes.frequency(x).into();
        let phases = filters
            .iter()
            .map(|filter| filter.phase_at(axes.sample_rate, frequency));
        phases.sum::<f64>() as f32
    };

    let mut points = Vec::new();
    let mut last_x = axes.area.left();
    // Many filters begin with some turns that nobody can see.
    let mut turns = -(phase_at(last_x) / 360.0).round();
    for x in axes.columns() {
        let phase = phase_at(x);
        // A narrow band can pass this edge several times between two columns.
        while (phase + 360.0 * turns).abs() > EDGE {
            let side = (phase + 360.0 * turns).signum();
            let is_past = |x| (phase_at(x) + 360.0 * turns) * side > 180.0;
            let x = first(is_past, last_x, x);
            points.extend([(x, 180.0 * side), (x, -180.0 * side)]);
            turns -= side;
        }
        points.push((x, phase + 360.0 * turns));
        last_x = x;
    }
    points
}

/// Where something becomes true between `left` and `right`.
fn first(is_true: impl Fn(f32) -> bool, mut left: f32, mut right: f32) -> f32 {
    // Each step halves the distance, so this is far more exact than a pixel.
    for _ in 0..12 {
        let middle = (left + right) / 2.0;
        if is_true(middle) {
            right = middle;
        } else {
            left = middle;
        }
    }
    right
}
