// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! The big picture: the EQ curve, its bands and the spectrum.

use egui::{CursorIcon, Id, PointerButton, Popup, Pos2, Rect, Response, Sense, Ui, Vec2};
use pequliar_dsp::{FrequencyRange, Shape};

use super::{
    controls::{Quantity, Slide, context_menu, speed, wheel, wheel_clicks},
    copies::BandCopy,
    drag::{Drag, Held},
    draw::{self, DrawnBand},
    edit::Setter,
    fade,
    keyboard::{command_held, shift_held},
    scale::{HANDLE_RADIUS, Scale},
    selection::{Selection, each},
    spectrum::Spectrum,
    state::AnalyzerSettings,
};
use crate::{
    choices::{DetectorRange, ShapeChoice},
    params::{BAND_COUNT, BandParams, EqParams, MAX_FREQUENCY, MAX_GAIN, MIN_FREQUENCY},
    shared::{Listen, ListenSource},
};

/// How close to a handle the mouse must be to listen to that band's range.
const LISTEN_DISTANCE: f32 = 26.0;
/// How close to a handle behind the band panel the mouse must be to reach it.
const REACH_DISTANCE: f32 = 16.0;
/// How much of the spectrum to listen to elsewhere, in octaves, until the user
/// changes it. The graph is logarithmic, so this is equally wide everywhere.
const LISTEN_OCTAVES: f64 = 2.0;
const LISTEN_LIMITS: (f64, f64) = (0.25, 10.0);
/// How much wider than a band's own range to listen, so that its surroundings
/// can be heard too.
const LISTEN_STRETCH: f64 = 2.0;

/// What the sound is doing now.
pub struct Live<'a> {
    pub settings: &'a AnalyzerSettings,
    pub spectra: &'a [Spectrum; 2],
    pub shown: [bool; 2],
    /// Whether to draw what all bands together do to the phase.
    pub shows_phase: bool,
    /// How far the dynamics have moved the gain of each band, in dB.
    pub shifts: [f32; BAND_COUNT],
    /// The button that shows the meter can lie on top of the graph.
    pub meter_tab: Rect,
}

pub struct Graph {
    pub selected: Selection,
    drag: Option<Drag>,
    /// The handle behind the band panel that the mouse is close to.
    reached: Option<(usize, Held)>,
    /// Where the user started to draw a box around bands.
    box_start: Option<Pos2>,
    /// Whether the menu of the background is about pasting, and not about the
    /// selected bands.
    menu_pastes: bool,
    /// How much of the spectrum to listen to away from the bands, in octaves.
    /// The project doesn't save this, so it starts again with the plugin.
    listen_octaves: f64,
    /// The end of the detector's frequencies that the user drags.
    detector_drag: Option<DetectorDrag>,
    /// The band panel asks for this while the user wants to hear what a band
    /// reacts to.
    pub heard_detector: Option<Listen>,
}

impl Default for Graph {
    fn default() -> Self {
        Self {
            selected: Selection::default(),
            drag: None,
            reached: None,
            box_start: None,
            menu_pastes: false,
            listen_octaves: LISTEN_OCTAVES,
            detector_drag: None,
            heard_detector: None,
        }
    }
}

/// What the user listens to while holding Shift.
#[derive(Clone, Copy)]
enum Listening {
    /// What a band does, by its index.
    Band(usize),
    /// The surroundings of a frequency.
    Around(f64),
}

struct DetectorDrag {
    /// Whether this is the second of the two ends.
    is_second: bool,
    x: f32,
    slide: Slide,
}

/// The end of a dynamic range as it is drawn.
struct RangeEnd {
    band: usize,
    position: Pos2,
    is_hovered: bool,
}

/// The end of the frequencies that a band reacts to, as it is drawn.
struct DetectorEnd {
    band: usize,
    x: f32,
    text: Option<String>,
}

