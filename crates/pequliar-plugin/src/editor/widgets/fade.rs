// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Lets everything that appears on top of the window fade in and out.

use std::collections::HashMap;

use egui::{Context, Id, LayerId, Order, emath::easing::quadratic_out, epaint::ClippedShape};

/// Menus, tooltips and the band panel each have a layer of their own. egui lets a
/// new layer fade in, but it only draws what the code asks for in every frame, so a
/// closed menu is gone at once. This remembers how every layer looked in the last
/// frame, and lets that picture fade out once the layer itself is gone. It is only
/// a picture, so the mouse already reaches what is behind it.
#[derive(Default)]
pub struct Fades {
    shown: HashMap<LayerId, Vec<ClippedShape>>,
    leaving: Vec<Leaving>,
}

struct Leaving {
    layer: LayerId,
    picture: Vec<ClippedShape>,
    /// When the layer was gone, in seconds.
    since: f64,
}

impl Fades {
    /// Call this after everything else has been drawn.
    pub fn finish_frame(&mut self, ctx: &Context) {
        let now = ctx.input(|input| input.time);
        let layers = ctx.memory(|memory| memory.areas().visible_layer_ids());
        let pictures = ctx.graphics(|graphics| {
            let above = layers
                .into_iter()
                .filter(|layer| layer.order != Order::Background);
            let pictures = above.filter_map(|layer| {
                let shapes = graphics.get(layer).filter(|shapes| !shapes.is_empty())?;
                Some((layer, shapes.all_entries().cloned().collect()))
            });
            pictures.collect::<HashMap<_, _>>()
        });
        for (layer, picture) in std::mem::replace(&mut self.shown, pictures) {
            if !self.shown.contains_key(&layer) {
                self.leaving.push(Leaving {
                    layer,
                    picture,
                    since: now,
                });
            }
        }

        let duration = f64::from(ctx.global_style().animation_time);
        self.leaving.retain(|gone| now - gone.since < duration);
        for gone in &self.leaving {
            // The way in, backwards.
            let left = 1.0 - (now - gone.since) / duration;
            let mut painter = ctx.layer_painter(gone.layer);
            painter.set_opacity(quadratic_out(left as f32));
            for part in &gone.picture {
                painter.set_clip_rect(part.clip_rect);
                painter.add(part.shape.clone());
            }
        }
    }
}

/// How visible something without a layer of its own is, from 0 to 1. Ask for it in
/// every frame, also while it isn't shown.
pub fn opacity(ctx: &Context, id: Id, is_shown: bool) -> f32 {
    ctx.animate_bool_with_easing(id, is_shown, quadratic_out)
}

#[cfg(test)]
mod tests {
    use egui::{Area, Color32, RawInput, Rect, Shape, pos2};

    use super::*;

    #[test]
    fn a_closed_menu_fades_out() {
        let context = Context::default();
        context.all_styles_mut(|style| style.animation_time = 0.2);
        let mut fades = Fades::default();
        // Draws one frame, and returns how opaque the menu is in it.
        let mut frame = |time: f64, is_open: bool| {
            let input = RawInput {
                time: Some(time),
                ..RawInput::default()
            };
            let mut output = context.run_ui(input, |ui| {
                if is_open {
                    let area = Rect::from_min_max(pos2(0.0, 0.0), pos2(50.0, 50.0));
                    let menu = Area::new(Id::unique("menu"));
                    menu.show(ui.ctx(), |ui| {
                        ui.painter().rect_filled(area, 0.0, Color32::WHITE)
                    });
                }
                fades.finish_frame(ui.ctx());
            });
            // Nobody shows the fonts here, and egui insists on an answer.
            output.textures_delta.clear();
            let opacities = output.shapes.iter().map(|drawn| match &drawn.shape {
                Shape::Rect(menu) => menu.fill.a(),
                _ => 0,
            });
            opacities.max().unwrap_or(0)
        };

        let opening = [1.00, 1.05, 1.10, 1.50].map(|time| frame(time, true));
        assert!(opening.is_sorted(), "{opening:?}");
        assert_eq!(opening[3], 255);

        let closing = [1.51, 1.56, 1.61, 1.66].map(|time| frame(time, false));
        assert!(
            closing.is_sorted_by(|before, after| before > after),
            "{closing:?}"
        );
        assert!(closing[3] > 0, "{closing:?}");
        assert_eq!(frame(1.80, false), 0);
    }
}
