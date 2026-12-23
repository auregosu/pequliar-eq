// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! The plugin window.

use std::sync::{Arc, MutexGuard};

use egui::{Align, Event, Key, Layout, Rect, Ui, UiBuilder, ViewportCommand, pos2, vec2};
use keyboard_types::NamedKey;
use nice_plug::{
    context::gui::GuiContext,
    editor::{ResizeHint, dpi::LogicalSize},
};
use nice_plug_egui::{
    EguiEditor, EguiEditorState, EguiNiceSettings, Frame, KeyCapture, NiceEguiApp, RepaintNotifier,
    baseview::HandlerError, create_egui_editor, resizable_window::ResizableWindow,
};

mod band_panel;
mod controls;
mod copies;
mod draw;
mod edit;
mod footer;
mod graph;
mod header;
mod keyboard;
mod meter;
mod scale;
mod selection;
mod spectrum;
mod state;
mod theme;

use crate::{params::EqParams, shared::Shared};
use edit::Editing;
use graph::{Graph, Spectra};
use keyboard::{Keyboard, ctrl_held};
use meter::Meter;
use scale::Scale;
use spectrum::{Compared, Spectrum};
use state::AnalyzerSettings;
pub use state::UiState;

const DEFAULT_SIZE: [f32; 2] = [960.0, 600.0];
const MIN_SIZE: [f32; 2] = [760.0, 440.0];

/// The usual ones, for the graph.
const SAMPLE_RATES: [f32; 4] = [44_100.0, 48_000.0, 96_000.0, 192_000.0];

const HEADER_HEIGHT: f32 = 40.0;
const BAND_PANEL_HEIGHT: f32 = 104.0;
const FOOTER_HEIGHT: f32 = 38.0;

pub type EqEditor = EguiEditor<App>;

pub fn create(params: Arc<EqParams>, shared: Arc<Shared>) -> Option<EqEditor> {
    let [width, height] = DEFAULT_SIZE;
    let [min_width, min_height] = MIN_SIZE;
    create_egui_editor(
        EguiEditorState::from_size(LogicalSize::new(width, height), 1.0),
        RepaintNotifier::new(),
        EguiNiceSettings::new()
            .with_tile("Pequliar EQ")
            .with_resize_hint(
                ResizeHint::RESIZABLE
                    .with_min_logical_size(LogicalSize::new(min_width, min_height)),
            ),
        App::new(params, shared),
    )
}

pub struct App {
    params: Arc<EqParams>,
    shared: Arc<Shared>,
    editing: Editing,
    /// Only there while the window is open.
    host: Option<GuiContext>,
    keyboard: Keyboard,
    /// The window still has to get the size that the project remembers.
    restore_size: bool,

    graph: Graph,
    spectra: [Spectrum; 2],
    freeze: bool,
    meter: Meter,
}

impl App {
    fn new(params: Arc<EqParams>, shared: Arc<Shared>) -> Self {
        Self {
            editing: Editing::new(&params),
            params,
            shared,
            host: None,
            keyboard: Keyboard::default(),
            restore_size: false,
            graph: Graph::default(),
            spectra: Default::default(),
            freeze: false,
            meter: Meter::new(meter::Mode::Peak),
        }
    }

    fn delete_selected(&mut self, host: &GuiContext) {
        let set = &mut self.editing.setter(host);
        self.graph.selected.delete(&self.params, set);
    }

    fn shortcuts(&mut self, ui: &Ui, host: &GuiContext) {
        let (delete, copy, paste) = ui.input(|input| {
            // Holding a key down repeats it, which shouldn't paste many times.
            let pressed_with_ctrl = |wanted: Key| {
                input.events.iter().any(|event| {
                    matches!(event, Event::Key { key, pressed: true, repeat: false, modifiers, .. }
                        if *key == wanted && modifiers.ctrl)
                })
            };
            (
                input.key_pressed(Key::Delete),
                pressed_with_ctrl(Key::C),
                pressed_with_ctrl(Key::V),
            )
        });
        if delete {
            self.delete_selected(host);
        }
        if copy {
            self.graph.selected.copy(&self.params);
        }
        if paste {
            let set = &mut self.editing.setter(host);
            self.graph.selected.paste(&self.params, set);
        }
    }

