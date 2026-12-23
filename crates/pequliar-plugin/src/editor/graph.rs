// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! The big picture: the EQ curve, its bands and the spectrum.

use egui::{CursorIcon, Id, PointerButton, Popup, Pos2, Rect, Response, Sense, Ui, Vec2, vec2};
use nice_plug::params::FloatParam;
use pequliar_dsp::FrequencyRange;

use super::{
    controls::{Quantity, speed, wheel, wheel_clicks},
    copies::BandCopy,
    draw::{self, DrawnBand},
    edit::Setter,
    keyboard::shift_held,
    scale::{HANDLE_RADIUS, Scale},
    selection::{Selection, each},
    spectrum::Spectrum,
    state::AnalyzerSettings,
};
use crate::params::{BandParams, EqParams, MAX_FREQUENCY, MAX_GAIN, MIN_FREQUENCY, ShapeChoice};

/// How close to a handle the mouse must be to listen to that band's range.
const LISTEN_DISTANCE: f32 = 26.0;
/// How much of the spectrum to listen to elsewhere, in octaves, until the user
/// changes it. The graph is logarithmic, so this is equally wide everywhere.
const LISTEN_OCTAVES: f64 = 2.0;
const LISTEN_LIMITS: (f64, f64) = (0.25, 10.0);
/// How much wider than a band's own range to listen, so that its surroundings
/// can be heard too.
const LISTEN_STRETCH: f64 = 2.0;

/// The two spectra behind the curve.
pub struct Spectra<'a> {
    pub settings: &'a AnalyzerSettings,
    pub spectra: &'a [Spectrum; 2],
    pub shown: [bool; 2],
}

pub struct Graph {
    pub selected: Selection,
    drag: Option<Drag>,
    /// Where the user started to draw a box around bands.
    box_start: Option<Pos2>,
    /// Whether the menu of the background is about pasting, and not about the
    /// selected bands.
    menu_pastes: bool,
    /// How much of the spectrum to listen to away from the bands, in octaves.
    /// The project doesn't save this, so it starts again with the plugin.
    listen_octaves: f64,
}

impl Default for Graph {
    fn default() -> Self {
        Self {
            selected: Selection::default(),
            drag: None,
            box_start: None,
            menu_pastes: false,
            listen_octaves: LISTEN_OCTAVES,
        }
    }
}

/// What the user listens to while holding Shift.
enum Listening<'a> {
    /// The range of a band.
    Band(&'a BandParams),
    /// The surroundings of a frequency.
    Around(f64),
}

struct Drag {
    /// The band under the mouse. The other selected bands move along.
    main: usize,
    bands: Vec<Dragged>,
    /// How far the mouse has moved them.
    distance: Vec2,
}

struct Dragged {
    index: usize,
    /// Where the band was, even if that is outside the graph.
    start: Pos2,
    moves_gain: bool,
}

