// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The plugin window.

use std::sync::Arc;

use egui::{Align, Layout, Rect, Ui, UiBuilder, ViewportCommand, vec2};
use nice_plug::{
    context::gui::GuiContext,
    editor::{ResizeHint, dpi::LogicalSize},
    prelude::{AsyncExecutor, TrackInfo},
};
use nice_plug_egui::{
    EguiEditor, EguiEditorState, EguiNiceSettings, Frame, NiceEguiApp, RepaintNotifier,
    baseview::HandlerError, create_egui_editor, resizable_window::ResizableWindow,
};

use crate::{
    Pequliar, Task,
    params::EqParams,
    shared::{Shared, lock},
};
use analyzer::Analyzer;
use edit::Editing;
use graph::{Axes, Graph, Live};
use keyboard::Keyboard;
use meter::Meter;
use output::OutputMenu;
use widgets::fade::Fades;

pub use state::UiState;

mod about;
mod analyzer;
mod assets;
mod band_panel;
mod edit;
mod footer;
mod graph;
mod header;
mod keyboard;
mod meter;
mod output;
mod settings;
mod shortcuts;
mod skin;
mod state;
mod tracks;
mod widgets;

const DEFAULT_SIZE: [f32; 2] = [1120.0, 720.0];
/// Just wide enough for the buttons at the top.
const MIN_SIZE: [f32; 2] = [910.0, 440.0];

/// The usual ones, for the graph.
const SAMPLE_RATES: [f32; 4] = [44_100.0, 48_000.0, 96_000.0, 192_000.0];

const HEADER_HEIGHT: f32 = 40.0;
const FOOTER_HEIGHT: f32 = 38.0;

pub type EqEditor = EguiEditor<App>;

pub fn create(
    params: Arc<EqParams>,
    shared: Arc<Shared>,
    executor: AsyncExecutor<Pequliar>,
) -> Option<EqEditor> {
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
        App::new(params, shared, executor),
    )
}

pub struct App {
    params: Arc<EqParams>,
    shared: Arc<Shared>,
    /// Lets others do what the window can't do itself.
    executor: AsyncExecutor<Pequliar>,
    editing: Editing,
    /// Only there while the window is open.
    host: Option<GuiContext>,
    keyboard: Keyboard,
    /// The window still has to get the size that the project remembers.
    restore_size: bool,

    graph: Graph,
    analyzer: Analyzer,
    meter: Meter,
    output: OutputMenu,
    /// The name of the plugin's own track, or nothing if the DAW doesn't tell.
    track_name: String,
    /// The main band while the panel shows its dynamics.
    shown_dynamics: Option<usize>,
    fades: Fades,
}

impl App {
    fn new(params: Arc<EqParams>, shared: Arc<Shared>, executor: AsyncExecutor<Pequliar>) -> Self {
        Self {
            editing: Editing::new(&params),
            params,
            shared,
            executor,
            host: None,
            keyboard: Keyboard::default(),
            restore_size: false,
            graph: Graph::default(),
            analyzer: Analyzer::default(),
            meter: Meter::new(meter::Mode::Peak),
            output: OutputMenu::default(),
            track_name: String::new(),
            shown_dynamics: None,
            fades: Fades::default(),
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
        self.analyzer
            .update(ui, &state.analyzer, &auxiliary, &self.shared);
        let graph_rate = state.analyzer.graph_rate(self.shared.project_rate());
        let is_dynamic = self.shows_dynamics(ui);
        let panel_area = band_panel::area(graph_area, is_dynamic);
        let covered = band_panel::covered(graph_area, is_dynamic);
        let axes = Axes {
            area: graph_area,
            // The band panel leaves the whole range up and down in sight,
            // together with handles at its lower end.
            top: header_area.bottom(),
            middle: (header_area.bottom() + panel_area.top() - 12.0) / 2.0,
            gain_range: state.gain_range,
            scale: self.params.scale_factor(),
            // Bands always go up to 20 kHz, so the graph has to show that.
            highest: graph_rate.max(SAMPLE_RATES[0]) / 2.0,
            sample_rate: f64::from(self.shared.sample_rate()),
        };
        let source = self.analyzer.source();
        let shown = state.analyzer.shown(source).map(|shown| *shown);
        let live = Live {
            analyzer: &self.analyzer,
            settings: &state.analyzer,
            shown,
            meter_tab: tab_area,
            shows_phase: state.show_phase,
            dynamic_gains: std::array::from_fn(|band| self.shared.activity[band].gain()),
        };
        let set = &mut self.editing.setter(host);
        let listen = self.graph.show(ui, &self.params, set, axes, covered, &live);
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

        let free = graph_area.with_min_y(axes.top);
        // By now, the user may have selected another band. The panel for the old one
        // would flash.
        let is_dynamic = self.shows_dynamics(ui);
        self.band_panel(ui, free, is_dynamic, host);
        inside(ui, footer_area, |ui| {
            self.footer(ui, state, &auxiliary, host);
        });
    }
}

impl NiceEguiApp for App {
    fn build(
        &mut self,
        egui_ctx: egui::Context,
        host: GuiContext,
        _frame: &mut Frame,
    ) -> Result<(), HandlerError> {
        skin::theme::prepare(&egui_ctx);
        skin::restore();
        skin::apply(&egui_ctx);
        self.host = Some(host);
        self.keyboard = Keyboard::connect();
        self.restore_size = true;
        // The project may have been loaded or automated since last time.
        self.editing.forget_history();
        // To see if a band reacts to a channel that is gone.
        self.executor.execute_gui(Task::AskForRouting);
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
        // The project may have changed this as well.
        self.shared.set_version(state.version());

        if std::mem::take(&mut self.restore_size) && state.size != DEFAULT_SIZE {
            ui.send_viewport_cmd(ViewportCommand::InnerSize(state.size.into()));
        }

        frame.set_key_capture(self.captured_keys(ui));
        self.shortcuts(ui, &mut state, &host);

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