impl Graph {
    /// The band panel may cover the area `panel`. Returns what the user wants to
    /// hear on its own.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        params: &EqParams,
        set: &mut Setter,
        scale: Scale,
        panel: Rect,
        live: &Live,
    ) -> Option<Listen> {
        self.selected.refresh(params);

        // The background comes first, so that the handles lie on top of it. A click
        // that just misses a button at the top shouldn't change any bands.
        let background = ui.interact(
            scale.free_area(),
            ui.scope_id().with("graph"),
            Sense::click_and_drag(),
        );
        // A click that closes a menu shouldn't take the band panel away as well.
        if background.clicked() && !Popup::is_any_open(ui.ctx()) {
            self.selected.set([]);
        }
        if background.double_clicked()
            && let Some(position) = background.interact_pointer_pos()
        {
            let band = new_band(&params.bands[0], &scale, position);
            self.selected.add(&[band], params, set);
        }
        let selection_box = self.selection_box(ui, &background, params, &scale);
        if background.secondary_clicked() {
            self.menu_pastes = self.selected.is_empty();
        }
        // The click that closes a menu can also change the selection. Don't
        // switch to the other menu then.
        if self.menu_pastes == self.selected.is_empty() {
            context_menu(&background, |ui| {
                if self.menu_pastes {
                    self.selected.paste_menu(ui, params, set);
                } else {
                    self.selected.menu(ui, params, set);
                }
            });
        }

        self.reached = self.handle_behind(ui, params, &scale, panel);
        let mut hovered = None;
        let mut order = self.selected.drawing_order();
        order.retain(|index| params.bands[*index].used.value());
        // These lie below the handles, but above the background.
        let detector_ends = self.detector_ends(ui, params, set, &scale);
        let range_ends = self.range_ends(ui, &order, params, set, &scale);
        for &index in &order {
            let handle = scale.handle(&params.bands[index]);
            let size = self.reach((index, Held::Handle), HANDLE_RADIUS * 2.6);
            let response = ui
                .interact(
                    Rect::from_center_size(handle, size),
                    Id::unique(("band", index)),
                    Sense::click_and_drag(),
                )
                .on_hover_cursor(CursorIcon::Grab);
            if response.hovered() {
                hovered = Some(index);
            }
            self.handle_input(ui, index, params, set, &scale, &response);
        }
        let held_range_end = range_ends.iter().find(|end| end.is_hovered);
        let is_over_background = background.hovered() || held_range_end.is_some();
        let listening = self.listening(ui, params, &scale, hovered, is_over_background);
        self.scroll(ui, params, set, hovered, is_over_background, listening);
        let listen = listening.map(|listening| match listening {
            Listening::Band(index) => {
                let filter = params.bands[index].target();
                Listen {
                    range: filter.range().stretched(filter.frequency, LISTEN_STRETCH),
                    source: ListenSource::Band(index),
                }
            }
            Listening::Around(center) => Listen {
                range: FrequencyRange::around(center, self.listen_octaves),
                source: ListenSource::Input,
            },
        });
        let listen = listen.or(self.heard_detector.take());

        let bands: Vec<DrawnBand> = order
            .iter()
            .map(|&index| DrawnBand::new(index, &params.bands[index], &scale, live.shifts[index]))
            .collect();
        let painter = &ui.painter_at(scale.area);
        draw::background(painter, &scale, live.meter_tab);
        draw::spectra(painter, &scale, live);
        for end in detector_ends {
            draw::detector_end(painter, &scale, end.x, end.band, end.text);
        }
        for end in &range_ends {
            draw::range_end(painter, end.position, end.band, end.is_hovered);
        }
        let is_linear = params.linear_length().is_some();
        let selected = &self.selected;
        let phase = draw::PhaseView {
            shows_all: live.shows_phase,
            is_linear,
        };
        draw::bands(painter, &scale, &bands, selected, hovered, phase);
        if let Some(area) = selection_box {
            draw::selection_box(painter, area);
        }
        let explained = self.dragged().or(hovered);
        let explained = explained.or(held_range_end.map(|end| end.band));
        for (index, band) in params.bands.iter().enumerate() {
            let id = ui.scope_id().with(("values", index));
            let opacity = fade::opacity(ui.ctx(), id, explained == Some(index));
            if opacity > 0.0 {
                let mut painter = painter.clone();
                painter.multiply_opacity(opacity);
                draw::values(&painter, &scale, band, is_linear);
            }
        }
        if params.bypass.value() {
            draw::bypassed(painter, scale.area);
        }
        if let Some(Listening::Around(center)) = listening {
            draw::octaves(painter, &scale, center, self.listen_octaves);
        }
        if let Some(listen) = listen {
            draw::range(painter, &scale, listen.range);
        }
        listen
    }

    /// Whether the user is busy with something that the band panel may cover.
    pub fn needs_space(&self) -> bool {
        self.drag.is_some()
            || self.detector_drag.is_some()
            || self.box_start.is_some()
            || self.reached.is_some()
    }

    /// How large the area is in which the user can take hold of something. `usual` is
    /// its width while the band panel doesn't cover it.
    fn reach(&self, handle: (usize, Held), usual: f32) -> Vec2 {
        let is_covered = self.reached == Some(handle) && !self.selected.is_empty();
        Vec2::splat(if is_covered {
            2.0 * REACH_DISTANCE
        } else {
            usual
        })
    }

    /// The handle, or the end of a dynamic range, behind the band panel that the
    /// user wants to reach.
    fn handle_behind(
        &self,
        ui: &Ui,
        params: &EqParams,
        scale: &Scale,
        panel: Rect,
    ) -> Option<(usize, Held)> {
        let (mouse, has_moved, is_pressed) = ui.input(|input| {
            let pointer = &input.pointer;
            let has_moved = pointer.delta() != Vec2::ZERO;
            (pointer.hover_pos(), has_moved, pointer.any_down())
        });
        // Turning a knob may lead the mouse past a handle.
        if is_pressed {
            return self.reached;
        }
        if Popup::is_any_open(ui.ctx()) || ui.text_edit_focused() {
            return None;
        }
        // The mouse has to go to the handle. If a handle comes to the mouse, the
        // user is busy with the panel, for example with the wheel over a knob.
        if !has_moved && self.reached.is_none() {
            return None;
        }
        let mouse = mouse?;
        let band = self.nearest(params, scale, mouse, REACH_DISTANCE);
        let band = band.map(|index| {
            let position = scale.handle(&params.bands[index]);
            (position, (index, Held::Handle))
        });
        let ends = self.selected.dynamic(params).into_iter().map(|band| {
            let position = scale.in_sight(scale.range_end(band));
            (position, (params.index_of(band), Held::RangeEnd))
        });
        // The handles lie on top, so they come first here as well.
        band.into_iter()
            .chain(ends)
            .min_by(|(a, _), (b, _)| a.distance(mouse).total_cmp(&b.distance(mouse)))
            .filter(|(position, _)| position.distance(mouse) < REACH_DISTANCE)
            .filter(|(position, _)| panel.expand(HANDLE_RADIUS).contains(*position))
            .map(|(_, handle)| handle)
    }

    /// The band with the handle closest to the mouse, but not farther away than
    /// `distance`.
    fn nearest(
        &self,
        params: &EqParams,
        scale: &Scale,
        mouse: Pos2,
        distance: f32,
    ) -> Option<usize> {
        let distance_to = |index: &usize| scale.handle(&params.bands[*index]).distance(mouse);
        // Of handles in the same place, this finds the one on top.
        self.selected
            .drawing_order()
            .into_iter()
            .rev()
            .filter(|index| params.bands[*index].used.value())
            .min_by(|a, b| distance_to(a).total_cmp(&distance_to(b)))
            .filter(|index| distance_to(index) < distance)
    }

    /// The band that the user is dragging.
    fn dragged(&self) -> Option<usize> {
        self.drag.as_ref().map(|drag| drag.main)
    }

    /// The mouse wheel changes the Q of the band under the mouse, or of the
    /// selected bands from anywhere on the graph. With Ctrl, it changes the dynamic
    /// range instead, and with Shift how much to listen to.
    fn scroll(
        &mut self,
        ui: &Ui,
        params: &EqParams,
        set: &mut Setter,
        hovered: Option<usize>,
        is_over_background: bool,
        listening: Option<Listening>,
    ) {
        if is_over_background && matches!(listening, Some(Listening::Around(_))) {
            let times = f64::from(wheel_clicks(ui) / 4.0).exp2();
            let (least, most) = LISTEN_LIMITS;
            self.listen_octaves = (self.listen_octaves * times).clamp(least, most);
        }
        let mut bands = match hovered {
            Some(index) if !self.selected.contains(index) => vec![&params.bands[index]],
            None if !is_over_background || shift_held(ui) => Vec::new(),
            _ => self.selected.bands(params),
        };
        if command_held(ui) {
            bands.retain(|band| band.filter_shape().uses_gain());
            let ranges = each(&bands, |band| &band.dynamics.range);
            wheel(ui, set, &ranges, Quantity::Gain);
        } else {
            bands.retain(|band| band.filter_shape().uses_q());
            wheel(ui, set, &each(&bands, |band| &band.q), Quantity::Q);
        }
    }

    /// Lets the user drag the frequencies that the selected bands react to, if
    /// those aren't the bands' own.
    fn detector_ends(
        &mut self,
        ui: &Ui,
        params: &EqParams,
        set: &mut Setter,
        scale: &Scale,
    ) -> Vec<DetectorEnd> {
        let mut bands = self.selected.dynamic(params);
        bands.retain(|band| band.dynamics.detector_range.value() == DetectorRange::Custom);
        let Some(main) = bands.first() else {
            self.detector_drag = None;
            return Vec::new();
        };
        let main = params.index_of(main);
        let mut end = |is_second: bool| {
            let ends = each(&bands, |band| {
                if is_second {
                    &band.dynamics.detector_high
                } else {
                    &band.dynamics.detector_low
                }
            });
            let x = scale.x(ends[0].value());
            let area = Rect::from_x_y_ranges(x - 5.0..=x + 5.0, scale.free_area().y_range());
            let id = ui.scope_id().with(("detector", is_second));
            let response = ui
                .interact(area, id, Sense::click_and_drag())
                .on_hover_cursor(CursorIcon::ResizeHorizontal);
            if response.drag_started_by(PointerButton::Primary) {
                ends.iter().for_each(|end| set.begin(*end));
                let slide = Slide::new(&ends);
                self.detector_drag = Some(DetectorDrag {
                    is_second,
                    x,
                    slide,
                });
            }
            let mut is_dragged = false;
            if let Some(drag) = self.detector_drag.as_mut()
                && drag.is_second == is_second
            {
                is_dragged = true;
                if response.drag_delta().x != 0.0 {
                    drag.x += response.drag_delta().x * speed(ui);
                    let frequency = scale.frequency(drag.x);
                    let frequency = frequency.clamp(MIN_FREQUENCY, MAX_FREQUENCY);
                    drag.slide
                        .move_to(frequency, set, &ends, Quantity::Frequency);
                }
                if !response.dragged() {
                    ends.iter().for_each(|end| set.end(*end));
                    self.detector_drag = None;
                }
            }
            let is_shown = is_dragged || response.hovered();
            DetectorEnd {
                band: main,
                x: scale.x(ends[0].value()),
                text: is_shown.then(|| {
                    format!(
                        "Reacts {} {}",
                        if is_second { "up to" } else { "from" },
                        ends[0]
                    )
                }),
            }
        };
        vec![end(false), end(true)]
    }

    /// Lets the user drag the dynamic range of the selected bands.
    fn range_ends(
        &mut self,
        ui: &Ui,
        order: &[usize],
        params: &EqParams,
        set: &mut Setter,
        scale: &Scale,
    ) -> Vec<RangeEnd> {
        let mut ends = Vec::new();
        for &band in order {
            let settings = &params.bands[band];
            let is_dragged = |drag: &Drag| drag.held == Held::RangeEnd && drag.main == band;
            let is_dragged = self.drag.as_ref().is_some_and(is_dragged);
            if !is_dragged && !(self.selected.contains(band) && settings.is_dynamic()) {
                continue;
            }
            let position = scale.in_sight(scale.range_end(settings));
            let size = self.reach((band, Held::RangeEnd), 16.0);
            let response = ui
                .interact(
                    Rect::from_center_size(position, size),
                    Id::unique(("range end", band)),
                    Sense::click_and_drag(),
                )
                .on_hover_cursor(CursorIcon::ResizeVertical);
            self.drag(ui, (band, Held::RangeEnd), params, set, scale, &response);
            if response.double_clicked() {
                for band in self.selected.dynamic(params) {
                    set.set(&band.dynamics.range, 0.0);
                }
            }
            ends.push(RangeEnd {
                band,
                position: scale.in_sight(scale.range_end(settings)),
                is_hovered: response.hovered() || is_dragged,
            });
        }
        ends
    }

    /// What is under the mouse while Shift is held.
    fn listening(
        &self,
        ui: &Ui,
        params: &EqParams,
        scale: &Scale,
        hovered: Option<usize>,
        is_over_background: bool,
    ) -> Option<Listening> {
        if !shift_held(ui) || Popup::is_any_open(ui.ctx()) {
            return None;
        }
        // A handle that moves in fine steps lags behind the mouse.
        if let Some(index) = self.dragged().or(hovered) {
            return Some(Listening::Band(index));
        }
        let mouse = ui.input(|input| input.pointer.hover_pos())?;
        if !is_over_background {
            return None;
        }
        Some(match self.nearest(params, scale, mouse, LISTEN_DISTANCE) {
            Some(index) => Listening::Band(index),
            None => Listening::Around(f64::from(scale.frequency(mouse.x))),
        })
    }

    /// Lets the user draw a box, and selects the bands in it.
    fn selection_box(
        &mut self,
        ui: &Ui,
        background: &Response,
        params: &EqParams,
        scale: &Scale,
    ) -> Option<Rect> {
        if background.drag_started_by(PointerButton::Primary) {
            self.box_start = ui.input(|input| input.pointer.press_origin());
        }
        let start = self.box_start?;
        if !background.dragged_by(PointerButton::Primary) {
            self.box_start = None;
            // The mouse may have moved since the last frame, so look once more.
            if !background.drag_stopped() {
                return None;
            }
        }
        let mouse = scale.free_area().clamp(background.interact_pointer_pos()?);
        let area = Rect::from_two_pos(start, mouse);
        let inside = params
            .bands
            .iter()
            .enumerate()
            .filter(|(_, band)| band.used.value() && area.contains(scale.handle(band)));
        self.selected.set(inside.map(|(index, _)| index));
        Some(area)
    }

    fn handle_input(
        &mut self,
        ui: &Ui,
        index: usize,
        params: &EqParams,
        set: &mut Setter,
        scale: &Scale,
        response: &Response,
    ) {
        let band = &params.bands[index];
        if response.clicked() {
            self.selected.set([index]);
        }
        if response.double_clicked() {
            set.set(&band.on, !band.on.value());
        }
        self.drag(ui, (index, Held::Handle), params, set, scale, response);
        if response.secondary_clicked() {
            self.selected.take_hold(index);
        }
        context_menu(response, |ui| self.selected.menu(ui, params, set));
    }

    /// Moves the selected bands, or the ends of their dynamic range.
    fn drag(
        &mut self,
        ui: &Ui,
        (index, held): (usize, Held),
        params: &EqParams,
        set: &mut Setter,
        scale: &Scale,
        response: &Response,
    ) {
        if response.drag_started_by(PointerButton::Primary) {
            self.selected.take_hold(index);
            self.drag = Some(Drag::new(index, held, &self.selected, params, scale));
        }
        let is_this = |drag: &&mut Drag| drag.main == index && drag.held == held;
        if let Some(drag) = self.drag.as_mut().filter(is_this) {
            drag.follow(ui, response, params, set, scale);
            if response.drag_stopped() {
                drag.finish(params, set);
                self.drag = None;
                // The user may want to correct it right away.
                self.reached = Some((index, held));
            }
        }
    }
}

/// The band that the user gets by adding one at `position`.
fn new_band(defaults: &BandParams, scale: &Scale, position: Pos2) -> BandCopy {
    let frequency = scale
        .frequency(position.x)
        .clamp(MIN_FREQUENCY, MAX_FREQUENCY);
    let height = scale.gain_db(position.y).clamp(-MAX_GAIN, MAX_GAIN);
    // Without any scale, at least it gets there once the user sets one.
    let gain = scale.band_gain(position.y).unwrap_or(height);
    // Near the ends, people usually want to change everything beyond.
    let shape = match (frequency, gain < 0.0) {
        (..=30.0, true) => ShapeChoice::LowCut,
        (..=30.0, false) => ShapeChoice::LowShelf,
        (12_000.0.., true) => ShapeChoice::HighCut,
        (12_000.0.., false) => ShapeChoice::HighShelf,
        _ => ShapeChoice::Bell,
    };
    let gain = if Shape::from(shape).uses_gain() {
        gain
    } else {
        0.0
    };
    BandCopy::new(defaults, shape, frequency, gain)
}