impl Graph {
    /// Returns the range that the user wants to hear on its own.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        params: &EqParams,
        set: &mut Setter,
        scale: Scale,
        spectra: &Spectra,
    ) -> Option<FrequencyRange> {
        self.selected.refresh(params);

        // The background comes first, so that the handles lie on top of it.
        let background = ui.interact(
            scale.area,
            ui.scope_id().with("graph"),
            Sense::click_and_drag(),
        );
        if background.clicked() {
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
            background.context_menu(|ui| {
                if self.menu_pastes {
                    self.selected.paste_menu(ui, params, set);
                } else {
                    self.selected.menu(ui, params, set);
                }
            });
        }

        let mut hovered = None;
        let mut order = self.selected.drawing_order();
        order.retain(|index| params.bands[*index].used.value());
        for &index in &order {
            let handle = scale.handle(&params.bands[index]);
            let size = vec2(HANDLE_RADIUS, HANDLE_RADIUS) * 2.6;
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
        let listening = self.listening(ui, params, &scale, hovered);
        let is_over_background = background.hovered();
        self.scroll(ui, params, set, hovered, is_over_background, &listening);
        let range = listening.as_ref().map(|listening| match listening {
            Listening::Band(band) => {
                let filter = band.target();
                filter.range().stretched(filter.frequency, LISTEN_STRETCH)
            }
            Listening::Around(center) => FrequencyRange::around(*center, self.listen_octaves),
        });

        let bands: Vec<DrawnBand> = order
            .iter()
            .map(|&index| DrawnBand::new(index, &params.bands[index], &scale))
            .collect();
        let painter = &ui.painter_at(scale.area);
        draw::background(painter, &scale);
        draw::spectra(painter, &scale, spectra);
        draw::bands(painter, &scale, &bands, &self.selected, hovered);
        if let Some(area) = selection_box {
            draw::selection_box(painter, area);
        }
        if let Some(index) = self.dragged().or(hovered) {
            draw::values(painter, &scale, &params.bands[index]);
        }
        if params.bypass.value() {
            draw::bypassed(painter, scale.area);
        }
        if let Some(Listening::Around(center)) = listening {
            draw::octaves(painter, &scale, center, self.listen_octaves);
        }
        if let Some(range) = range {
            draw::range(painter, &scale, range);
        }
        range
    }

    /// The band that the user is dragging.
    fn dragged(&self) -> Option<usize> {
        self.drag.as_ref().map(|drag| drag.main)
    }

    /// The mouse wheel changes the Q of the band under the mouse, or of the
    /// selected bands from anywhere on the graph. With Shift, it changes how much
    /// to listen to.
    fn scroll(
        &mut self,
        ui: &Ui,
        params: &EqParams,
        set: &mut Setter,
        hovered: Option<usize>,
        is_over_background: bool,
        listening: &Option<Listening>,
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
        bands.retain(|band| band.filter_shape().uses_q());
        wheel(ui, set, &each(&bands, |band| &band.q), Quantity::Q);
    }

    /// What is under the mouse while Shift is held.
    fn listening<'a>(
        &self,
        ui: &Ui,
        params: &'a EqParams,
        scale: &Scale,
        hovered: Option<usize>,
    ) -> Option<Listening<'a>> {
        if !shift_held(ui) || Popup::is_any_open(ui.ctx()) {
            return None;
        }
        // A handle that moves in fine steps lags behind the mouse.
        if let Some(index) = self.dragged().or(hovered) {
            return Some(Listening::Band(&params.bands[index]));
        }
        let mouse = ui.input(|input| input.pointer.hover_pos())?;
        if !scale.area.contains(mouse) {
            return None;
        }
        let distance = |band: &BandParams| scale.handle(band).distance(mouse);
        let nearest = params
            .bands
            .iter()
            .filter(|band| band.used.value())
            .min_by(|a, b| distance(a).total_cmp(&distance(b)))
            .filter(|band| distance(band) < LISTEN_DISTANCE);
        Some(match nearest {
            Some(band) => Listening::Band(band),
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
        let mouse = scale.area.clamp(background.interact_pointer_pos()?);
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

        if response.drag_started_by(PointerButton::Primary) {
            self.selected.take_hold(index);
            let bands = self.selected.iter().map(|index| {
                let band = &params.bands[index];
                Dragged {
                    index,
                    start: scale.position(band),
                    moves_gain: band.filter_shape().uses_gain(),
                }
            });
            let drag = Drag {
                main: index,
                bands: bands.collect(),
                distance: Vec2::ZERO,
            };
            drag.for_each_param(params, |param| set.begin(param));
            self.drag = Some(drag);
        }
        if let Some(drag) = self.drag.as_mut().filter(|drag| drag.main == index) {
            if response.drag_delta() != Vec2::ZERO {
                drag.distance += response.drag_delta() * speed(ui);
                drag.apply(params, set, scale);
            }
            if response.drag_stopped() {
                drag.for_each_param(params, |param| set.end(param));
                self.drag = None;
            }
        }

        if response.secondary_clicked() {
            self.selected.take_hold(index);
        }
        response.context_menu(|ui| self.selected.menu(ui, params, set));
    }
}

impl Drag {
    fn apply(&self, params: &EqParams, set: &mut Setter, scale: &Scale) {
        for dragged in &self.bands {
            let band = &params.bands[dragged.index];
            let position = dragged.start + self.distance;
            let frequency = scale.frequency(position.x);
            set.change(
                &band.frequency,
                frequency.clamp(MIN_FREQUENCY, MAX_FREQUENCY),
            );
            if dragged.moves_gain {
                set.change(
                    &band.gain,
                    scale.gain_db(position.y).clamp(-MAX_GAIN, MAX_GAIN),
                );
            }
        }
    }

    fn for_each_param(&self, params: &EqParams, mut action: impl FnMut(&FloatParam)) {
        for dragged in &self.bands {
            let band = &params.bands[dragged.index];
            action(&band.frequency);
            if dragged.moves_gain {
                action(&band.gain);
            }
        }
    }
}

/// The band that the user gets by adding one at `position`.
fn new_band(defaults: &BandParams, scale: &Scale, position: Pos2) -> BandCopy {
    let frequency = scale
        .frequency(position.x)
        .clamp(MIN_FREQUENCY, MAX_FREQUENCY);
    // Near the ends, a cut is usually what people want.
    let shape = match frequency {
        ..=30.0 => ShapeChoice::LowCut,
        12_000.0.. => ShapeChoice::HighCut,
        _ => ShapeChoice::Bell,
    };
    let gain = if shape == ShapeChoice::Bell {
        scale.gain_db(position.y).clamp(-MAX_GAIN, MAX_GAIN)
    } else {
        0.0
    };
    BandCopy::new(defaults, shape, frequency, gain)
}