    fn contents(&mut self, ui: &mut Ui, state: &mut UiState, host: &GuiContext) {
        let full = ui.max_rect();
        let inner = full.shrink2(vec2(10.0, 0.0));
        let strip = |top: f32, height: f32| {
            Rect::from_min_size(pos2(inner.left(), top), vec2(inner.width(), height))
        };
        let footer_top = full.bottom() - FOOTER_HEIGHT;
        let panel_top = footer_top - BAND_PANEL_HEIGHT;
        let graph_top = full.top() + HEADER_HEIGHT;

        let middle = strip(graph_top, panel_top - graph_top - 6.0);
        let (graph_area, meter_area) = middle.split_left_right_at_x(middle.right() - meter::WIDTH);

        inside(ui, strip(full.top(), HEADER_HEIGHT), |ui| {
            self.header(ui, state, host)
        });

        if !self.freeze {
            self.update_spectra(ui, &state.analyzer);
        }
        let graph_rate = state.analyzer.graph_rate(self.shared.project_rate());
        let scale = Scale {
            area: graph_area,
            gain_range: state.gain_range,
            // Bands always go up to 20 kHz, so the graph has to show that.
            highest: graph_rate.max(SAMPLE_RATES[0]) / 2.0,
            sample_rate: f64::from(self.shared.sample_rate()),
        };
        let shown = state.analyzer.shown().map(|shown| *shown);
        let spectra = Spectra {
            settings: &state.analyzer,
            spectra: &self.spectra,
            shown,
        };
        let set = &mut self.editing.setter(host);
        let listen = self.graph.show(ui, &self.params, set, scale, &spectra);
        self.shared.listen.set(listen);
        self.meter
            .show(ui, meter_area, &mut state.meter, &self.shared);

        let panel = strip(panel_top, BAND_PANEL_HEIGHT);
        ui.painter().rect_filled(panel, 6.0, theme::PANEL);
        inside(ui, panel.shrink2(vec2(14.0, 0.0)), |ui| {
            self.band_panel(ui, host)
        });
        inside(ui, strip(footer_top, FOOTER_HEIGHT), |ui| {
            self.footer(ui, state, host)
        });
    }

    fn update_spectra(&mut self, ui: &Ui, settings: &AnalyzerSettings) {
        let seconds = ui.input(|input| input.stable_dt).min(0.1);
        let (input, output) = (&self.shared.input, &self.shared.output);
        let sounds = match settings.source.compared() {
            Compared::BeforeAndAfter(parts) => [(input, parts), (output, parts)],
            Compared::Two(first, second) => [(output, first), (output, second)],
        };
        for (spectrum, (tap, parts)) in self.spectra.iter_mut().zip(sounds) {
            spectrum.update(tap, parts, settings, seconds);
        }
    }
}

impl NiceEguiApp for App {
    fn build(
        &mut self,
        egui_ctx: egui::Context,
        host: GuiContext,
        _frame: &mut Frame,
    ) -> Result<(), HandlerError> {
        theme::apply(&egui_ctx);
        self.host = Some(host);
        self.keyboard = Keyboard::connect();
        self.restore_size = true;
        // The project may have been loaded or automated since last time.
        self.editing.forget_history();
        Ok(())
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut Frame) {
        let Some(host) = self.host.clone() else {
            return;
        };
        self.keyboard.update(ui);
        let params = self.params.clone();
        let mut state = lock(&params);

        if std::mem::take(&mut self.restore_size) && state.size != DEFAULT_SIZE {
            ui.send_viewport_cmd(ViewportCommand::InnerSize(state.size.into()));
        }

        // Leave the keyboard to the DAW, so that the space bar still plays,
        // except while typing a number.
        frame.set_key_capture(if ui.text_edit_focused() {
            KeyCapture::CaptureAll
        } else {
            let mut keys = Vec::new();
            if !self.graph.selected.is_empty() {
                keys.push(NamedKey::Delete.into());
            }
            if ctrl_held(ui) {
                keys.extend(["c", "v"].map(|key| keyboard_types::Key::Character(key.into())));
            }
            KeyCapture::CaptureKeys(keys)
        });
        if !ui.text_edit_focused() {
            self.shortcuts(ui, &host);
        }

        ResizableWindow::new("window")
            .min_size(MIN_SIZE.into())
            .show(ui, |ui| self.contents(ui, &mut state, &host));

        self.editing.finish_frame(ui);
        // The spectrum moves all the time.
        ui.request_repaint();
    }

    fn resized(&mut self, size: nice_plug_egui::baseview::WindowSize) {
        // Before the first frame, this is only the default size.
        if !self.restore_size {
            let size = size.logical;
            lock(&self.params).size = [size.width as f32, size.height as f32];
        }
    }

    /// nice-plug-egui 0.6 doesn't call this yet. That is harmless, because a
    /// request to listen also ends by itself.
    fn editor_closed(&mut self) {
        self.host = None;
        self.keyboard = Keyboard::default();
        self.shared.listen.set(None);
    }
}

fn lock(params: &EqParams) -> MutexGuard<'_, UiState> {
    // Nothing here can be left half-changed, so a panic elsewhere is harmless.
    params.ui.lock().unwrap_or_else(|error| error.into_inner())
}

/// Lays out a strip of the window from left to right.
fn inside(ui: &mut Ui, area: Rect, contents: impl FnOnce(&mut Ui)) {
    let layout = Layout::left_to_right(Align::Center);
    ui.scope_builder(UiBuilder::new().max_rect(area).layout(layout), contents);
}
