// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! The output meter.

use std::time::{Duration, Instant};

use egui::{
    Align2, Button, FontId, Rect, RichText, Sense, Shape, Stroke, Ui, UiBuilder,
    containers::menu::MenuButton, pos2, vec2,
};
use pequliar_dsp::Readings;
use serde::{Deserialize, Serialize};

use super::theme;
use crate::shared::Shared;

pub const WIDTH: f32 = 70.0;
const GAP: f32 = 6.0;
const BAR_WIDTH: f32 = 11.0;
/// The distance between two lines of the scale, in dB.
const SCALE_STEP: i32 = 6;
/// How fast the peak bars fall, in dB per second.
const PEAK_FALL: f32 = 24.0;
/// Numbers that change faster than this can't be read.
const NUMBER_TIME: Duration = Duration::from_millis(200);
/// Anything quieter shows as nothing.
const NOTHING: f32 = -100.0;

/// What the meter measures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Mode {
    #[default]
    Peak,
    Vu,
    Rms,
    Momentary,
    ShortTerm,
    Integrated,
}

impl Mode {
    const ALL: [Self; 6] = [
        Self::Peak,
        Self::Vu,
        Self::Rms,
        Self::Momentary,
        Self::ShortTerm,
        Self::Integrated,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Peak => "Peak",
            Self::Vu => "VU",
            Self::Rms => "RMS",
            Self::Momentary => "LUFS-M",
            Self::ShortTerm => "LUFS-S",
            Self::Integrated => "LUFS-I",
        }
    }

    fn description(self) -> &'static str {
        match self {
            Self::Peak => "Peak (dBFS)",
            Self::Vu => "VU (0 VU = -18 dBFS)",
            Self::Rms => "RMS (300 ms, dBFS)",
            Self::Momentary => "LUFS momentary (400 ms)",
            Self::ShortTerm => "LUFS short-term (3 s)",
            Self::Integrated => "LUFS integrated (since reset)",
        }
    }

    /// The bottom and top of the scale.
    fn scale(self) -> (i32, i32) {
        match self {
            Self::Peak => (-60, 6),
            // The same part of the sound as the others, seen from 0 VU.
            Self::Vu => (-42, 18),
            _ => (-60, 0),
        }
    }

    /// LUFS and VU are units of their own.
    fn unit(self) -> &'static str {
        match self {
            Self::Peak | Self::Rms => " dB",
            _ => "",
        }
    }
}

pub struct Meter {
    /// What the values below belong to.
    mode: Mode,
    bars: [f32; 2],
    /// The highest reading so far. Click the meter to forget it.
    highest: Option<f32>,
    number: f32,
    number_changed: Option<Instant>,
}

impl Meter {
    pub fn new(mode: Mode) -> Self {
        Self {
            mode,
            bars: [NOTHING; 2],
            highest: None,
            number: NOTHING,
            number_changed: None,
        }
    }

    pub fn show(&mut self, ui: &mut Ui, area: Rect, mode: &mut Mode, shared: &Shared) {
        let area = Rect::from_min_max(area.min + vec2(GAP, 0.0), area.max);
        mode_button(ui, area, mode);
        if self.mode != *mode {
            *self = Self::new(*mode);
        }

        let hint = "Click to reset the numbers. This also starts integrated LUFS again.";
        let bars = Rect::from_min_max(area.min + vec2(0.0, 58.0), area.max - vec2(0.0, 6.0));
        let below_button = Rect::from_min_max(area.min + vec2(0.0, 24.0), area.max);
        if ui
            .interact(below_button, ui.scope_id().with("meter"), Sense::click())
            .on_hover_text(hint)
            .clicked()
        {
            self.highest = None;
            self.number_changed = None;
            shared.restart_integrated();
        }

        let seconds = ui.input(|input| input.stable_dt).min(0.1);
        let levels = self.measure(shared.take_peaks(), &shared.readings(), seconds);
        draw_scale(ui, bars, self.mode);
        draw_bars(ui, bars, self.mode, &levels);
        self.draw_numbers(ui, area, levels.iter().copied().fold(NOTHING, f32::max));
    }

    /// The level of each bar.
    fn measure(&mut self, peaks: [f32; 2], readings: &Readings, seconds: f32) -> Vec<f32> {
        let levels: Vec<f32> = match self.mode {
            Mode::Peak => {
                let peaks = peaks.map(|peak| 20.0 * peak.max(1e-6).log10());
                for (bar, peak) in self.bars.iter_mut().zip(peaks) {
                    *bar = peak.max(*bar - PEAK_FALL * seconds).max(NOTHING);
                }
                self.bars.to_vec()
            }
            Mode::Vu => readings.vu.map(|level| level as f32).to_vec(),
            Mode::Rms => readings.rms.map(|level| level as f32).to_vec(),
            Mode::Momentary => vec![readings.momentary as f32],
            Mode::ShortTerm => vec![readings.short_term as f32],
            Mode::Integrated => vec![readings.integrated as f32],
        };
        let loudest = levels.iter().copied().fold(NOTHING, f32::max);
        if loudest > NOTHING {
            self.highest = Some(self.highest.map_or(loudest, |highest| highest.max(loudest)));
        }
        levels
    }

