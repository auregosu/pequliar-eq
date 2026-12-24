// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! The menu for what dynamic bands react to: which sound, and which frequencies
//! of it.

use egui::{
    Button, Popup, PopupCloseBehavior, Rect, RichText, Shape, Stroke, Ui,
    containers::menu::SubMenuButton, vec2,
};

use super::{
    dynamics_panel::small_button,
    edit::Setter,
    theme,
    tracks::{auxiliary_input, cut},
};
use crate::{
    params::{BandParams, DetectorRange, MAX_FREQUENCY, MIN_FREQUENCY, Sound},
    reaper::Routing,
    shared::Shared,
};

/// Longer names of tracks are cut off after this many letters.
pub const NAME_LENGTH: usize = 24;

/// `ask_for_routing` updates [`Shared::routing`] a moment later.
pub fn detector_button(
    ui: &mut Ui,
    set: &mut Setter,
    bands: &[&BandParams],
    shared: &Shared,
    ask_for_routing: &dyn Fn(),
) {
    let is_default = bands.iter().all(|band| {
        let dynamics = &band.dynamics;
        dynamics.sound.value() == Sound::Track
            && dynamics.detector_range.value() == DetectorRange::Band
    });
    let missing = {
        let routing = shared.routing();
        let mut sounds = bands.iter().map(|band| band.dynamics.sound.value());
        sounds.find(|sound| is_missing(*sound, routing.as_ref()))
    };
    // The spaces are for the arrow.
    let response = small_button(ui, "Detector    ", !is_default, missing.is_some());
    let arrow = Rect::from_center_size(
        response.rect.right_center() - vec2(10.0, 0.0),
        vec2(7.0, 5.0),
    );
    let color = ui.style().interact(&response).fg_stroke.color;
    let corners = vec![arrow.left_top(), arrow.right_top(), arrow.center_bottom()];
    ui.painter()
        .add(Shape::convex_polygon(corners, color, Stroke::NONE));
    if response.clicked() {
        ask_for_routing();
    }
    Popup::menu(&response)
        // There are two choices to make.
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| menu(ui, set, bands, shared.routing().as_ref()));
    response.on_hover_text(match missing {
        Some(sound) => format!(
            "This band reacts to {}, which the track doesn't have now",
            channels(sound)
        ),
        None => "What the band reacts to".to_owned(),
    });
}

fn menu(ui: &mut Ui, set: &mut Setter, bands: &[&BandParams], routing: Option<&Routing>) {
    let first = bands[0].dynamics.sound.value();
    let is_same = bands
        .iter()
        .all(|band| band.dynamics.sound.value() == first);
    let current = is_same.then_some(first);
    let mut choose = |sound: Sound| {
        for band in bands {
            set.set(&band.dynamics.sound, sound);
        }
    };

    title(ui, "Sound");
    let track = ui.selectable_label(current == Some(Sound::Track), "This track");
    if track.clicked() {
        choose(Sound::Track);
    }
    let offered: Vec<Sound> = Sound::AUXILIARY
        .into_iter()
        .filter(|sound| is_offered(*sound, routing) || current == Some(*sound))
        .collect();
    if offered.is_empty() {
        ui.add_enabled(false, Button::new("Auxiliary"))
            .on_disabled_hover_text(
                "Side chain: the band can also react to another track. Give this track at least \
                 four channels, and send the other one to channels 3/4.",
            );
    } else {
        let used = current.filter(|sound| *sound != Sound::Track);
        let text = match used {
            Some(sound) => format!("Auxiliary {}", short(sound)),
            None => "Auxiliary".to_owned(),
        };
        let button = Button::new(text)
            .selected(used.is_some())
            .right_text(SubMenuButton::arrow_atom(None));
        let (response, _) = SubMenuButton::from_button(button).ui(ui, |ui| {
            for sound in offered {
                let mut text = RichText::new(name(sound, routing));
                if is_missing(sound, routing) {
                    text = text.color(theme::WARNING);
                }
                if ui.selectable_label(current == Some(sound), text).clicked() {
                    choose(sound);
                }
            }
        });
        response.on_hover_text("Side chain: react to another track");
    }

    ui.separator();
    title(ui, "Frequencies");
    for (range, name, hint) in [
        (
            DetectorRange::Band,
            "Band range",
            "React to the frequencies that the band changes",
        ),
        (
            DetectorRange::Custom,
            "Custom range",
            "React to other frequencies. Drag the two lines on the graph.",
        ),
        (
            DetectorRange::Full,
            "Full range",
            "React to the whole sound as it is, without any filter",
        ),
    ] {
        let is_current = |band: &&BandParams| band.dynamics.detector_range.value() == range;
        let choice = ui.selectable_label(bands.iter().all(is_current), name);
        if choice.on_hover_text(hint).clicked() {
            for band in bands {
                use_range(band, range, set);
            }
        }
    }
}

fn use_range(band: &BandParams, range: DetectorRange, set: &mut Setter) {
    let dynamics = &band.dynamics;
    let is_from_band = dynamics.detector_range.value() == DetectorRange::Band;
    if range == DetectorRange::Custom && is_from_band {
        // Start with what it reacted to until now.
        let range = band.target().range();
        let limit = |end: f64| (end as f32).clamp(MIN_FREQUENCY, MAX_FREQUENCY);
        set.set(&dynamics.trigger_low, limit(range.low));
        set.set(&dynamics.trigger_high, limit(range.high));
    }
    set.set(&dynamics.detector_range, range);
}

fn title(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(11.0).color(theme::DIM));
}

/// Whether the band waits for channels that the track doesn't have. Only REAPER
/// tells.
fn is_missing(sound: Sound, routing: Option<&Routing>) -> bool {
    sound != Sound::Track && routing.is_some_and(|routing| !routing.has(&sound.channels()))
}

/// Other DAWs than REAPER have no numbers for the channels, so there the user can
/// only choose between the inputs.
fn is_offered(sound: Sound, routing: Option<&Routing>) -> bool {
    match routing {
        Some(routing) => routing.has(&sound.channels()),
        None => !sound.is_single(),
    }
}

/// Such as "3" and "3+4".
fn short(sound: Sound) -> String {
    let channels = sound.channels();
    if sound.is_single() {
        channels.start().to_string()
    } else {
        format!("{}+{}", channels.start(), channels.end())
    }
}

fn channels(sound: Sound) -> String {
    let word = if sound.is_single() {
        "channel"
    } else {
        "channels"
    };
    format!("{word} {}", short(sound))
}

/// The channels, and the tracks that send to them.
pub fn name(sound: Sound, routing: Option<&Routing>) -> String {
    let Some(routing) = routing else {
        return auxiliary_input(sound);
    };
    let sources = routing.sources(&sound.channels()).join(", ");
    if sources.is_empty() {
        return short(sound);
    }
    format!("{}  {}", short(sound), cut(&sources, NAME_LENGTH))
}
