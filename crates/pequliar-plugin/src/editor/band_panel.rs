// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! The settings of the selected bands, in a box that floats over the graph.

use egui::{
    Align, FontId, Layout, Rect, Sense, Ui, UiBuilder, pos2,
    text::{LayoutJob, TextFormat},
    vec2,
};
use nice_plug::context::gui::GuiContext;
use pequliar_dsp::Shape;

use super::{
    App,
    controls::{Quantity, choice, knob},
    draw,
    icons::{Icon, icon_button},
    selection::each,
    theme,
};
use crate::params::BandParams;

const WIDTH: f32 = 496.0;
/// Without the bump.
const HEIGHT: f32 = 104.0;
/// How much higher the box is in the middle, where the large knob is.
const BUMP: f32 = 14.0;
/// Leaves the frequencies at the bottom of the graph in sight.
const DISTANCE_TO_BOTTOM: f32 = 24.0;
/// The same on both sides, so that the knobs are in the middle.
const SIDE_WIDTH: f32 = 120.0;
/// How visible the box is while the user drags something on the graph, which may
/// be behind it.
const FADED: f32 = 0.25;

const HINT: &str = "Double-click the graph to add a band. Drag it to move it, scroll over it to \
                    change its Q, and right-click it for more.\n\
                    Drag over an empty space to select several bands. Hold Ctrl to drag a band in \
                    only one direction.\n\
                    Hold Alt for finer steps, and Shift to hear only the frequencies under the \
                    mouse. Scroll to hear more or less of them.";

/// What to do once the box is drawn, because it changes the selection.
enum Action {
    Step { forward: bool },
    Duplicate,
    Delete,
}

impl App {
    /// Shows the box while a band is selected. Call this after the graph, so that
    /// the box lies on top of it.
    pub fn band_panel(&mut self, ui: &mut Ui, graph: Rect, host: &GuiContext) {
        let size = vec2(WIDTH, HEIGHT + BUMP);
        let bottom = graph.bottom() - DISTANCE_TO_BOTTOM;
        let area =
            Rect::from_min_size(pos2(graph.center().x - size.x / 2.0, bottom - size.y), size);
        let Some(main) = self.graph.selected.main() else {
            if !self.params.bands.iter().any(|band| band.used.value()) {
                hint(ui, graph);
            }
            self.band_panel_is_open = false;
            return;
        };
        if !self.band_panel_is_open && may_click_again(ui, area) {
            return;
        }
        self.band_panel_is_open = true;

        ui.scope(|ui| {
            if self.graph.is_dragging() {
                ui.set_opacity(FADED);
            }
            // Keeps the mouse away from the graph behind the box.
            ui.interact(
                area,
                ui.scope_id().with("band panel"),
                Sense::click_and_drag(),
            );
            draw::panel(ui.painter(), area, BUMP);

            let mut base = area.shrink2(vec2(14.0, 0.0));
            base.set_top(area.top() + BUMP);
            let (left, rest) = base.split_left_right_at_x(base.left() + SIDE_WIDTH);
            let (middle, right) = rest.split_left_right_at_x(base.right() - SIDE_WIDTH);
            // The knobs also use the space in the bump.
            let middle = Rect::from_min_max(pos2(middle.left(), area.top()), middle.max);

            column(ui, left, |ui| self.filter(ui, main, host));
            let layout = Layout::left_to_right(Align::Max);
            ui.scope_builder(UiBuilder::new().max_rect(middle).layout(layout), |ui| {
                self.knobs(ui, main, host)
            });
            let mut action = None;
            column(ui, right, |ui| action = self.actions(ui, main, host));

            let set = &mut self.editing.setter(host);
            let selected = &mut self.graph.selected;
            match action {
                Some(Action::Step { forward }) => selected.step(&self.params, forward),
                Some(Action::Duplicate) => selected.duplicate(&self.params, set),
                Some(Action::Delete) => selected.delete(&self.params, set),
                None => {}
            }
        });
    }

    /// The left side: what kind of filter this is.
    fn filter(&mut self, ui: &mut Ui, main: usize, host: &GuiContext) {
        let bands = self.graph.selected.bands(&self.params);
        let set = &mut self.editing.setter(host);

        let is_on = bands.iter().all(|band| band.on.value());
        let color = if is_on {
            theme::band_color(main)
        } else {
            theme::DIM
        };
        let hint = if is_on { "Turn off" } else { "Turn on" };
        if icon_button(ui, Icon::Power(color), hint).clicked() {
            for band in &bands {
                set.set(&band.on, !is_on);
            }
        }
        let shapes = each(&bands, |band| &band.shape);
        choice(ui, set, &shapes, "Shape", SIDE_WIDTH);
        let (any, with) = those_with(&bands, Shape::uses_slope);
        ui.add_enabled_ui(any, |ui| {
            let slopes = each(&with, |band| &band.slope);
            choice(ui, set, &slopes, "Slope", SIDE_WIDTH);
        });
    }