    fn draw_numbers(&mut self, ui: &Ui, area: Rect, level: f32) {
        if self
            .number_changed
            .is_none_or(|changed| changed.elapsed() > NUMBER_TIME)
        {
            self.number = level;
            self.number_changed = Some(Instant::now());
        }

        let highest = self.highest.unwrap_or(NOTHING);
        // The highest peak decides whether the sound clips, so it comes first.
        let (large, small) = match self.mode {
            Mode::Peak => (highest, "max".to_owned()),
            Mode::Integrated => (self.number, String::new()),
            _ => (self.number, format!("max {}", number(highest))),
        };
        let clips = self.mode == Mode::Peak && large > 0.0;
        let center = area.center().x;
        ui.painter().text(
            pos2(center, area.top() + 25.0),
            Align2::CENTER_TOP,
            number(large),
            FontId::proportional(14.0),
            if clips { theme::WARNING } else { theme::TEXT },
        );
        ui.painter().text(
            pos2(center, area.top() + 41.0),
            Align2::CENTER_TOP,
            small,
            FontId::proportional(10.0),
            theme::DIM,
        );
    }
}

fn number(level: f32) -> String {
    if level > NOTHING {
        // Rounding can leave a zero with a minus sign.
        format!("{:.1}", (level * 10.0).round() / 10.0 + 0.0)
    } else {
        "-".to_owned()
    }
}

fn mode_button(ui: &mut Ui, area: Rect, mode: &mut Mode) {
    let place = Rect::from_min_size(area.min, vec2(area.width(), 20.0));
    ui.scope_builder(UiBuilder::new().max_rect(place), |ui| {
        // Leaves enough space for the longest name beside the arrow.
        ui.spacing_mut().button_padding.x = 5.0;
        let name = RichText::new(mode.name()).size(12.0);
        let button = Button::new(name).min_size(place.size());
        let (response, _) = MenuButton::from_button(button).ui(ui, |ui| {
            for choice in Mode::ALL {
                if ui
                    .selectable_label(*mode == choice, choice.description())
                    .clicked()
                {
                    *mode = choice;
                    ui.close();
                }
            }
        });
        // The same arrow as on the other menus that show a choice.
        let arrow = response.rect.right_center() - vec2(8.0, 0.0);
        let corners = [vec2(-4.5, -3.0), vec2(4.5, -3.0), vec2(0.0, 4.0)];
        let corners = corners.map(|corner| arrow + corner).to_vec();
        let shape = Shape::convex_polygon(corners, theme::TEXT, Stroke::NONE);
        ui.painter().add(shape);
    });
}

fn height(area: Rect, mode: Mode, level: f32) -> f32 {
    let (bottom, top) = mode.scale();
    egui::remap_clamp(
        level,
        bottom as f32..=top as f32,
        area.bottom()..=area.top(),
    )
}

fn draw_scale(ui: &Ui, area: Rect, mode: Mode) {
    let (bottom, top) = mode.scale();
    let bars_end = area.left() + 2.0 * BAR_WIDTH + 2.0;
    for level in (bottom..=top).step_by(SCALE_STEP as usize) {
        let y = height(area, mode, level as f32);
        ui.painter()
            .hline(bars_end..=bars_end + 3.0, y, Stroke::new(1.0, theme::DIM));
        ui.painter().text(
            pos2(bars_end + 6.0, y),
            Align2::LEFT_CENTER,
            format!("{level}{}", mode.unit()),
            FontId::proportional(10.0),
            theme::DIM,
        );
    }
}

fn draw_bars(ui: &Ui, area: Rect, mode: Mode, levels: &[f32]) {
    let gaps = (levels.len() - 1) as f32 * 2.0;
    let width = (2.0 * BAR_WIDTH + 2.0 - gaps) / levels.len() as f32;
    for (index, level) in levels.iter().enumerate() {
        let left = area.left() + index as f32 * (width + 2.0);
        let part = |top: f32, bottom: f32, color| {
            let part = Rect::from_min_max(pos2(left, top), pos2(left + width, bottom));
            ui.painter().rect_filled(part, 2.0, color);
        };
        let y = height(area, mode, *level);
        part(area.top(), area.bottom(), theme::GRAPH);
        part(y, area.bottom(), theme::METER);
        if *level > 0.0 {
            part(y, height(area, mode, 0.0), theme::WARNING);
        }
    }
    // The lines go over the bars, so that a level is easy to read.
    let (bottom, top) = mode.scale();
    for level in (bottom..=top).step_by(SCALE_STEP as usize) {
        let color = if level == 0 {
            theme::TEXT
        } else {
            theme::BACKGROUND
        };
        ui.painter().hline(
            area.left()..=area.left() + 2.0 * BAR_WIDTH + 2.0,
            height(area, mode, level as f32),
            Stroke::new(1.0, color.gamma_multiply(0.6)),
        );
    }
}
