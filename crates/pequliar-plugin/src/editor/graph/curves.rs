// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Draws the curves of the bands.

use egui::{Painter, Pos2, Shape, Stroke, pos2};
use pequliar_dsp::{Cascade, Placement, Shape as FilterShape};

use super::{
    axes::Axes,
    phase::{PhaseCurve, PhaseView, draw_phases},
    selection::Selection,
};
use crate::{
    editor::{
        skin::colors,
        widgets::fill::{fade_to, fill_between},
    },
    params::BandParams,
};

/// A band as it is drawn.
pub struct DrawnBand {
    pub index: usize,
    pub placement: Placement,
    pub is_on: bool,
    /// An all-pass only changes the phase, so its gain says nothing.
    is_all_pass: bool,
    pub handle: Pos2,
    /// The filter without its dynamics.
    cascade: Cascade,
    /// The filter as it is now.
    moved: Option<Cascade>,
    dynamics: Option<DrawnDynamics>,
}

struct DrawnDynamics {
    /// The filter at the end of the dynamic range.
    end: Cascade,
    is_on: bool,
}

impl DrawnBand {
    /// `shift` is how far the dynamics have moved the gain now.
    pub fn new(index: usize, band: &BandParams, axes: &Axes, shift: f32) -> Self {
        let with_shift = |shift: f32| {
            let mut filter = band.target();
            filter.gain_db += f64::from(shift);
            filter.scale = f64::from(axes.scale);
            filter.design(axes.sample_rate)
        };
        Self {
            index,
            placement: band.placement.value().into(),
            is_on: band.on.value(),
            is_all_pass: band.filter_shape() == FilterShape::AllPass,
            handle: axes.handle(band),
            cascade: with_shift(0.0),
            moved: (shift != 0.0).then(|| with_shift(shift)),
            dynamics: band.is_dynamic().then(|| DrawnDynamics {
                end: with_shift(band.dynamic_range()),
                is_on: band.dynamics.on.value(),
            }),
        }
    }

    /// The filter as it is now.
    fn now(&self) -> &Cascade {
        self.moved.as_ref().unwrap_or(&self.cascade)
    }
}

pub fn draw(
    painter: &Painter,
    axes: &Axes,
    bands: &[DrawnBand],
    selected: &Selection,
    hovered: Option<usize>,
    view: PhaseView,
) {
    // These bands also have a curve of their own.
    let (all_passes, others): (Vec<&DrawnBand>, Vec<&DrawnBand>) = bands
        .iter()
        .filter(|band| selected.contains(band.index) || hovered == Some(band.index))
        .partition(|band| band.is_all_pass);
    for band in others {
        draw_band(painter, axes, band);
    }
    let mut phases = draw_sums(painter, axes, bands, view);
    if !view.is_linear {
        phases.extend(all_passes.iter().map(|band| PhaseCurve {
            filters: vec![&band.cascade],
            color: colors().band(band.index),
            is_faint: false,
            is_filled: true,
        }));
    }
    draw_phases(painter, axes, &phases);
}

fn draw_band(painter: &Painter, axes: &Axes, band: &DrawnBand) {
    let color = colors().band(band.index);
    let points = curve(axes, &[&band.cascade]);
    fade_to(painter, &points, axes.y(0.0), color);
    if let Some(dynamics) = &band.dynamics {
        let end = curve(axes, &[&dynamics.end]);
        let strength = if dynamics.is_on { 1.0 } else { 0.4 };
        let color = color.gamma_multiply(strength);
        fill_between(painter, &points, &end, color.gamma_multiply(0.2));
        let stroke = Stroke::new(1.0, color.gamma_multiply(0.7));
        painter.add(Shape::line(end, stroke));
    }
    let stroke = Stroke::new(1.0, color.gamma_multiply(0.7));
    painter.add(Shape::line(points, stroke));
}

/// Draws what all bands do together, with one curve for each part of the stereo signal that
/// goes through different bands. Usually there is only one. Returns the phase curves that
/// belong to them.
fn draw_sums<'a>(
    painter: &Painter,
    axes: &Axes,
    bands: &'a [DrawnBand],
    view: PhaseView,
) -> Vec<PhaseCurve<'a>> {
    let mut placements = vec![Placement::Stereo];
    for band in bands.iter().filter(|band| band.is_on) {
        if !placements.contains(&band.placement) {
            placements.push(band.placement);
        }
    }
    let mut phases = Vec::new();
    // The one for stereo comes last, so that it is on top.
    for placement in placements.into_iter().rev() {
        let heard: Vec<&Cascade> = bands
            .iter()
            .filter(|band| band.is_on)
            .filter(|band| [Placement::Stereo, placement].contains(&band.placement))
            .map(DrawnBand::now)
            .collect();
        let points = curve(axes, &heard);
        if placement == Placement::Stereo {
            painter.add(Shape::line(points, Stroke::new(2.0, colors().curve)));
        } else {
            let stroke = Stroke::new(1.5, colors().curve.gamma_multiply(0.75));
            painter.extend(Shape::dashed_line(&points, stroke, 7.0, 4.0));
        }
        if view.shows_all {
            phases.push(PhaseCurve {
                filters: if view.is_linear { vec![] } else { heard },
                color: colors().curve,
                is_faint: placement != Placement::Stereo,
                is_filled: false,
            });
        }
    }
    phases
}

/// The points of the curve for some filters together.
fn curve(axes: &Axes, filters: &[&Cascade]) -> Vec<Pos2> {
    // Far outside the graph, exact values only cause trouble.
    let visible = axes.area.y_range().expand(100.0);
    let point = |x: f32| {
        let frequency = f64::from(axes.frequency(x));
        let gains = filters
            .iter()
            .map(|filter| filter.gain_db_at(axes.sample_rate, frequency));
        pos2(x, visible.clamp(axes.y(gains.sum::<f64>() as f32)))
    };
    axes.columns().map(point).collect()
}
