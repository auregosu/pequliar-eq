// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! Draws the graph. Nothing here reacts to the mouse.

use std::f32::consts::{FRAC_PI_2, PI};

use egui::{
    Align, Align2, Color32, CornerRadius, FontId, Mesh, Painter, Pos2, Rect, Shape, Stroke,
    StrokeKind, Vec2, epaint::TextShape, pos2, text::LayoutJob, vec2,
};
use pequliar_dsp::{Cascade, FrequencyRange, Placement, Shape as FilterShape};

use super::{
    graph::Live,
    scale::{HANDLE_RADIUS, LOWEST, STEP, Scale},
    selection::Selection,
    spectrum::Spectrum,
    state::AnalyzerSettings,
    theme,
};
use crate::params::BandParams;

/// A band as it is drawn.
pub struct DrawnBand {
    index: usize,
    placement: Placement,
    is_on: bool,
    /// An all-pass only changes the phase, so its gain says nothing.
    is_all_pass: bool,
    handle: Pos2,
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
    pub fn new(index: usize, band: &BandParams, scale: &Scale, shift: f32) -> Self {
        let with_shift = |shift: f32| {
            let mut filter = band.target();
            filter.gain_db += f64::from(shift);
            filter.scale = f64::from(scale.strength);
            filter.design(scale.sample_rate)
        };
        Self {
            index,
            placement: band.placement.value().into(),
            is_on: band.on.value(),
            is_all_pass: band.filter_shape() == FilterShape::AllPass,
            handle: scale.handle(band),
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

/// `tab` is the button that shows the meter. It can cover the lower right corner.
pub fn background(painter: &Painter, scale: &Scale, tab: Rect) {
    painter.rect_filled(scale.area, 0.0, Color32::BLACK);
    glow(painter, scale);
    silent_part(painter, scale);
    grid(painter, scale, tab);
}

/// Lights up the middle of the 0 dB line. Towards the edges, the light fades to
/// nothing.
fn glow(painter: &Painter, scale: &Scale) {
    /// The graph is cut into this many pieces in each direction, and the color
    /// changes evenly within each.
    const PIECES: u32 = 24;
    /// Up to this share of the way to the edge, the light has its full strength.
    const FULL: f32 = 0.25;

    let area = scale.area;
    let center = pos2(area.center().x, scale.middle);
    let mut mesh = Mesh::default();
    for row in 0..=PIECES {
        for column in 0..=PIECES {
            let share = vec2(column as f32, row as f32) / PIECES as f32;
            let position = area.lerp_inside(share);
            let to_edge = vec2(
                area.width() / 2.0,
                if position.y < center.y {
                    center.y - area.top()
                } else {
                    area.bottom() - center.y
                },
            );
            let distance = ((position - center) / to_edge).length();
            let faded = ((distance - FULL) / (1.0 - FULL)).clamp(0.0, 1.0);
            // Starts and ends slowly, so no edge is visible.
            let strength = (faded * PI).cos() / 2.0 + 0.5;
            mesh.colored_vertex(position, theme::GRAPH.gamma_multiply(strength));
            if row > 0 && column > 0 {
                let here = mesh.vertices.len() as u32 - 1;
                let above = here - PIECES - 1;
                mesh.add_triangle(above - 1, above, here - 1);
                mesh.add_triangle(above, here - 1, here);
            }
        }
    }
    painter.add(Shape::mesh(mesh));
}

/// Darkens the frequencies that the sample rate of the audio leaves out.
fn silent_part(painter: &Painter, scale: &Scale) {
    let highest = scale.highest_audible();
    let left = scale.x(highest);
    let mut area = scale.area;
    if left >= area.right() - 1.0 {
        return;
    }
    area.set_left(left);
    painter.rect_filled(area, 0.0, theme::BACKGROUND);
    painter.vline(left, area.y_range(), Stroke::new(1.0, theme::GRID_CENTER));
    if area.width() > 60.0 {
        let mut text = format!("No sound above {} kHz", highest / 1_000.0);
        if area.width() > 100.0 {
            text += &format!(
                " while the audio runs at {} kHz",
                scale.sample_rate / 1_000.0
            );
        }
        let font = FontId::proportional(11.0);
        let text = painter.layout(text, font, theme::DIM, area.width() - 12.0);
        let corner = pos2(area.left() + 6.0, scale.top + 10.0);
        painter.galley(corner, text, theme::DIM);
    }
}

fn grid(painter: &Painter, scale: &Scale, tab: Rect) {
    let area = scale.area;
    let label = |position: Pos2, align: Align2, text: String, size: f32, color: Color32| {
        painter.text(position, align, text, FontId::proportional(size), color);
    };

    // Beside the tab there is only half as much space for a frequency.
    let name_bottom = |x: f32| {
        let is_covered = tab.x_range().expand(12.0).contains(x) && tab.intersects(area);
        let bottom = if is_covered { tab.top() } else { area.bottom() };
        bottom - 3.0
    };
    for decade in [10.0, 100.0, 1_000.0, 10_000.0, 100_000.0] {
        for step in 1..10 {
            let frequency = decade * step as f32;
            if frequency > scale.highest {
                break;
            }
            let x = scale.x(frequency);
            painter.vline(x, area.y_range(), Stroke::new(1.0, theme::GRID));
            if matches!(step, 1 | 2 | 5) && frequency >= 20.0 {
                let text = if frequency >= 1_000.0 {
                    format!("{}k", frequency / 1_000.0)
                } else {
                    format!("{frequency}")
                };
                label(
                    pos2(x, name_bottom(x)),
                    Align2::CENTER_BOTTOM,
                    text,
                    12.5,
                    theme::DIM,
                );
            }
        }
    }

    let step = scale.gain_range / 3.0;
    // The frequencies need some space at the bottom.
    let lowest = scale.gain_db(name_bottom(area.right()) - 21.0) / step;
    let highest = scale.gain_db(area.top()) / step;
    for line in lowest.ceil() as i32..=highest as i32 {
        let gain = step * line as f32;
        let text = if line == 0 {
            "0".to_owned()
        } else {
            format!("{gain:+}")
        };
        let y = scale.y(gain);
        let color = if line == 0 {
            theme::GRID_CENTER
        } else {
            theme::GRID
        };
        painter.hline(area.x_range(), y, Stroke::new(1.0, color));
        // Farther up are the buttons at the top of the window.
        let (y, align) = if y > scale.top + 1.0 {
            (y - 1.0, Align2::RIGHT_BOTTOM)
        } else if y > scale.top - 1.0 {
            (y + 1.0, Align2::RIGHT_TOP)
        } else {
            continue;
        };
        label(pos2(area.right() - 4.0, y), align, text, 10.0, theme::CURVE);
    }
}

pub fn spectra(painter: &Painter, scale: &Scale, live: &Live) {
    // The second one matters most, so it stands out more.
    let fills = [0.12, 0.22];
    for (index, spectrum) in live.spectra.iter().enumerate() {
        if live.shown[index] {
            let color = (theme::SPECTRA[index], fills[index]);
            draw_spectrum(painter, scale, spectrum, live.settings, color);
        }
    }
}

fn draw_spectrum(
    painter: &Painter,
    scale: &Scale,
    spectrum: &Spectrum,
    settings: &AnalyzerSettings,
    (color, fill): (Color32, f32),
) {
    let area = scale.area;
    let sample_rate = scale.sample_rate as f32;
    let points: Vec<Pos2> = scale
        .columns()
        .map(|x| {
            let from = scale.frequency(x - STEP / 2.0);
            let to = scale.frequency(x + STEP / 2.0);
            let level = spectrum.level_between(from / sample_rate, to / sample_rate);
            let tilted = level + settings.tilt * (scale.frequency(x) / 1_000.0).log2();
            let y = scale.top - tilted / settings.range * (area.bottom() - scale.top);
            pos2(x, y.clamp(area.top(), area.bottom() + 10.0))
        })
        .collect();
    fill_to(painter, &points, area.bottom(), color.gamma_multiply(fill));
    painter.add(Shape::line(
        points,
        Stroke::new(1.0, color.gamma_multiply(0.9)),
    ));
}

pub fn bands(
    painter: &Painter,
    scale: &Scale,
    bands: &[DrawnBand],
    selected: &Selection,
    hovered: Option<usize>,
    is_linear: bool,
) {
    let curve = |filters: &[&Cascade]| -> Vec<Pos2> {
        scale
            .columns()
            .map(|x| {
                let frequency = f64::from(scale.frequency(x));
                let gain: f64 = filters
                    .iter()
                    .map(|filter| filter.gain_db_at(scale.sample_rate, frequency))
                    .sum();
                // Far outside the graph, exact values only cause trouble.
                let visible = scale.area.y_range().expand(100.0);
                pos2(x, visible.clamp(scale.y(gain as f32)))
            })
            .collect()
    };

    // The curves of these are also drawn separately.
    let (all_passes, others): (Vec<&DrawnBand>, Vec<&DrawnBand>) = bands
        .iter()
        .filter(|band| selected.contains(band.index) || hovered == Some(band.index))
        .partition(|band| band.is_all_pass);
    for band in others {
        let color = theme::band_color(band.index);
        let points = curve(&[&band.cascade]);
        fade_to(painter, &points, scale.y(0.0), color);
        if let Some(dynamics) = &band.dynamics {
            let end = curve(&[&dynamics.end]);
            let strength = if dynamics.is_on { 1.0 } else { 0.4 };
            let color = color.gamma_multiply(strength);
            fill_between(painter, &points, &end, color.gamma_multiply(0.2));
            let stroke = Stroke::new(1.0, color.gamma_multiply(0.7));
            painter.add(Shape::line(end, stroke));
        }
        painter.add(Shape::line(
            points,
            Stroke::new(1.0, color.gamma_multiply(0.7)),
        ));
    }

    // What each part of the stereo signal goes through. Usually that is the
    // same everywhere, which takes only one line.
    let mut placements = vec![Placement::Stereo];
    for band in bands.iter().filter(|band| band.is_on) {
        if !placements.contains(&band.placement) {
            placements.push(band.placement);
        }
    }
    for placement in placements.into_iter().rev() {
        let heard: Vec<&Cascade> = bands
            .iter()
            .filter(|band| band.is_on)
            .filter(|band| [Placement::Stereo, placement].contains(&band.placement))
            .map(DrawnBand::now)
            .collect();
        let points = curve(&heard);
        if placement == Placement::Stereo {
            painter.add(Shape::line(points, Stroke::new(2.0, theme::CURVE)));
        } else {
            let stroke = Stroke::new(1.5, theme::CURVE.gamma_multiply(0.75));
            painter.extend(Shape::dashed_line(&points, stroke, 7.0, 4.0));
        }
    }

    if !is_linear {
        phases(painter, scale, &all_passes);
    }

    for band in bands {
        let is_selected = selected.contains(band.index);
        handle(painter, band, is_selected, hovered == Some(band.index));
    }
}

/// The part of the end of a dynamic range that the user can drag.
pub fn range_end(painter: &Painter, position: Pos2, index: usize, is_hovered: bool) {
    let color = theme::band_color(index);
    let half = if is_hovered { 7.0 } else { 5.5 };
    let corners = [
        vec2(0.0, -half),
        vec2(half, 0.0),
        vec2(0.0, half),
        vec2(-half, 0.0),
    ];
    painter.add(Shape::convex_polygon(
        corners.map(|corner| position + corner).to_vec(),
        theme::GRAPH,
        Stroke::new(2.0, color),
    ));
}

/// The end of the frequencies that a band reacts to.
pub fn detector_end(painter: &Painter, scale: &Scale, x: f32, index: usize, text: Option<String>) {
    let color = theme::band_color(index);
    let ends = [pos2(x, scale.area.top()), pos2(x, scale.area.bottom())];
    let width = if text.is_some() { 2.0 } else { 1.0 };
    painter.extend(Shape::dashed_line(
        &ends,
        Stroke::new(width, color),
        3.0,
        3.0,
    ));
    if let Some(text) = text {
        label(painter, scale, x, text);
    }
}

/// Shows how far all-pass bands turn each frequency, with a scale in degrees on
/// the left. The middle stands for no change.
fn phases(painter: &Painter, scale: &Scale, bands: &[&DrawnBand]) {
    let scale_color = match bands {
        [] => return,
        [band] => theme::band_color(band.index),
        _ => theme::TEXT,
    };
    // Half a turn reaches the second grid line.
    let y = |phase: f32| scale.y(phase / 180.0 * scale.gain_range * 2.0 / 3.0);
    for (phase, name) in [(180.0, "Phase 180°"), (0.0, "0°"), (-180.0, "-180°")] {
        painter.text(
            pos2(scale.area.left() + 4.0, y(phase) - 1.0),
            Align2::LEFT_BOTTOM,
            name,
            FontId::proportional(10.0),
            scale_color,
        );
    }

    for band in bands {
        let color = theme::band_color(band.index);
        let points: Vec<Pos2> = phase_curve(scale, &band.cascade)
            .into_iter()
            .map(|(x, phase)| pos2(x, y(phase)))
            .collect();
        fade_to(painter, &points, y(0.0), color);
        // The dashes of a yellow line stand for a placement, so this has dots.
        painter.extend(Shape::dotted_line(&points, color, 4.5, 1.1));
    }
}

/// The points of an all-pass's phase curve, in degrees between -180 and 180.
///
/// A wave that is turned by -190 degrees looks the same as one that is turned by
/// 170. So where the phase passes -180, the curve goes straight up and continues
/// from 180.
fn phase_curve(scale: &Scale, all_pass: &Cascade) -> Vec<(f32, f32)> {
    let phase_at = |x: f32| {
        let frequency = scale.frequency(x).into();
        all_pass.all_pass_phase_at(scale.sample_rate, frequency) as f32
    };

    let mut points = Vec::new();
    let mut last_x = scale.area.left();
    let mut turns = 0.0;
    for x in scale.columns() {
        let phase = phase_at(x);
        // A narrow band can pass -180 several times between two columns. A curve
        // that ends exactly there shouldn't jump because of rounding.
        while phase + 360.0 * turns < -180.001 {
            let jump = -180.0 - 360.0 * turns;
            let x = falls_below(phase_at, jump, last_x, x);
            points.extend([(x, -180.0), (x, 180.0)]);
            turns += 1.0;
        }
        points.push((x, phase + 360.0 * turns));
        last_x = x;
    }
    points
}

/// Where a falling curve reaches `level`, between `left` and `right`.
fn falls_below(curve: impl Fn(f32) -> f32, level: f32, mut left: f32, mut right: f32) -> f32 {
    // Each step halves the distance, so this is far more exact than a pixel.
    for _ in 0..12 {
        let middle = (left + right) / 2.0;
        if curve(middle) < level {
            right = middle;
        } else {
            left = middle;
        }
    }
    right
}

fn handle(painter: &Painter, band: &DrawnBand, is_selected: bool, is_hovered: bool) {
    let color = theme::band_color(band.index);
    let radius = HANDLE_RADIUS + if is_hovered { 1.5 } else { 0.0 };
    if is_selected {
        painter.circle_stroke(band.handle, radius + 3.0, Stroke::new(1.5, theme::TEXT));
    }
    let (fill, border, text_color) = if band.is_on {
        (color, color, theme::GRAPH)
    } else {
        (theme::GRAPH, color.gamma_multiply(0.6), theme::DIM)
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

/// Shows what the handle under the mouse is set to.
pub fn values(painter: &Painter, scale: &Scale, band: &BandParams, is_linear: bool) {
    let shape = band.filter_shape();
    let mut text = format!("{}\n{}", band.shape, band.frequency);
    if shape.uses_gain() {
        text += &format!("\n{}", band.gain);
        if scale.strength != 1.0 {
            let scaled = band.gain.value() * scale.strength;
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
    let mut text = LayoutJob::simple(text, font, theme::TEXT, f32::INFINITY);
    text.halign = Align::Center;
    let galley = painter.layout_job(text);

    let handle = scale.handle(band);
    let size = galley.size() + vec2(16.0, 10.0);
    let above = handle.y - scale.top > size.y + 24.0;
    let y = if above {
        handle.y - 18.0 - size.y
    } else {
        handle.y + 18.0
    };
    let x =
        (handle.x - size.x / 2.0).clamp(scale.area.left() + 4.0, scale.area.right() - size.x - 4.0);
    let area = Rect::from_min_size(pos2(x, y), size);
    painter.rect_filled(area, 4.0, theme::PANEL);
    painter.galley(area.center_top() + vec2(0.0, 5.0), galley, theme::TEXT);
}

/// Shows how wide the range is that the user listens to, at the top.
pub fn octaves(painter: &Painter, scale: &Scale, center: f64, octaves: f64) {
    let text = format!("{octaves:.2} octaves");
    label(painter, scale, scale.x(center as f32), text);
}

/// Text at the top of the graph.
fn label(painter: &Painter, scale: &Scale, x: f32, text: String) {
    let text = painter.layout_no_wrap(text, FontId::proportional(12.0), theme::TEXT);
    let size = text.size() + vec2(12.0, 6.0);
    let middles = scale.area.x_range().shrink(size.x / 2.0 + 4.0);
    let x = middles.clamp(x);
    let area = Rect::from_center_size(pos2(x, scale.top + 16.0), size);
    painter.rect_filled(area, 4.0, theme::PANEL);
    painter.galley(area.min + vec2(6.0, 3.0), text, theme::TEXT);
}

/// Marks the ends of the range that the user listens to.
pub fn range(painter: &Painter, scale: &Scale, range: FrequencyRange) {
    // A range without an end reaches the edge of the graph.
    let visible = scale.area.x_range().shrink(1.0);
    for frequency in [range.low, range.high] {
        let x = scale.x((frequency as f32).clamp(LOWEST, scale.highest));
        let stroke = Stroke::new(1.5, theme::LISTEN);
        painter.vline(visible.clamp(x), scale.area.y_range(), stroke);
    }
}

pub fn selection_box(painter: &Painter, area: Rect) {
    let fill = theme::TEXT.gamma_multiply(0.08);
    let border = Stroke::new(1.0, theme::TEXT.gamma_multiply(0.7));
    painter.rect(area, 0.0, fill, border, StrokeKind::Inside);
}

/// Makes it impossible to miss that the EQ does nothing.
pub fn bypassed(painter: &Painter, area: Rect) {
    painter.rect_filled(area, 0.0, Color32::BLACK.gamma_multiply(0.7));
    let text = painter.layout_no_wrap(
        "BYPASSED".to_owned(),
        FontId::proportional(44.0),
        theme::WARNING,
    );
    let label = Rect::from_center_size(area.center(), text.size() + vec2(48.0, 20.0));
    let border = Stroke::new(2.0, theme::WARNING);
    painter.rect(label, 8.0, theme::GRAPH, border, StrokeKind::Inside);
    painter.galley(label.min + vec2(24.0, 10.0), text, theme::WARNING);
}

/// The box for the settings of a band. Its top edge rises by `bump` in the middle
/// of the main part, which is as wide as `main_width`.
pub fn panel(painter: &Painter, area: Rect, main_width: f32, bump: f32) {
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

    let fill = theme::PANEL.gamma_multiply(0.95);
    fill_to(painter, &top, area.center().y, fill);
    fill_to(painter, &bottom, area.center().y, fill);
    let outline = top.into_iter().chain(bottom.into_iter().rev()).collect();
    let border = Stroke::new(1.0, theme::GRID_CENTER);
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
    let border = Stroke::new(1.0, theme::GRID_CENTER);
    let fill = theme::PANEL.gamma_multiply(0.95);
    painter.rect(area, corners, fill, border, StrokeKind::Inside);
}

/// Text from top to bottom.
pub fn vertical_text(painter: &Painter, center: Pos2, text: &str, color: Color32) {
    let text = painter.layout_no_wrap(text.to_owned(), FontId::proportional(10.0), color);
    let corner = center - text.size() / 2.0;
    let text = TextShape::new(corner, text, color);
    painter.add(text.with_angle_and_anchor(FRAC_PI_2, Align2::CENTER_CENTER));
}

/// Fills the space between a curve and a horizontal line.
fn fill_to(painter: &Painter, points: &[Pos2], y: f32, color: Color32) {
    fill(painter, points, y, |_| color);
}

/// Fills the space between a curve and a horizontal line with a color that fades
/// away towards the line.
fn fade_to(painter: &Painter, points: &[Pos2], y: f32, color: Color32) {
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

fn fill_between(painter: &Painter, one: &[Pos2], other: &[Pos2], color: Color32) {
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
