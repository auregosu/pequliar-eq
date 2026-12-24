// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! The settings of the selected bands, in a box that floats over the graph.

use egui::{
    Align, Area, Color32, FontId, Layout, Rect, Sense, Ui, UiBuilder, lerp, pos2,
    text::{LayoutJob, TextFormat},
    vec2,
};
use nice_plug::context::gui::GuiContext;
use pequliar_dsp::Shape;

use super::{
    App,
    controls::{Quantity, choice, gain_knob, knob},
    draw, dynamics_panel, fade,
    icons::{self, Icon, icon_button},
    selection::each,
    theme,
};
use crate::params::{BandParams, EqParams};

/// Without the part for the dynamics.
const WIDTH: f32 = 496.0;
/// Without the bump.
const HEIGHT: f32 = 104.0;
/// How much higher the box is in the middle, where the large knob is.
const BUMP: f32 = 14.0;
/// Leaves the frequencies at the bottom of the graph in sight.
const DISTANCE_TO_BOTTOM: f32 = 24.0;
/// The same on both sides, so that the knobs are in the middle.
const SIDE_WIDTH: f32 = 120.0;
/// How far the button that makes the bands dynamic or static sticks out on the
/// right.
const FLAP_WIDTH: f32 = 20.0;
/// While the wheel turns at least this often, in seconds, it counts as one
/// movement.
const WHEEL_PAUSE: f32 = 0.6;
/// How visible the box is while it lets the user reach the graph behind it.
const GHOST: f32 = 0.25;

const HINT: &str = "Double-click the graph to add a band. Drag it to move it, scroll over it to \
                    change its Q, and right-click it for more.\n\
                    Click \"DYNAMICS\" beside the settings of a band to make its gain follow the \
                    sound, or scroll over the band with Ctrl.\n\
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

/// Where the box goes on the graph. It is wider for dynamic bands.
pub fn area(graph: Rect, is_dynamic: bool) -> Rect {
    let mut size = vec2(WIDTH, HEIGHT + BUMP);
    if is_dynamic {
        size.x += dynamics_panel::WIDTH;
    }
    let bottom = graph.bottom() - DISTANCE_TO_BOTTOM;
    Rect::from_min_size(pos2(graph.center().x - size.x / 2.0, bottom - size.y), size)
}

/// The button on the right side of `panel` that makes the bands dynamic, or the
/// small one that makes them static again.
fn flap(panel: Rect, is_dynamic: bool) -> Rect {
    let side = panel.with_min_y(panel.top() + BUMP).y_range().shrink(14.0);
    let height = if is_dynamic { FLAP_WIDTH } else { side.span() };
    Rect::from_min_size(pos2(panel.right(), side.min), vec2(FLAP_WIDTH, height))
}

/// The part of the graph that the box covers.
pub fn covered(graph: Rect, is_dynamic: bool) -> Rect {
    let area = area(graph, is_dynamic);
    area.union(flap(area, is_dynamic))
}

impl App {
    /// Whether the box has the part for the dynamics.
    pub fn shows_dynamics(&mut self, ui: &Ui) -> bool {
        let main = self.graph.selected.main();
        // A band without a dynamic range is static. But while the user is changing
        // the range, it may pass zero, and that shouldn't take its knob away.
        let is_busy = ui.input(|input| {
            input.pointer.any_down() || input.time_since_last_scroll() < WHEEL_PAUSE
        });
        let is_dynamic = self.graph.selected.is_dynamic(&self.params)
            || main.is_some() && is_busy && self.shown_dynamics == main;
        self.shown_dynamics = main.filter(|_| is_dynamic);
        is_dynamic
    }

