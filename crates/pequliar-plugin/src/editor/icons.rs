// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! Small buttons with a picture. They are drawn here, because fonts don't have
//! all of them.

use std::f32::consts::PI;

use egui::{Color32, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, vec2};

use super::theme;

#[derive(Clone, Copy)]
pub enum Icon {
    /// In this color.
    Power(Color32),
    Previous,
    Next,
    Duplicate,
    Bin,
    Cross,
}

pub fn icon_button(ui: &mut Ui, icon: Icon, hint: &str) -> Response {
    let (area, response) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::click());
    let response = response.on_hover_text(hint);
    let widgets = &ui.visuals().widgets;
    let (fill, color) = match (ui.is_enabled(), response.hovered()) {
        (false, _) => (Color32::TRANSPARENT, theme::GRID_CENTER),
        (true, false) => (widgets.inactive.weak_bg_fill, theme::TEXT),
        (true, true) => (widgets.hovered.weak_bg_fill, theme::TEXT),
    };
    ui.painter().rect_filled(area, 4.0, fill);
    draw(ui.painter(), icon, area.center(), color);
    response
}

pub fn draw(painter: &Painter, icon: Icon, center: Pos2, color: Color32) {
    let stroke = Stroke::new(1.3, color);
    let line = |points: &[(f32, f32)]| {
        let points = points.iter().map(|(x, y)| center + vec2(*x, *y));
        painter.add(Shape::line(points.collect(), stroke));
    };
    let triangle = |side: f32| {
        let corners = [vec2(-3.0, -4.5), vec2(4.0, 0.0), vec2(-3.0, 4.5)];
        let corners = corners.map(|corner| center + vec2(corner.x * side, corner.y));
        painter.add(Shape::convex_polygon(corners.to_vec(), color, Stroke::NONE));
    };
    match icon {
        Icon::Power(color) => {
            let stroke = Stroke::new(1.6, color);
            // A circle with a gap at the top, and a line through it.
            let circle = (0..=24).map(|step| {
                let angle = PI * (-0.3 + 1.6 * step as f32 / 24.0);
                center + vec2(0.0, 0.5) + 5.5 * vec2(angle.cos(), angle.sin())
            });
            painter.add(Shape::line(circle.collect(), stroke));
            painter.vline(center.x, center.y - 6.5..=center.y - 0.5, stroke);
        }
        Icon::Previous => triangle(-1.0),
        Icon::Next => triangle(1.0),
        Icon::Duplicate => {
            let front = Rect::from_center_size(center + vec2(1.5, 1.5), vec2(8.0, 8.0));
            painter.rect_stroke(front, 1.5, stroke, StrokeKind::Middle);
            line(&[(-5.5, 2.5), (-5.5, -5.5), (2.5, -5.5)]);
        }
        Icon::Bin => {
            line(&[(-5.5, -3.5), (5.5, -3.5)]);
            line(&[(-2.0, -3.5), (-2.0, -5.5), (2.0, -5.5), (2.0, -3.5)]);
            line(&[(-4.0, -3.5), (-3.3, 5.5), (3.3, 5.5), (4.0, -3.5)]);
            line(&[(-1.2, -1.0), (-1.2, 3.0)]);
            line(&[(1.2, -1.0), (1.2, 3.0)]);
        }
        Icon::Cross => {
            line(&[(-3.5, -3.5), (3.5, 3.5)]);
            line(&[(-3.5, 3.5), (3.5, -3.5)]);
        }
    }
}
