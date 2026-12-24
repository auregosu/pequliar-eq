// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! The plugin window.

use std::sync::Arc;

use egui::{Align, Event, Key, Layout, Rect, Ui, UiBuilder, ViewportCommand, vec2};
use keyboard_types::NamedKey;
use nice_plug::{
    context::gui::GuiContext,
    editor::{ResizeHint, dpi::LogicalSize},
    prelude::TrackInfo,
};
use nice_plug_egui::{
    EguiEditor, EguiEditorState, EguiNiceSettings, Frame, KeyCapture, NiceEguiApp, RepaintNotifier,
    baseview::HandlerError, create_egui_editor, resizable_window::ResizableWindow,
};

mod about;
mod assets;
mod band_panel;
mod colors;
mod controls;
mod copies;
mod detector;
mod drag;
mod draw;
mod dynamics_panel;
mod edit;
mod fade;
mod footer;
mod graph;
mod header;
mod icons;
mod keyboard;
mod meter;
mod output;
mod scale;
mod selection;
mod settings;
mod skin;
mod source_menu;
mod spectrum;
mod state;
mod theme;
mod thresholds;
mod tracks;

use crate::{
    choices::Sound,
    params::EqParams,
    shared::{Shared, lock},
};
use edit::Editing;
use fade::Fades;
use graph::{Graph, Live};
use keyboard::{Keyboard, command_held};
use meter::Meter;
use output::OutputMenu;
use scale::Scale;
use spectrum::{Compared, Source, Spectrum};
use state::AnalyzerSettings;
pub use state::UiState;

const DEFAULT_SIZE: [f32; 2] = [1120.0, 720.0];
/// The default size in version 0.1.0. Projects save the size, even if nobody
/// chose it, so this one now stands for the default.
const OLD_DEFAULT_SIZE: [f32; 2] = [960.0, 600.0];
/// Just wide enough for the buttons at the top.
const MIN_SIZE: [f32; 2] = [910.0, 440.0];

/// The usual ones, for the graph.
const SAMPLE_RATES: [f32; 4] = [44_100.0, 48_000.0, 96_000.0, 192_000.0];

const HEADER_HEIGHT: f32 = 40.0;
const FOOTER_HEIGHT: f32 = 38.0;

pub type EqEditor = EguiEditor<App>;

/// What the window can only ask others to do. They answer a moment later.
pub struct Errands {
    /// Makes the main thread update [`Shared::routing`].
    pub ask_for_routing: Box<dyn Fn() + Send>,
    /// Calls [`crate::updates::look`] on a thread that has time.
    pub look_for_update: Box<dyn Fn() + Send>,
}

pub fn create(params: Arc<EqParams>, shared: Arc<Shared>, errands: Errands) -> Option<EqEditor> {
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
        App::new(params, shared, errands),
    )
}

pub struct App {
    params: Arc<EqParams>,
    shared: Arc<Shared>,
    errands: Errands,
    editing: Editing,
    /// Only there while the window is open.
    host: Option<GuiContext>,
    keyboard: Keyboard,
    /// The window still has to get the size that the project remembers.
    restore_size: bool,

    graph: Graph,
    spectra: [Spectrum; 2],
    /// What the spectra show.
    source: Source,
    freeze: bool,
    meter: Meter,
    output: OutputMenu,
    /// The sound of another track that the graph shows, and how much of it had been
    /// played when that started.
    auxiliary: Option<(Sound, usize)>,
    /// The name of the plugin's own track, or nothing if the DAW doesn't tell.
    track_name: String,
    /// The main band while the panel shows its dynamics.
    shown_dynamics: Option<usize>,
    fades: Fades,
}

impl App {
    fn new(params: Arc<EqParams>, shared: Arc<Shared>, errands: Errands) -> Self {
        Self {
            editing: Editing::new(&params),
            params,
            shared,
            errands,
            host: None,
            keyboard: Keyboard::default(),
            restore_size: false,
            graph: Graph::default(),
            spectra: Default::default(),
            source: Source::default(),
            freeze: false,
            meter: Meter::new(meter::Mode::Peak),
            output: OutputMenu::default(),
            auxiliary: None,
            track_name: String::new(),
            shown_dynamics: None,
            fades: Fades::default(),
        }
    }

