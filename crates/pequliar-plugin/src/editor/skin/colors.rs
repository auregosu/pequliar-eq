// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The colors of a skin, and how its file `colors.json` says them.

use egui::Color32;
use serde::{Deserialize, Deserializer, de::Error};

/// Makes a list of names with their usual colors, written as `0xRRGGBBAA`. A skin uses
/// the same names, but with `-` instead of `_`, and keeps the usual color of each name
/// that it leaves out.
macro_rules! colors {
    ($($(#[$meaning:meta])* $name:ident: $usual:literal,)*) => {
        #[derive(Debug, Clone, PartialEq, Deserialize)]
        #[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
        pub struct Colors {
            $(
                $(#[$meaning])*
                #[serde(deserialize_with = "color")]
                pub $name: Color32,
            )*
            #[serde(deserialize_with = "some_colors")]
            bands: Vec<Color32>,
        }

        impl Default for Colors {
            fn default() -> Self {
                Self {
                    $($name: from_code($usual),)*
                    bands: BANDS.map(from_code).to_vec(),
                }
            }
        }

        #[cfg(test)]
        const NAMES: &[&str] = &[$(stringify!($name),)* "bands"];
    };
}

colors! {
    text: 0xd8dce4ff,
    /// For what matters less, such as names and units.
    text_dim: 0x8a919eff,
    /// For what is switched on, changed, or under the mouse.
    accent: 0xf4c95dff,
    /// For levels that are too high, and everything else that is wrong.
    warning: 0xe85d5dff,

    /// Behind the meter, and where the graph shows frequencies that can't be heard.
    background: 0x15171cff,
    /// Menus, the panel with the settings of a band, and the lower bar.
    panel: 0x1e2128ff,
    /// Around menus and panels. Also for the empty part of knobs and sliders, and for
    /// what can't be used now.
    border: 0x3a404cff,
    button: 0x2a2e37ff,
    button_hover: 0x363b46ff,
    /// While the mouse button is down.
    button_pressed: 0x424855ff,
    /// While it is switched on.
    button_on: 0xf4c95d47,

    /// The middle of the graph. Also for what is empty or cut out, such as the meter in
    /// silence and the numbers in the handles.
    graph: 0x0f1115ff,
    /// The graph fades to this towards its edges.
    graph_edge: 0x000000ff,
    grid: 0x23272fff,
    /// The line for 0 dB.
    zero_line: 0x3a404cff,
    /// What all bands do together, and the numbers beside it.
    curve: 0xf4c95dff,
    /// The spectrum before the EQ, or the first one of two parts.
    spectrum_before: 0xc97be8ff,
    /// The spectrum after the EQ, or the second one of two parts.
    spectrum_after: 0x4f9da6ff,
    /// The ends of the range that Shift lets the user listen to.
    listen: 0xff3b3bff,
    meter: 0x4f9da6ff,
}

/// The bands take these in turn.
const BANDS: [u32; 8] = [
    0x6fc3dfff, 0xe88d67ff, 0x9bd17aff, 0xc78be0ff, 0xe5c05cff, 0x7d9cf0ff, 0xe87fa6ff, 0x5fc9a8ff,
];

impl Colors {
    pub fn read(file: &[u8]) -> Result<Self, serde_json::Error> {
        serde_json::from_slice(file)
    }

    pub fn band(&self, index: usize) -> Color32 {
        self.bands[index % self.bands.len()]
    }

    pub fn spectra(&self) -> [Color32; 2] {
        [self.spectrum_before, self.spectrum_after]
    }
}

fn from_code(code: u32) -> Color32 {
    let [red, green, blue, alpha] = code.to_be_bytes();
    Color32::from_rgba_unmultiplied(red, green, blue, alpha)
}

/// Reads a color such as `#f4c95dff`. The last two digits say how opaque it is.
fn color<'de, D: Deserializer<'de>>(source: D) -> Result<Color32, D::Error> {
    from_text(&String::deserialize(source)?)
}

fn some_colors<'de, D: Deserializer<'de>>(source: D) -> Result<Vec<Color32>, D::Error> {
    let colors = Vec::<String>::deserialize(source)?;
    if colors.is_empty() {
        return Err(D::Error::custom("the bands need at least one color"));
    }
    colors.iter().map(|text| from_text(text)).collect()
}

fn from_text<E: Error>(text: &str) -> Result<Color32, E> {
    Color32::from_hex(text)
        .map_err(|_| E::custom(format!("`{text}` isn't a color such as `#f4c95dff`")))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use serde_json::Value;

    use super::*;

    #[test]
    fn a_skin_changes_only_the_colors_that_it_names() {
        let file = br##"{ "button-hover": "#ff000080", "bands": ["#00ff00", "#0000ffff"] }"##;
        let colors = Colors::read(file).unwrap();
        assert_eq!(
            colors.button_hover,
            Color32::from_rgba_unmultiplied(255, 0, 0, 128)
        );
        assert_eq!(colors.band(2), Color32::GREEN);
        assert_eq!(colors.band(3), Color32::BLUE);
        let usual = Colors::default();
        assert_eq!((colors.text, colors.curve), (usual.text, usual.curve));
    }

    #[test]
    fn mistakes_are_explained() {
        for (file, reason) in [
            (r##"{ "txt": "#ffffffff" }"##, "unknown field `txt`"),
            (
                r##"{ "text": "white" }"##,
                "`white` isn't a color such as `#f4c95dff`",
            ),
            (r##"{ "bands": [] }"##, "at least one color"),
            (r##"{ "text": "#ffffffff", }"##, "trailing comma"),
        ] {
            let problem = Colors::read(file.as_bytes()).unwrap_err().to_string();
            assert!(problem.contains(reason), "{problem}");
            assert!(problem.contains("line 1"), "{problem}");
        }
    }

    /// People will copy this file to make a skin of their own.
    #[test]
    fn the_default_skin_names_every_color() {
        let file = include_bytes!("../../../../../assets/skin/default/colors.json");
        let named: BTreeMap<String, Value> = serde_json::from_slice(file).unwrap();
        for name in NAMES {
            let name = name.replace('_', "-");
            assert!(named.contains_key(&name), "{name} is missing");
        }
    }
}