    /// Shows the box while a band is selected.
    pub fn band_panel(&mut self, ui: &mut Ui, graph: Rect, is_dynamic: bool, host: &GuiContext) {
        let is_empty = !self.params.bands.iter().any(|band| band.used.value());
        hint(ui, graph, is_empty);
        let is_ghost = self.graph.needs_space();
        let ghosting = fade::opacity(ui.ctx(), ui.scope_id().with("ghost"), is_ghost);
        let Some(main) = self.graph.selected.main() else {
            return;
        };
        let area = area(graph, is_dynamic);
        // In a layer of its own, the box can let the mouse through to the graph.
        let layer = Area::new(ui.scope_id().with("band panel"))
            .fixed_pos(area.min)
            .constrain(false)
            .interactable(!is_ghost);
        layer.show(ui.ctx(), |ui| {
            ui.multiply_opacity(lerp(1.0..=GHOST, ghosting));
            self.dynamics_flap(ui, area, is_dynamic, host);
            // Keeps the mouse away from the graph behind the box.
            ui.allocate_rect(area, Sense::click_and_drag());
            draw::panel(ui.painter(), area, WIDTH, BUMP);
            let (area, dynamics) = area.split_left_right_at_x(area.left() + WIDTH);

            let mut base = area.shrink2(vec2(14.0, 0.0));
            base.set_top(area.top() + BUMP);
            let (left, rest) = base.split_left_right_at_x(base.left() + SIDE_WIDTH);
            let (middle, right) = rest.split_left_right_at_x(base.right() - SIDE_WIDTH);
            // The knobs also use the space in the bump.
            let middle = Rect::from_min_max(pos2(middle.left(), area.top()), middle.max);

            column(ui, left, |ui| self.filter(ui, main, host));
            let layout = Layout::left_to_right(Align::Max);
            ui.scope_builder(UiBuilder::new().max_rect(middle).layout(layout), |ui| {
                self.knobs(ui, main, is_dynamic, host)
            });
            let mut action = None;
            column(ui, right, |ui| action = self.actions(ui, main, host));
            if is_dynamic {
                let mut area = dynamics;
                area.min.y += BUMP;
                self.dynamics(ui, area, main, host);
            }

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

    /// The button that makes the bands dynamic, or static again.
    fn dynamics_flap(&mut self, ui: &mut Ui, panel: Rect, is_dynamic: bool, host: &GuiContext) {
        let area = flap(panel, is_dynamic);
        let is_possible = is_dynamic || !self.graph.selected.with_gain(&self.params).is_empty();
        let hint = if is_dynamic {
            "Make static"
        } else {
            "Let the gain follow the sound"
        };
        let response = ui
            .add_enabled_ui(is_possible, |ui| ui.allocate_rect(area, Sense::click()))
            .inner
            .on_hover_text(hint)
            .on_disabled_hover_text("This filter has no gain that could follow the sound");
        if response.clicked() {
            let set = &mut self.editing.setter(host);
            let selected = &self.graph.selected;
            selected.make_dynamic(!is_dynamic, &self.params, set);
            // This isn't a range that only passes zero.
            self.shown_dynamics = None;
        }
        let color = match (is_possible, response.hovered()) {
            (false, _) => theme::GRID_CENTER,
            (true, false) => theme::DIM,
            (true, true) => theme::CURVE,
        };
        let painter = ui.painter();
        draw::flap(painter, area);
        if is_dynamic {
            icons::draw(painter, Icon::Cross, area.center(), color);
        } else {
            draw::vertical_text(painter, area.center(), "DYNAMICS", color);
        }
    }

    /// The left side: what kind of filter this is.
    fn filter(&mut self, ui: &mut Ui, main: usize, host: &GuiContext) {
        let bands = self.graph.selected.bands(&self.params);
        let set = &mut self.editing.setter(host);

        let is_on = are_on(&bands);
        let hint = if is_on { "Turn off" } else { "Turn on" };
        if icon_button(ui, Icon::Power(color(main, &bands)), hint).clicked() {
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

    fn knobs(&mut self, ui: &mut Ui, main: usize, is_dynamic: bool, host: &GuiContext) {
        let bands = self.graph.selected.bands(&self.params);
        let dynamic = if is_dynamic {
            self.graph.selected.in_dynamics_panel(&self.params)
        } else {
            Vec::new()
        };
        let set = &mut self.editing.setter(host);
        let color = color(main, &bands);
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
            if let Some(shown) = dynamic.first() {
                let ranges = each(&dynamic, |band| &band.dynamics.range);
                let shift = self.shared.activity[index_of(shown, &self.params)].shift();
                gain_knob(ui, set, &gains, &ranges, shift, color, large);
            } else {
                knob(ui, set, &gains, Quantity::Gain, "Gain", color, large);
            }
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

/// Explains the graph while it is empty, where the spectrum rarely reaches.
fn hint(ui: &Ui, graph: Rect, is_empty: bool) {
    let opacity = fade::opacity(ui.ctx(), ui.scope_id().with("hint"), is_empty);
    if opacity == 0.0 {
        return;
    }
    let mut painter = ui.painter().clone();
    painter.multiply_opacity(opacity);
    let mut text = LayoutJob::simple(
        HINT.to_owned(),
        FontId::proportional(12.5),
        theme::DIM,
        graph.width() - 40.0,
    );
    text.halign = Align::Center;
    let text = painter.layout_job(text);
    let place = graph.center_top() + vec2(0.0, 30.0);
    painter.galley(place, text, theme::DIM);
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

fn are_on(bands: &[&BandParams]) -> bool {
    bands.iter().all(|band| band.on.value())
}

/// The color for the controls. It is grey while the bands are off.
fn color(main: usize, bands: &[&BandParams]) -> Color32 {
    if are_on(bands) {
        theme::band_color(main)
    } else {
        theme::DIM
    }
}

pub fn index_of(band: &BandParams, params: &EqParams) -> usize {
    let is_same = |other: &BandParams| std::ptr::eq(other, band);
    params.bands.iter().position(is_same).unwrap_or_default()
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
