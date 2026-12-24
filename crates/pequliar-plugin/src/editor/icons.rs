// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! The icons, and how they get into buttons and menus.

use egui::{
    Atoms, Color32, ComboBox, Context, Image, Painter, Pos2, Rect, Response, Sense, Ui, Vec2,
    WidgetText,
};

use super::{assets, skin::colors};
use crate::choices::{CurveChoice, Phase, PlacementChoice, ShapeChoice, SlopeChoice};

/// Lists the icons together with their files in `assets/icons`.
macro_rules! icons {
    ($($icon:ident: $file:literal,)+) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Icon {
            $($icon,)+
        }

        impl Icon {
            #[cfg(test)]
            const ALL: &[Self] = &[$(Self::$icon,)+];

            fn file(self) -> &'static str {
                match self {
                    $(Self::$icon => concat!("icons/", $file),)+
                }
            }
        }
    };
}

icons! {
    // What a button does.
    Undo: "undo",
    Redo: "redo",
    Copy: "copy",
    Paste: "paste",
    Duplicate: "duplicate",
    Bin: "bin",
    Close: "close",
    Power: "power",
    Previous: "previous",
    Next: "next",
    Up: "up",
    Down: "down",
    Settings: "settings",
    Freeze: "freeze",
    Listen: "listen",
    Invert: "invert",
    ZeroGain: "zero-gain",
    AutoGain: "auto-gain",
    External: "external",
    // What something is about.
    Spectrum: "spectrum",
    Range: "range",
    Phase: "phase",
    Output: "output",
    Slope: "slope",
    Dynamic: "dynamic",
    UpToDate: "up-to-date",
    Update: "update",
    // The choices of the parameters.
    ZeroLatency: "zero-latency",
    LinearPhase: "linear-phase",
    Bell: "bell",
    LowShelf: "low-shelf",
    LowCut: "low-cut",
    HighShelf: "high-shelf",
    HighCut: "high-cut",
    Notch: "notch",
    BandPass: "band-pass",
    TiltShelf: "tilt-shelf",
    FlatTilt: "flat-tilt",
    AllPass: "all-pass",
    Stereo: "stereo",
    Left: "left",
    Right: "right",
    Mid: "mid",
    Side: "side",
    Linear: "linear",
    Smooth: "smooth",
}

/// How large an icon is beside text.
const SMALL: f32 = 14.0;
/// How large it is alone.
const LARGE: f32 = 16.0;
/// How large the button around it is.
const BUTTON: Vec2 = Vec2::splat(22.0);

impl Icon {
    /// For a button or a menu. `None` if the file is missing, which can only happen
    /// while someone works on the pictures.
    fn image(self, context: &Context, color: Color32) -> Option<Image<'static>> {
        assets::colored(context, self.file(), Vec2::splat(SMALL), color)
    }

    /// With text to its right.
    pub fn with<'a>(
        self,
        context: &Context,
        text: impl Into<WidgetText>,
        color: Color32,
    ) -> Atoms<'a> {
        beside(context, Some(self), text, color)
    }

    pub fn paint(self, painter: &Painter, center: Pos2, size: f32, color: Color32) {
        let area = Rect::from_center_size(center, Vec2::splat(size));
        assets::paint_colored(painter, self.file(), area, color);
    }
}

/// Text with an icon to its left. Both can be missing.
pub fn beside<'a>(
    context: &Context,
    icon: Option<Icon>,
    text: impl Into<WidgetText>,
    color: Color32,
) -> Atoms<'a> {
    let mut atoms = Atoms::default();
    if let Some(image) = icon.and_then(|icon| icon.image(context, color)) {
        atoms.push_right(image);
    }
    let text = text.into();
    if !text.is_empty() {
        atoms.push_right(text.color(color));
    }
    atoms
}

/// Choices of a parameter that can have an icon.
pub trait HasIcon {
    fn icon(&self) -> Option<Icon>;
}

impl HasIcon for ShapeChoice {
    fn icon(&self) -> Option<Icon> {
        Some(match self {
            Self::Bell => Icon::Bell,
            Self::LowShelf => Icon::LowShelf,
            Self::LowCut => Icon::LowCut,
            Self::HighShelf => Icon::HighShelf,
            Self::HighCut => Icon::HighCut,
            Self::Notch => Icon::Notch,
            Self::BandPass => Icon::BandPass,
            Self::TiltShelf => Icon::TiltShelf,
            Self::FlatTilt => Icon::FlatTilt,
            Self::AllPass => Icon::AllPass,
        })
    }
}

