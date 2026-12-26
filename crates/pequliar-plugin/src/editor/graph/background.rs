// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Draws what is behind the curves: the background, the grid and the spectra.

use std::f32::consts::PI;

use egui::{Align2, Color32, FontId, Mesh, Painter, Pos2, Rect, Shape, Stroke, pos2, vec2};

use super::{
    Live,
    axes::{Axes, STEP},
};
use crate::editor::{
    analyzer::Spectrum,
    skin::{self, colors},
    state::AnalyzerSettings,
    widgets::fill::fill_to,
};

pub fn draw(painter: &Painter, axes: &Axes, live: &Live) {
    if !skin::graph(painter, axes.area) {
        painter.rect_filled(axes.area, 0.0, colors().graph_edge);
        glow(painter, axes);
    }
    silent_part(painter, axes);
    grid(painter, axes, live.meter_tab);
    spectra(painter, axes, live);
}

/// Lights up the middle of the 0 dB line. Towards the edges, the light fades to
/// nothing.
fn glow(painter: &Painter, axes: &Axes) {
    /// The graph is cut into this many pieces in each direction, and the color
    /// changes evenly within each.
    const PIECES: u32 = 24;
    /// Up to this share of the way to the edge, the light has its full strength.
    const FULL: f32 = 0.25;

    let area = axes.area;
    let center = pos2(area.center().x, axes.middle);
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
            mesh.colored_vertex(position, colors().graph.gamma_multiply(strength));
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
fn silent_part(painter: &Painter, axes: &Axes) {
    let highest = axes.highest_audible();
    let left = axes.x(highest);
    let mut area = axes.area;
    if left >= area.right() - 1.0 {
        return;
    }
    area.set_left(left);
    painter.rect_filled(area, 0.0, colors().background);
    painter.vline(left, area.y_range(), Stroke::new(1.0, colors().border));
    if area.width() > 60.0 {
        let mut text = format!("No sound above {} kHz", highest / 1_000.0);
        if area.width() > 100.0 {
            text += &format!(
                " while the audio runs at {} kHz",
                axes.sample_rate / 1_000.0
            );
        }
        let font = FontId::proportional(11.0);
        let text = painter.layout(text, font, colors().text_dim, area.width() - 12.0);
        let corner = pos2(area.left() + 6.0, axes.top + 10.0);
        painter.galley(corner, text, colors().text_dim);
    }
}

/// `tab` is the button that shows the meter. It can cover the lower right corner.
fn grid(painter: &Painter, axes: &Axes, tab: Rect) {
    let area = axes.area;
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
            if frequency > axes.highest {
                break;
            }
            let x = axes.x(frequency);
            painter.vline(x, area.y_range(), Stroke::new(1.0, colors().grid));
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
                    colors().text_dim,
                );
            }
        }
    }

    let step = axes.gain_range / 3.0;
    // The frequencies need some space at the bottom.
    let lowest = axes.gain_db(name_bottom(area.right()) - 21.0) / step;
    let highest = axes.gain_db(area.top()) / step;
    for line in lowest.ceil() as i32..=highest as i32 {
        let gain = step * line as f32;
        let text = if line == 0 {
            "0".to_owned()
        } else {
            format!("{gain:+}")
        };
        let y = axes.y(gain);
        let color = if line == 0 {
            colors().zero_line
        } else {
            colors().grid
        };
        painter.hline(area.x_range(), y, Stroke::new(1.0, color));
        // Farther up are the buttons at the top of the window.
        let (y, align) = if y > axes.top + 1.0 {
            (y - 1.0, Align2::RIGHT_BOTTOM)
        } else if y > axes.top - 1.0 {
            (y + 1.0, Align2::RIGHT_TOP)
        } else {
            continue;
        };
        label(
            pos2(area.right() - 4.0, y),
            align,
            text,
            10.0,
            colors().curve,
        );
    }
}

fn spectra(painter: &Painter, axes: &Axes, live: &Live) {
    // The second one matters most, so it stands out more.
    let fills = [0.12, 0.22];
    for (index, spectrum) in live.analyzer.spectra.iter().enumerate() {
        if live.shown[index] {
            let color = (colors().spectra()[index], fills[index]);
            draw_spectrum(painter, axes, spectrum, live.settings, color);
        }
    }
}

fn draw_spectrum(
    painter: &Painter,
    axes: &Axes,
    spectrum: &Spectrum,
    settings: &AnalyzerSettings,
    (color, fill): (Color32, f32),
) {
    let area = axes.area;
    let sample_rate = axes.sample_rate as f32;
    let points: Vec<Pos2> = axes
        .columns()
        .map(|x| {
            let from = axes.frequency(x - STEP / 2.0);
            let to = axes.frequency(x + STEP / 2.0);
            let level = spectrum.level_between(from / sample_rate, to / sample_rate);
            let tilted = level + settings.tilt * (axes.frequency(x) / 1_000.0).log2();
            let y = axes.top - tilted / settings.range * (area.bottom() - axes.top);
            pos2(x, y.clamp(area.top(), area.bottom() + 10.0))
        })
        .collect();
    fill_to(painter, &points, area.bottom(), color.gamma_multiply(fill));
    painter.add(Shape::line(
        points,
        Stroke::new(1.0, color.gamma_multiply(0.9)),
    ));
}
