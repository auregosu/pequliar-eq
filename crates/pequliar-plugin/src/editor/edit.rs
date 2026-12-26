// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Changing parameters from the interface, with undo and saved versions.

use std::{collections::BTreeMap, time::Instant};

use nice_plug::{
    context::gui::GuiContext,
    params::{Param, Params, internals::ParamPtr},
};

use crate::params::EqParams;

/// Changes closer together than this count as one, such as turns of the mouse
/// wheel.
const PAUSE_BETWEEN_EDITS: f32 = 0.4;
const MAX_UNDO_STEPS: usize = 200;

/// The value of every parameter, by its id. So a project still fits when a later version has
/// more parameters.
pub type SavedValues = BTreeMap<String, f32>;

/// The value of every parameter, in a fixed order.
type Snapshot = Vec<f32>;

pub struct Editing {
    /// These point into `EqParams`, which lives as long as the editor.
    params: Vec<(String, ParamPtr)>,
    current: Snapshot,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    /// When the user last changed something that has no undo step yet.
    last_edit: Option<Instant>,
    /// When a whole set of values was last sent to the DAW.
    last_apply: Option<Instant>,
}

// SAFETY: The pointers are only used while `App` holds an `Arc<EqParams>`, and
// everything reached through them is atomic.
unsafe impl Send for Editing {}

impl Editing {
    pub fn new(params: &EqParams) -> Self {
        let params = params
            .param_map()
            .into_iter()
            .map(|(id, param, _group)| (id, param))
            // This is only for comparing. So it is the same for A and B, and doesn't
            // fill up the history.
            .filter(|(id, _)| id != "bypass")
            .collect();
        let mut editing = Self {
            params,
            current: Vec::new(),
            undo: Vec::new(),
            redo: Vec::new(),
            last_edit: None,
            last_apply: None,
        };
        editing.current = editing.snapshot();
        editing
    }

    pub fn setter<'a>(&'a mut self, host: &'a GuiContext) -> Setter<'a> {
        Setter {
            host,
            last_edit: &mut self.last_edit,
        }
    }

    pub fn forget_history(&mut self) {
        self.undo.clear();
        self.redo.clear();
        self.last_edit = None;
        self.current = self.snapshot();
    }

    /// Call this at the end of every frame. It makes an undo step once the user
    /// has stopped changing things.
    pub fn finish_frame(&mut self, ui: &egui::Ui) {
        match self.last_edit {
            None => {
                // Anything that changed now came from the DAW. But after an
                // undo, it takes a moment for the parameters to follow.
                let settled = self
                    .last_apply
                    .is_none_or(|apply| apply.elapsed().as_secs_f32() > PAUSE_BETWEEN_EDITS);
                if settled {
                    self.current = self.snapshot();
                }
            }
            Some(edit) => {
                let mouse_is_down = ui.input(|input| input.pointer.any_down());
                if !mouse_is_down && edit.elapsed().as_secs_f32() > PAUSE_BETWEEN_EDITS {
                    self.commit();
                }
            }
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty() || self.last_edit.is_some()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty() && self.last_edit.is_none()
    }

    pub fn undo(&mut self, host: &GuiContext) {
        self.commit();
        if let Some(previous) = self.undo.pop() {
            self.redo.push(self.current.clone());
            self.apply(previous, host);
        }
    }

    pub fn redo(&mut self, host: &GuiContext) {
        self.commit();
        if let Some(next) = self.redo.pop() {
            self.undo.push(self.current.clone());
            self.apply(next, host);
        }
    }

    pub fn save(&mut self) -> SavedValues {
        self.commit();
        let ids = self.params.iter().map(|(id, _)| id.clone());
        ids.zip(self.current.iter().copied()).collect()
    }

    pub fn load(&mut self, saved: &SavedValues, host: &GuiContext) {
        self.commit();
        let mut snapshot = self.current.clone();
        for ((id, _), value) in self.params.iter().zip(&mut snapshot) {
            if let Some(saved) = saved.get(id) {
                *value = *saved;
            }
        }
        self.apply(snapshot, host);
        // The history belongs to the version that was playing before.
        self.undo.clear();
        self.redo.clear();
    }

    fn commit(&mut self) {
        if self.last_edit.take().is_none() {
            return;
        }
        let now = self.snapshot();
        if now != self.current {
            self.undo.push(std::mem::replace(&mut self.current, now));
            self.redo.clear();
            if self.undo.len() > MAX_UNDO_STEPS {
                self.undo.remove(0);
            }
        }
    }

    fn apply(&mut self, values: Snapshot, host: &GuiContext) {
        let mut last_edit = None;
        let mut set = Setter {
            host,
            // This isn't an edit that the user can undo.
            last_edit: &mut last_edit,
        };
        for (((_, param), old), value) in self.params.iter().zip(&self.current).zip(&values) {
            // SAFETY: See `Send` above.
            let is_different = unsafe { param.unmodulated_normalized_value() } != *value;
            if old != value || is_different {
                set.set_pointer(*param, *value);
            }
        }
        self.current = values;
        self.last_apply = Some(Instant::now());
    }

    fn snapshot(&self) -> Snapshot {
        self.params
            .iter()
            // SAFETY: See `Send` above.
            .map(|(_, param)| unsafe { param.unmodulated_normalized_value() })
            .collect()
    }
}

/// Changes parameters, and tells the DAW, so that it can record automation.
pub struct Setter<'a> {
    host: &'a GuiContext,
    last_edit: &'a mut Option<Instant>,
}

impl Setter<'_> {
    /// Call this when the user takes hold of a control.
    pub fn begin(&mut self, param: &impl Param) {
        self.host.param_setter().begin_set_parameter(param);
    }

    /// Only between [`Self::begin`] and [`Self::end`].
    pub fn change<P: Param>(&mut self, param: &P, value: P::Plain) {
        self.change_normalized(param, param.preview_normalized(value));
    }

    pub fn change_normalized(&mut self, param: &impl Param, value: f32) {
        self.host
            .param_setter()
            .set_parameter_normalized(param, value);
        *self.last_edit = Some(Instant::now());
    }

    /// Call this when the user lets go of a control.
    pub fn end(&mut self, param: &impl Param) {
        self.host.param_setter().end_set_parameter(param);
    }

    /// Changes a parameter in one go.
    pub fn set<P: Param>(&mut self, param: &P, value: P::Plain) {
        self.set_normalized(param, param.preview_normalized(value));
    }

    pub fn set_normalized(&mut self, param: &impl Param, value: f32) {
        self.begin(param);
        self.change_normalized(param, value);
        self.end(param);
    }

    /// The same for a parameter of any kind.
    pub fn set_pointer(&mut self, param: ParamPtr, value: f32) {
        // SAFETY: All pointers come from the parameters of this plugin. They exist as long as
        // the plugin, and so longer than the window.
        unsafe {
            self.host.raw_begin_set_parameter(param);
            self.host.raw_set_parameter_normalized(param, value);
            self.host.raw_end_set_parameter(param);
        }
        *self.last_edit = Some(Instant::now());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_have_everything_but_the_bypass() {
        let params = EqParams::default();
        let saved = Editing::new(&params).save();
        assert!(saved.contains_key("auto_gain") && saved.contains_key("output"));
        assert!(!saved.contains_key("bypass"));
        assert_eq!(saved.len(), params.param_map().len() - 1);
    }
}