impl HasIcon for SlopeChoice {
    /// Pictures of the slopes would all look alike.
    fn icon(&self) -> Option<Icon> {
        None
    }
}

impl HasIcon for PlacementChoice {
    fn icon(&self) -> Option<Icon> {
        Some(match self {
            Self::Stereo => Icon::Stereo,
            Self::Left => Icon::Left,
            Self::Right => Icon::Right,
            Self::Mid => Icon::Mid,
            Self::Side => Icon::Side,
        })
    }
}

impl HasIcon for CurveChoice {
    fn icon(&self) -> Option<Icon> {
        Some(match self {
            Self::Linear => Icon::Linear,
            Self::Smooth => Icon::Smooth,
        })
    }
}

impl HasIcon for Phase {
    fn icon(&self) -> Option<Icon> {
        Some(match self {
            Self::ZeroLatency => Icon::ZeroLatency,
            Self::Linear => Icon::LinearPhase,
        })
    }
}

/// A button without text. The hint says what it does.
pub fn icon_button(ui: &mut Ui, icon: Icon, hint: impl Into<WidgetText>) -> Response {
    colored_button(ui, icon, colors().text, hint)
}

/// The same with an icon in another color, for one that also shows a state.
pub fn colored_button(
    ui: &mut Ui,
    icon: Icon,
    color: Color32,
    hint: impl Into<WidgetText>,
) -> Response {
    button(ui, icon, color, Color32::TRANSPARENT, hint)
}

/// The same for one that stays pressed while something is on.
pub fn icon_switch(
    ui: &mut Ui,
    is_on: &mut bool,
    icon: Icon,
    hint: impl Into<WidgetText>,
) -> Response {
    let (color, fill) = if *is_on {
        (colors().accent, ui.visuals().selection.bg_fill)
    } else {
        (colors().text, Color32::TRANSPARENT)
    };
    let response = button(ui, icon, color, fill, hint);
    if response.clicked() {
        *is_on = !*is_on;
    }
    response
}

/// `fill` is the background while the mouse is somewhere else.
fn button(
    ui: &mut Ui,
    icon: Icon,
    color: Color32,
    fill: Color32,
    hint: impl Into<WidgetText>,
) -> Response {
    let (area, response) = ui.allocate_exact_size(BUTTON, Sense::click());
    let widgets = &ui.visuals().widgets;
    let fill = if response.is_pointer_button_down_on() {
        widgets.active.weak_bg_fill
    } else if response.hovered() {
        widgets.hovered.weak_bg_fill
    } else {
        fill
    };
    let corners = widgets.inactive.corner_radius;
    ui.painter().rect_filled(area, corners, fill);
    icon.paint(ui.painter(), area.center(), LARGE, color);
    response.on_hover_text(hint)
}

/// An icon in place of a name, for what is to its right.
pub fn label(ui: &mut Ui, icon: Icon, hint: impl Into<WidgetText>) {
    let (area, response) = ui.allocate_exact_size(Vec2::splat(LARGE), Sense::hover());
    icon.paint(ui.painter(), area.center(), LARGE, colors().text_dim);
    response.on_hover_text(hint);
}

/// The arrow of something that opens a menu.
pub fn arrow(painter: &Painter, center: Pos2, color: Color32) {
    Icon::Down.paint(painter, center, 12.0, color);
}

/// A menu that shows the current choice.
pub fn dropdown<'a>(id: &str, width: f32) -> ComboBox<'a> {
    ComboBox::from_id_salt(id)
        .width(width)
        .icon(|ui, area, visuals, _| arrow(ui.painter(), area.center(), visuals.text_color()))
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn icons_and_files_belong_together() {
        let icons: HashSet<_> = Icon::ALL.iter().map(|icon| icon.file()).collect();
        let files = assets::FILES.iter().map(|(name, _)| *name);
        let files: HashSet<_> = files.filter(|name| name.starts_with("icons/")).collect();
        assert_eq!(icons, files);
    }
}
