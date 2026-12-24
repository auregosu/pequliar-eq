// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! Which bands the user is working on, and what can be done to all of them.

use std::time::{Duration, Instant};

use egui::{Button, Response, Ui};

use super::{
    controls::{choices, toggle},
    copies::{BandCopy, copied, copy},
    edit::Setter,
    icons::Icon,
    skin::colors,
};
use crate::params::{BAND_COUNT, BandParams, EqParams};

/// The dynamic range that a band gets from the menu, in dB.
const FIRST_RANGE: f32 = -6.0;

/// A new band only exists once the audio thread has seen it.
const TIME_TO_APPEAR: Duration = Duration::from_millis(500);

#[derive(Default)]
pub struct Selection {
    /// The first one is the main band. The controls show its values, and the
    /// others follow it.
    indices: Vec<usize>,
    /// Bands that were just added, with the settings that they will have.
    added: Vec<(usize, BandCopy, Instant)>,
}

impl Selection {
    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }

    pub fn main(&self) -> Option<usize> {
        self.indices.first().copied()
    }

    pub fn contains(&self, index: usize) -> bool {
        self.indices.contains(&index)
    }

    pub fn iter(&self) -> impl Iterator<Item = usize> {
        self.indices.iter().copied()
    }

    pub fn bands<'a>(&self, params: &'a EqParams) -> Vec<&'a BandParams> {
        self.iter().map(|index| &params.bands[index]).collect()
    }

    pub fn set(&mut self, indices: impl IntoIterator<Item = usize>) {
        self.indices.clear();
        self.indices.extend(indices);
    }

    /// Adds bands and selects them. Bands that no longer fit are left out.
    pub fn add(&mut self, bands: &[BandCopy], params: &EqParams, set: &mut Setter) {
        let free: Vec<usize> = (0..BAND_COUNT)
            .filter(|index| self.existing(*index, params).is_none())
            .collect();
        if bands.is_empty() || free.is_empty() {
            return;
        }
        self.indices.clear();
        for (index, band) in free.into_iter().zip(bands) {
            band.write(&params.bands[index], set);
            self.indices.push(index);
            self.added.push((index, *band, Instant::now()));
        }
    }

    /// The settings of a band, or `None` if it isn't in use.
    fn existing(&self, index: usize, params: &EqParams) -> Option<BandCopy> {
        let added = self.added.iter().find(|(added, ..)| *added == index);
        let band = &params.bands[index];
        added
            .map(|(_, band, _)| *band)
            .or_else(|| band.used.value().then(|| BandCopy::of(band)))
    }

    pub fn copy(&self, params: &EqParams) {
        if !self.is_empty() {
            copy(self.copies(params));
        }
    }

    pub fn paste(&mut self, params: &EqParams, set: &mut Setter) {
        self.add(&copied(), params, set);
    }

    /// The same as copying and pasting, but it leaves the copied bands alone.
    pub fn duplicate(&mut self, params: &EqParams, set: &mut Setter) {
        self.add(&self.copies(params), params, set);
    }

    fn copies(&self, params: &EqParams) -> Vec<BandCopy> {
        self.iter()
            .filter_map(|index| self.existing(index, params))
            .collect()
    }

    pub fn has_space(&self, params: &EqParams) -> bool {
        (0..BAND_COUNT).any(|index| self.existing(index, params).is_none())
    }

    /// The selected bands that have a gain.
    pub fn with_gain<'a>(&self, params: &'a EqParams) -> Vec<&'a BandParams> {
        let mut bands = self.bands(params);
        bands.retain(|band| band.filter_shape().uses_gain());
        bands
    }

    pub fn invert_gain_button(&self, ui: &mut Ui, params: &EqParams, set: &mut Setter) -> Response {
        let bands = self.with_gain(params);
        let response = entry(ui, !bands.is_empty(), Icon::Invert, "Invert gain");
        if response.clicked() {
            for band in bands {
                set.set(&band.gain, -band.gain.value());
                let range = &band.dynamics.range;
                if range.value() != 0.0 {
                    set.set(range, -range.value());
                }
            }
        }
        response
    }

    fn zero_gain_button(&self, ui: &mut Ui, params: &EqParams, set: &mut Setter) {
        let bands = self.with_gain(params);
        if entry(ui, !bands.is_empty(), Icon::ZeroGain, "Zero gain").clicked() {
            for band in bands {
                set.set(&band.gain, 0.0);
            }
        }
    }

    pub fn is_dynamic(&self, params: &EqParams) -> bool {
        !self.dynamic(params).is_empty()
    }

    /// The selected bands whose gain follows the sound.
    pub fn dynamic<'a>(&self, params: &'a EqParams) -> Vec<&'a BandParams> {
        let mut bands = self.bands(params);
        bands.retain(|band| band.is_dynamic());
        bands
    }

    /// The same for the panel, which stays there while a range passes zero.
    pub fn in_dynamics_panel<'a>(&self, params: &'a EqParams) -> Vec<&'a BandParams> {
        let bands = self.dynamic(params);
        if bands.is_empty() {
            self.with_gain(params)
        } else {
            bands
        }
    }

    fn dynamic_button(&self, ui: &mut Ui, params: &EqParams, set: &mut Setter) {
        let is_dynamic = self.is_dynamic(params);
        let name = if is_dynamic {
            "Make static"
        } else {
            "Make dynamic"
        };
        let has_gain = !self.with_gain(params).is_empty();
        if entry(ui, has_gain, Icon::Dynamic, name).clicked() {
            self.make_dynamic(!is_dynamic, params, set);
            ui.close();
        }
    }

    /// Lets the gain of the selected bands follow the sound, or stops that.
    pub fn make_dynamic(&self, wanted: bool, params: &EqParams, set: &mut Setter) {
        let range = if wanted { FIRST_RANGE } else { 0.0 };
        for band in self.with_gain(params) {
            set.set(&band.dynamics.range, range);
        }
    }

    /// Makes this the main band. The rest stays selected if it already was part
    /// of the selection.
    pub fn take_hold(&mut self, index: usize) {
        if let Some(place) = self.indices.iter().position(|other| *other == index) {
            self.indices.swap(0, place);
        } else {
            self.set([index]);
        }
    }

    /// Whether there is another band to go to with [`Self::step`].
    pub fn can_step(&self, params: &EqParams) -> bool {
        (0..BAND_COUNT)
            .any(|index| Some(index) != self.main() && self.existing(index, params).is_some())
    }

    /// Selects only the next band by number, or the previous one. After the last
    /// band comes the first.
    pub fn step(&mut self, params: &EqParams, forward: bool) {
        let Some(main) = self.main() else {
            return;
        };
        let next = (1..BAND_COUNT)
            .map(|steps| {
                let steps = if forward { steps } else { BAND_COUNT - steps };
                (main + steps) % BAND_COUNT
            })
            .find(|index| self.existing(*index, params).is_some());
        if let Some(next) = next {
            self.set([next]);
        }
    }

    /// All bands in the order to draw them. The selected ones come last, with the
    /// main band on top, so that the user can grab them if others are in the
    /// same place.
    pub fn drawing_order(&self) -> Vec<usize> {
        let others = (0..BAND_COUNT).filter(|index| !self.contains(*index));
        others.chain(self.indices.iter().rev().copied()).collect()
    }

    /// Drops bands that are gone, for example after an undo.
    pub fn refresh(&mut self, params: &EqParams) {
        self.added.retain(|(.., at)| at.elapsed() < TIME_TO_APPEAR);
        let added = &self.added;
        self.indices.retain(|index| {
            params.bands[*index].used.value() || added.iter().any(|(added, ..)| added == index)
        });
    }

    pub fn delete(&mut self, params: &EqParams, set: &mut Setter) {
        for band in self.bands(params) {
            set.set(&band.used, false);
        }
        self.added
            .retain(|(index, ..)| !self.indices.contains(index));
        self.indices.clear();
    }

    /// The options for all selected bands.
    pub fn menu(&mut self, ui: &mut Ui, params: &EqParams, set: &mut Setter) {
        let bands = self.bands(params);
        toggle(ui, set, &each(&bands, |band| &band.on), Icon::Power, "On");
        let submenu = |ui: &Ui, icon: Icon, name| icon.with(ui.ctx(), name, colors().text);
        ui.menu_button(submenu(ui, Icon::Bell, "Shape"), |ui| {
            choices(ui, set, &each(&bands, |band| &band.shape));
        });
        ui.menu_button(submenu(ui, Icon::Slope, "Slope"), |ui| {
            choices(ui, set, &each(&bands, |band| &band.slope));
        });
        ui.menu_button(submenu(ui, Icon::Stereo, "Placement"), |ui| {
            choices(ui, set, &each(&bands, |band| &band.placement));
        });
        ui.separator();
        self.invert_gain_button(ui, params, set);
        self.zero_gain_button(ui, params, set);
        self.dynamic_button(ui, params, set);
        ui.separator();
        if entry(ui, self.has_space(params), Icon::Duplicate, "Duplicate").clicked() {
            self.duplicate(params, set);
            ui.close();
        }
        if entry(ui, true, Icon::Bin, &self.delete_label()).clicked() {
            self.delete(params, set);
            ui.close();
        }
    }

    /// The options when no band is selected.
    pub fn paste_menu(&mut self, ui: &mut Ui, params: &EqParams, set: &mut Setter) {
        let possible = !copied().is_empty() && self.has_space(params);
        if entry(ui, possible, Icon::Paste, "Paste").clicked() {
            self.paste(params, set);
            ui.close();
        }
    }

    pub fn delete_label(&self) -> String {
        match self.indices.len() {
            0 | 1 => "Delete band".to_owned(),
            count => format!("Delete {count} bands"),
        }
    }
}

/// The same parameter of each band.
pub fn each<'a, P>(
    bands: &[&'a BandParams],
    param: impl Fn(&'a BandParams) -> &'a P,
) -> Vec<&'a P> {
    bands.iter().map(|band| param(band)).collect()
}

/// A line of a menu that does something. It is grey while that is not possible.
fn entry(ui: &mut Ui, is_possible: bool, icon: Icon, name: &str) -> Response {
    let atoms = icon.with(ui.ctx(), name, colors().text);
    ui.add_enabled(is_possible, Button::new(atoms))
}