    fn shortcuts(&mut self, ui: &Ui, host: &GuiContext) {
        let (delete, copy, paste, undo, redo) = ui.input(|input| {
            // Holding a key down repeats it, which shouldn't paste many times.
            let pressed_with_command = |wanted: Key| {
                input.events.iter().find_map(|event| match event {
                    Event::Key {
                        key,
                        pressed: true,
                        repeat: false,
                        modifiers,
                        ..
                    } if *key == wanted && modifiers.command => Some(*modifiers),
                    _ => None,
                })
            };
            // A drag that is still going on would change everything again.
            let can_undo = !input.pointer.any_down();
            let undo = pressed_with_command(Key::Z).filter(|_| can_undo);
            // On Windows, egui-baseview 0.9 doesn't recognize letters with Shift.
            let redo = pressed_with_command(Key::Y).filter(|_| can_undo);
            (
                // The delete key of a Mac is what others call backspace.
                input.key_pressed(Key::Delete)
                    || cfg!(target_os = "macos") && input.key_pressed(Key::Backspace),
                pressed_with_command(Key::C).is_some(),
                pressed_with_command(Key::V).is_some(),
                undo.is_some_and(|modifiers| !modifiers.shift),
                redo.is_some() || undo.is_some_and(|modifiers| modifiers.shift),
            )
        });
        if delete {
            let set = &mut self.editing.setter(host);
            self.graph.selected.delete(&self.params, set);
        }
        if copy {
            self.graph.selected.copy(&self.params);
        }
        if paste {
            let set = &mut self.editing.setter(host);
            self.graph.selected.paste(&self.params, set);
        }
        if undo {
            self.editing.undo(host);
        }
        if redo {
            self.editing.redo(host);
        }
    }

    fn contents(&mut self, ui: &mut Ui, state: &mut UiState, host: &GuiContext) {
        let full = ui.max_rect();
        let (above, footer_area) = full.split_top_bottom_at_y(full.bottom() - FOOTER_HEIGHT);
        let meter_width = if state.show_meter { meter::WIDTH } else { 0.0 };
        let (graph_area, meter_area) = above.split_left_right_at_x(above.right() - meter_width);
        let header_area = graph_area.with_max_y(graph_area.top() + HEADER_HEIGHT);
        let tab_area = meter::tab_area(above);

        let auxiliary = self.params.auxiliary_sounds();
        if !self.freeze {
            self.source = state.analyzer.source(&auxiliary);
            self.update_spectra(ui, &state.analyzer);
        }
        let source = self.source;
        let graph_rate = state.analyzer.graph_rate(self.shared.project_rate());
        let is_dynamic = self.shows_dynamics(ui);
        let panel_area = band_panel::area(graph_area, is_dynamic);
        let covered = band_panel::covered(graph_area, is_dynamic);
        let scale = Scale {
            area: graph_area,
            // The band panel leaves the whole range up and down in sight,
            // together with handles at its lower end.
            top: header_area.bottom(),
            middle: (header_area.bottom() + panel_area.top() - 12.0) / 2.0,
            gain_range: state.gain_range,
            strength: self.params.scale_factor(),
            // Bands always go up to 20 kHz, so the graph has to show that.
            highest: graph_rate.max(SAMPLE_RATES[0]) / 2.0,
            sample_rate: f64::from(self.shared.sample_rate()),
        };
        let shown = state.analyzer.shown(source).map(|shown| *shown);
        let live = Live {
            settings: &state.analyzer,
            spectra: &self.spectra,
            shown,
            meter_tab: tab_area,
            shows_phase: state.show_phase,
            shifts: std::array::from_fn(|band| self.shared.activity[band].shift()),
        };
        let set = &mut self.editing.setter(host);
        let listen = self
            .graph
            .show(ui, &self.params, set, scale, covered, &live);
        self.shared.listen.set(listen);

        // These buttons lie on top of the graph.
        inside(ui, header_area, |ui| self.header(ui, state, host));
        let levels = self.meter.update(ui, state.meter, &self.shared);
        if state.show_meter {
            let mode = &mut state.meter;
            self.meter.show(ui, meter_area, mode, &levels, &self.shared);
        }
        if !skin::footer(ui.painter(), footer_area) {
            let color = skin::colors().panel;
            ui.painter().rect_filled(footer_area, 0.0, color);
        }
        meter::tab(ui, tab_area, &mut state.show_meter);

        let free = graph_area.with_min_y(scale.top);
        // By now, the user may have selected another band. The panel for the old one
        // would flash.
        let is_dynamic = self.shows_dynamics(ui);
        self.band_panel(ui, free, is_dynamic, host);
        inside(ui, footer_area, |ui| {
            self.footer(ui, state, (source, &auxiliary), host);
        });
    }

