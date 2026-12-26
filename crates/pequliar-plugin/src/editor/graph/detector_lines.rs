// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The two lines for the frequencies that dynamic bands react to. They are there while the
//! user has chosen a range that isn't the band's own.

use egui::{CursorIcon, PointerButton, Rect, Sense, Ui};
use nice_plug::params::FloatParam;

use super::{Axes, Graph, each};
use crate::{
    choices::DetectorRange,
    editor::{
        edit::Setter,
        widgets::{Quantity, Slide, speed},
    },
    params::{EqParams, MAX_FREQUENCY, MIN_FREQUENCY},
};

/// The user drags one of the lines.
pub struct DetectorDrag {
    end: End,
    x: f32,
    slide: Slide,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum End {
    Low,
    High,
}

/// A line as it is drawn.
pub struct DetectorLine {
    /// The index of the band that gives it its color.
    pub band: usize,
    pub x: f32,
    /// Only there while the user touches the line.
    pub text: Option<String>,
}

impl Graph {
    pub fn detector_lines(
        &mut self,
        ui: &Ui,
        params: &EqParams,
        set: &mut Setter,
        axes: &Axes,
    ) -> Vec<DetectorLine> {
        let mut bands = self.selected.dynamic(params);
        bands.retain(|band| band.dynamics.detector_range.value() == DetectorRange::Custom);
        let Some(main) = bands.first().map(|band| params.index_of(band)) else {
            self.detector_drag = None;
            return Vec::new();
        };
        let lines = [
            (End::Low, each(&bands, |band| &band.dynamics.detector_low)),
            (End::High, each(&bands, |band| &band.dynamics.detector_high)),
        ];
        lines
            .into_iter()
            .map(|(end, frequencies)| {
                let is_touched = self.drag_detector_line(ui, end, &frequencies, set, axes);
                let word = match end {
                    End::Low => "from",
                    End::High => "up to",
                };
                DetectorLine {
                    band: main,
                    x: axes.x(frequencies[0].value()),
                    text: is_touched.then(|| format!("Reacts {word} {}", frequencies[0])),
                }
            })
            .collect()
    }

    /// Returns whether the mouse is on the line or drags it.
    fn drag_detector_line(
        &mut self,
        ui: &Ui,
        end: End,
        frequencies: &[&FloatParam],
        set: &mut Setter,
        axes: &Axes,
    ) -> bool {
        let x = axes.x(frequencies[0].value());
        let area = Rect::from_x_y_ranges(x - 5.0..=x + 5.0, axes.free_area().y_range());
        let response = ui
            .interact(
                area,
                ui.scope_id().with(("detector", end)),
                Sense::click_and_drag(),
            )
            .on_hover_cursor(CursorIcon::ResizeHorizontal);
        if response.drag_started_by(PointerButton::Primary) {
            frequencies.iter().for_each(|param| set.begin(*param));
            let slide = Slide::new(frequencies);
            self.detector_drag = Some(DetectorDrag { end, x, slide });
        }
        let Some(drag) = self.detector_drag.as_mut().filter(|drag| drag.end == end) else {
            return response.hovered();
        };
        if response.drag_delta().x != 0.0 {
            drag.x += response.drag_delta().x * speed(ui);
            let frequency = axes.frequency(drag.x);
            let frequency = frequency.clamp(MIN_FREQUENCY, MAX_FREQUENCY);
            drag.slide
                .move_to(frequency, set, frequencies, Quantity::Frequency);
        }
        if !response.dragged() {
            frequencies.iter().for_each(|param| set.end(*param));
            self.detector_drag = None;
        }
        true
    }
}