    fn knobs(&mut self, ui: &mut Ui, main: usize, host: &GuiContext) {
        let bands = self.graph.selected.bands(&self.params);
        let set = &mut self.editing.setter(host);
        let color = theme::band_color(main);
        ui.spacing_mut().item_spacing.x = 0.0;

        // Two small knobs beside a large one, with equal space around them.
        let small = vec2(68.0, 44.0);
        let large = vec2(84.0, 58.0);
        let used = 2.0 * small.x + large.x;
        ui.add_space((ui.available_width() - used) / 2.0);

        let frequencies = each(&bands, |band| &band.frequency);
        let quantity = Quantity::Frequency;
        knob(ui, set, &frequencies, quantity, "Frequency", color, small);
        let (any, with) = those_with(&bands, Shape::uses_gain);
        ui.add_enabled_ui(any, |ui| {
            let gains = each(&with, |band| &band.gain);
            knob(ui, set, &gains, Quantity::Gain, "Gain", color, large);
        });
        let (any, with) = those_with(&bands, Shape::uses_q);
        ui.add_enabled_ui(any, |ui| {
            let qs = each(&with, |band| &band.q);
            knob(ui, set, &qs, Quantity::Q, "Q", color, small);
        });
    }

    /// The right side: which band this is and what can be done with it.
    fn actions(&mut self, ui: &mut Ui, main: usize, host: &GuiContext) -> Option<Action> {
        let selected = &self.graph.selected;
        let bands = selected.bands(&self.params);
        let set = &mut self.editing.setter(host);
        let mut action = None;

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.add_enabled_ui(selected.can_step(&self.params), |ui| {
                if icon_button(ui, Icon::Previous, "Previous band").clicked() {
                    action = Some(Action::Step { forward: false });
                }
            });
            // Always equally wide, so that the arrows stay under the mouse.
            let (place, label) = ui.allocate_exact_size(vec2(52.0, 20.0), Sense::hover());
            let name = ui.painter().layout_job(band_name(main, bands.len() - 1));
            let corner = place.center() - name.size() / 2.0;
            ui.painter().galley(corner, name, theme::TEXT);
            if bands.len() > 1 {
                label.on_hover_text(format!("{} bands are selected", bands.len()));
            }
            ui.add_enabled_ui(selected.can_step(&self.params), |ui| {
                if icon_button(ui, Icon::Next, "Next band").clicked() {
                    action = Some(Action::Step { forward: true });
                }
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon_button(ui, Icon::Bin, &selected.delete_label()).clicked() {
                    action = Some(Action::Delete);
                }
            });
        });
        let placements = each(&bands, |band| &band.placement);
        choice(ui, set, &placements, "Placement", SIDE_WIDTH);
        ui.horizontal(|ui| {
            selected.invert_gain_button(ui, &self.params, set);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_enabled_ui(selected.has_space(&self.params), |ui| {
                    if icon_button(ui, Icon::Duplicate, "Duplicate").clicked() {
                        action = Some(Action::Duplicate);
                    }
                });
            });
        });
        action
    }
}

/// Whether a click in this area may be the first half of a double-click. The box
/// waits for the other half, which is meant for the graph and not for a button
/// that just appeared under the mouse.
fn may_click_again(ui: &Ui, area: Rect) -> bool {
    let double_click = ui.options(|options| options.input_options.max_double_click_delay);
    ui.input(|input| {
        let pointer = &input.pointer;
        let is_inside = pointer
            .latest_pos()
            .is_some_and(|mouse| area.contains(mouse));
        is_inside && f64::from(pointer.time_since_last_click()) < double_click
    })
}

/// Explains the graph while it is empty, where the spectrum rarely reaches.
fn hint(ui: &Ui, graph: Rect) {
    let mut text = LayoutJob::simple(
        HINT.to_owned(),
        FontId::proportional(12.5),
        theme::DIM,
        graph.width() - 40.0,
    );
    text.halign = Align::Center;
    let text = ui.painter().layout_job(text);
    let place = graph.center_top() + vec2(0.0, 30.0);
    ui.painter().galley(place, text, theme::DIM);
}

/// The number of the main band, and how many `others` are selected.
fn band_name(main: usize, others: usize) -> LayoutJob {
    let format = |size: f32, color| TextFormat {
        valign: Align::Center,
        ..TextFormat::simple(FontId::proportional(size), color)
    };
    let mut name = LayoutJob::default();
    let number = (main + 1).to_string();
    name.append(&number, 0.0, format(18.0, theme::band_color(main)));
    if others > 0 {
        name.append(&format!("(+{others})"), 4.0, format(12.0, theme::DIM));
    }
    name
}

/// Three rows below each other.
fn column(ui: &mut Ui, area: Rect, contents: impl FnOnce(&mut Ui)) {
    let area = area.shrink2(vec2(0.0, 10.0));
    ui.scope_builder(UiBuilder::new().max_rect(area), |ui| {
        ui.spacing_mut().item_spacing.y = 12.0;
        contents(ui);
    });
}

/// The bands that a control does something for, and whether there are any. If
/// not, these are all bands, and the control should be grey.
fn those_with<'a>(
    bands: &[&'a BandParams],
    uses: fn(Shape) -> bool,
) -> (bool, Vec<&'a BandParams>) {
    let mut with = bands.to_vec();
    with.retain(|band| uses(band.filter_shape()));
    let any = !with.is_empty();
    (any, if any { with } else { bands.to_vec() })
}