    fn update_spectra(&mut self, ui: &Ui, settings: &AnalyzerSettings) {
        let source = self.source;
        let seconds = ui.input(|input| input.stable_dt).min(0.1);
        let (input, output) = (&self.shared.input, &self.shared.output);
        let auxiliary = &self.shared.auxiliary;

        let sound = match source {
            Source::Tracks(sound) => Some(sound),
            _ => None,
        };
        if self.auxiliary.map(|(sound, _)| sound) != sound {
            self.auxiliary = sound.map(|sound| (sound, auxiliary.written()));
            self.shared.show_auxiliary(sound);
        }

        let sounds = match source.compared() {
            Compared::BeforeAndAfter(parts) => [(input, parts), (output, parts)],
            Compared::Two(first, second) => [(output, first), (output, second)],
            Compared::Tracks(parts) => [(auxiliary, parts), (output, parts)],
        };
        for (spectrum, (tap, parts)) in self.spectra.iter_mut().zip(sounds) {
            spectrum.update(tap, (source, parts), settings, seconds);
        }
        // Don't show the sound that was in there before.
        if let Some((_, start)) = self.auxiliary
            && !auxiliary.is_new_since(start)
        {
            self.spectra[0] = Spectrum::default();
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
        theme::prepare(&egui_ctx);
        skin::restore();
        skin::apply(&egui_ctx);
        self.host = Some(host);
        self.keyboard = Keyboard::connect();
        self.restore_size = true;
        // The project may have been loaded or automated since last time.
        self.editing.forget_history();
        // To see if a band reacts to a channel that is gone.
        (self.errands.ask_for_routing)();
        Ok(())
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut Frame) {
        let Some(host) = self.host.clone() else {
            return;
        };
        if skin::apply(ui.ctx()) {
            ui.reset_style();
        }
        self.keyboard.update(ui);
        self.shared.window.beat();
        let params = self.params.clone();
        let mut state = lock(&params.ui);
        self.shared.measure_always(state.needs_whole_track());

        if std::mem::take(&mut self.restore_size) {
            if state.size == OLD_DEFAULT_SIZE {
                state.size = DEFAULT_SIZE;
            }
            // The window may have been allowed to be smaller at that time.
            for (size, least) in state.size.iter_mut().zip(MIN_SIZE) {
                *size = size.max(least);
            }
            if state.size != DEFAULT_SIZE {
                ui.send_viewport_cmd(ViewportCommand::InnerSize(state.size.into()));
            }
        }

        // Leave the keyboard to the DAW, so that the space bar still plays,
        // except while typing a number.
        frame.set_key_capture(if ui.text_edit_focused() {
            KeyCapture::CaptureAll
        } else {
            let mut keys = Vec::new();
            if !self.graph.selected.is_empty() {
                keys.push(NamedKey::Delete.into());
                if cfg!(target_os = "macos") {
                    keys.push(NamedKey::Backspace.into());
                }
            }
            if command_held(ui) {
                // With Shift, the last one can be a capital letter.
                let letters = ["c", "v", "y", "z", "Z"];
                keys.extend(letters.map(|key| keyboard_types::Key::Character(key.into())));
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
        self.fades.finish_frame(ui.ctx());
        // The spectrum moves all the time.
        ui.request_repaint();
    }

    fn resized(&mut self, size: nice_plug_egui::baseview::WindowSize) {
        // Before the first frame, this is only the default size.
        if !self.restore_size {
            let size = size.logical;
            lock(&self.params.ui).size = [size.width as f32, size.height as f32];
        }
    }

    /// nice-plug-egui 0.6 doesn't call this yet. That is harmless, because a
    /// request to listen also ends by itself.
    fn editor_closed(&mut self) {
        self.host = None;
        self.keyboard = Keyboard::default();
        self.shared.listen.set(None);
    }

    /// The DAW also calls this while the window is closed.
    fn track_info_changed(&mut self, info: TrackInfo) {
        info.name().clone_into(&mut self.track_name);
    }
}

/// Lays out a strip of the window from left to right.
fn inside(ui: &mut Ui, area: Rect, contents: impl FnOnce(&mut Ui)) {
    let area = area.shrink2(vec2(10.0, 0.0));
    let layout = Layout::left_to_right(Align::Center);
    ui.scope_builder(UiBuilder::new().max_rect(area).layout(layout), contents);
}
