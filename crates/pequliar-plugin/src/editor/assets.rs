// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The files in the folder `assets`, and the skins that the user has added. The README in
//! that folder says how to make them.
//!
//! The screen shows a picture best if every dot of it is exactly one dot of the
//! screen. So this makes a copy of each picture in the size in which it is needed: a
//! vector graphic is drawn in that size, and a raster graphic is scaled down once, more
//! carefully than the graphics card would do it for every frame.

use std::{borrow::Cow, collections::HashMap, fs, io, path::PathBuf, sync::Arc};

use egui::{
    Color32, ColorImage, Context, Id, Image, Mesh, Painter, Pos2, Rect, Shape, TextureFilter,
    TextureHandle, TextureOptions, Vec2, pos2, vec2,
};
use resvg::{
    tiny_skia::{Pixmap, Transform},
    usvg::{Options, Resolvers, Tree},
};

use super::skin;
use crate::preferences;

/// Raster graphics have this many dots per point, so that they are sharp enough for every
/// screen.
const RASTER_DOTS_PER_POINT: f32 = 4.0;
/// All of a texture.
const WHOLE: Rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));

// This has the name of each file without its ending, and what is in it.
include!(concat!(env!("OUT_DIR"), "/assets.rs"));

/// What is in a file, by its name without the ending.
pub fn file(name: &str) -> Option<Cow<'static, [u8]>> {
    if let Some((skin, file)) = in_skin(name)
        && let Some(folder) = own_skin(skin)
    {
        return ["json", "png", "svg"]
            .iter()
            .find_map(|kind| fs::read(folder.join(format!("{file}.{kind}"))).ok())
            .map(Cow::Owned);
    }
    let (_, bytes) = FILES.iter().find(|(file, _)| *file == name)?;
    Some(Cow::Borrowed(bytes))
}

/// The names of all skins, with the default one first.
pub fn skins() -> Vec<String> {
    let files = FILES.iter().filter_map(|(file, _)| in_skin(file));
    let mut skins: Vec<_> = files.map(|(skin, _)| skin.to_owned()).collect();
    skins.extend(own_skins());
    skins.sort_by_cached_key(|name| (name != skin::DEFAULT, name.to_lowercase(), name.clone()));
    skins.dedup();
    skins
}

/// Splits the name of a file in a skin into the skin and the rest.
pub fn in_skin(file: &str) -> Option<(&str, &str)> {
    file.strip_prefix("skin/")?.split_once('/')
}

/// Where the user can add skins. This folder may not exist.
fn own_folder() -> Option<PathBuf> {
    Some(preferences::folder()?.join("skins"))
}

/// The same folder, which exists after this.
pub fn create_own_folder() -> io::Result<PathBuf> {
    let folder = own_folder().ok_or(io::ErrorKind::NotFound)?;
    fs::create_dir_all(&folder)?;
    Ok(folder)
}

/// The folder of a skin that the user has added. It may have the same name as one inside the
/// plugin, and is used instead of it then.
fn own_skin(name: &str) -> Option<PathBuf> {
    let folder = own_folder()?.join(name);
    folder.is_dir().then_some(folder)
}

fn own_skins() -> Vec<String> {
    let entries = own_folder().and_then(|folder| fs::read_dir(folder).ok());
    let names = entries.into_iter().flatten().flatten();
    names
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| !name.starts_with('.') && own_skin(name).is_some())
        .collect()
}

/// A picture in its original form.
enum Source {
    Vector(Box<Tree>),
    Raster(Pixmap),
}

impl Source {
    fn load(name: &str) -> Option<Self> {
        let bytes = file(name)?;
        if let Ok(picture) = Pixmap::decode_png(&bytes) {
            return Some(Self::Raster(picture));
        }
        let tree = Tree::from_data(&bytes, &Options::default(), &Resolvers::default()).ok()?;
        Some(Self::Vector(Box::new(tree)))
    }

    /// In points.
    fn size(&self) -> Vec2 {
        match self {
            Self::Vector(tree) => vec2(tree.size().width(), tree.size().height()),
            Self::Raster(picture) => {
                vec2(picture.width() as f32, picture.height() as f32) / RASTER_DOTS_PER_POINT
            }
        }
    }

    /// The picture with exactly this many dots.
    fn in_size(&self, size: [u32; 2]) -> Option<Pixmap> {
        match self {
            Self::Vector(tree) => {
                let mut picture = Pixmap::new(size[0], size[1])?;
                let scale = vec2(size[0] as f32, size[1] as f32) / self.size();
                let scale = Transform::from_scale(scale.x, scale.y);
                resvg::render(tree, scale, &mut picture.as_mut());
                Some(picture)
            }
            Self::Raster(picture) => scaled(picture, size),
        }
    }
}

/// Every new dot is the average of all old ones that it covers.
fn scaled(picture: &Pixmap, size: [u32; 2]) -> Option<Pixmap> {
    let old_size = [picture.width(), picture.height()];
    let covered = |axis: usize, dot: u32| {
        let scale = f64::from(old_size[axis]) / f64::from(size[axis]);
        let (start, end) = (f64::from(dot) * scale, f64::from(dot + 1) * scale);
        let last = (end.ceil() as u32).min(old_size[axis]);
        (start as u32..last).map(move |old| {
            let share = f64::from(old + 1).min(end) - f64::from(old).max(start);
            (old, share.max(0.0) / scale)
        })
    };
    let mut result = Pixmap::new(size[0], size[1])?;
    let old = picture.data();
    let columns: Vec<Vec<_>> = (0..size[0]).map(|x| covered(0, x).collect()).collect();
    let dots = result.data_mut().chunks_exact_mut(4);
    for (index, dot) in dots.enumerate() {
        let mut sum = [0.0; 4];
        for (y, height) in covered(1, index as u32 / size[0]) {
            for (x, width) in &columns[index % size[0] as usize] {
                let start = 4 * (y * old_size[0] + x) as usize;
                for (sum, old) in sum.iter_mut().zip(&old[start..start + 4]) {
                    *sum += f64::from(*old) * width * height;
                }
            }
        }
        for (dot, sum) in dot.iter_mut().zip(sum) {
            *dot = sum.round() as u8;
        }
    }
    Some(result)
}

/// How the colors of a picture are used.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Look {
    AsItIs,
    /// Only the shape counts. The window gives it a color.
    Shape,
    /// In its full size. The graphics card makes it smaller, which is less sharp, but
    /// quick enough for something that changes its size all the time.
    AnySize,
}

/// What is ready to be shown.
#[derive(Clone, Default)]
struct Shelf {
    /// `None` for pictures that don't exist.
    sources: HashMap<String, Option<Arc<Source>>>,
    textures: HashMap<(String, [u32; 2], Look), TextureHandle>,
}

impl Shelf {
    fn source(&mut self, name: &str) -> Option<Arc<Source>> {
        if let Some(source) = self.sources.get(name) {
            return source.clone();
        }
        let source = Source::load(name).map(Arc::new);
        self.sources.insert(name.to_owned(), source.clone());
        source
    }
}

fn shelf<T>(context: &Context, action: impl FnOnce(&mut Shelf) -> T) -> T {
    let id = Id::unique("assets");
    // Loading a texture also needs the context, which can't be used twice at once.
    let mut shelf: Shelf = context
        .data_mut(|data| data.remove_temp(id))
        .unwrap_or_default();
    let result = action(&mut shelf);
    context.data_mut(|data| data.insert_temp(id, shelf));
    result
}

/// Loads all pictures whose names start like this again, the next time they are needed.
pub fn forget(context: &Context, start: &str) {
    shelf(context, |shelf| {
        shelf.sources.retain(|name, _| !name.starts_with(start));
        shelf
            .textures
            .retain(|(name, ..), _| !name.starts_with(start));
    });
}

/// How large a picture wants to be, in points. `None` if there is no such picture.
pub fn size(context: &Context, name: &str) -> Option<Vec2> {
    shelf(context, |shelf| shelf.source(name)).map(|source| source.size())
}

/// `size` is in dots.
fn texture(context: &Context, name: &str, size: Vec2, look: Look) -> Option<TextureHandle> {
    let dots = [size.x, size.y].map(|dots| dots.round().max(1.0) as u32);
    let key = (name.to_owned(), dots, look);
    shelf(context, |shelf| {
        if let Some(texture) = shelf.textures.get(&key) {
            return Some(texture.clone());
        }
        let picture = shelf.source(name)?.in_size(dots)?;
        let dots = dots.map(|dots| dots as usize);
        let image = match look {
            Look::AsItIs | Look::AnySize => {
                ColorImage::from_rgba_premultiplied(dots, picture.data())
            }
            Look::Shape => {
                let alphas = picture.data().iter().skip(3).step_by(4);
                let pixels = alphas.map(|alpha| Color32::from_white_alpha(*alpha));
                ColorImage::new(dots, pixels.collect())
            }
        };
        let options = TextureOptions {
            mipmap_mode: (look == Look::AnySize).then_some(TextureFilter::Linear),
            ..TextureOptions::LINEAR
        };
        let texture = context.load_texture(name, image, options);
        shelf.textures.insert(key, texture.clone());
        Some(texture)
    })
}

/// A single-colored picture, for a button.
pub fn colored(
    context: &Context,
    name: &str,
    size: Vec2,
    color: Color32,
) -> Option<Image<'static>> {
    let dots = size * context.pixels_per_point();
    let texture = texture(context, name, dots, Look::Shape)?;
    Some(Image::new((texture.id(), size)).tint(color))
}

/// Draws a single-colored picture.
pub fn draw_colored(painter: &Painter, name: &str, area: Rect, color: Color32) {
    let dots = area.size() * painter.pixels_per_point();
    if let Some(texture) = texture(painter.ctx(), name, dots, Look::Shape) {
        let area = on_dots(painter.ctx(), area);
        painter.image(texture.id(), area, WHOLE, color);
    }
}

/// Draws a picture in its own colors. Returns whether there is one.
pub fn draw(painter: &Painter, name: &str, area: Rect) -> bool {
    let dots = area.size() * painter.pixels_per_point();
    let Some(texture) = texture(painter.ctx(), name, dots, Look::AsItIs) else {
        return false;
    };
    let area = on_dots(painter.ctx(), area);
    painter.image(texture.id(), area, WHOLE, Color32::WHITE);
    true
}

/// Fills an area of any size with a picture, and cuts off what is too much of it.
/// Returns whether there is one.
pub fn cover(painter: &Painter, name: &str, area: Rect) -> bool {
    let context = painter.ctx();
    let Some(size) = size(context, name) else {
        return false;
    };
    let largest = context.input(|input| input.max_texture_side) as f32;
    let dots = size * RASTER_DOTS_PER_POINT;
    let dots = dots * (largest / dots.max_elem()).min(1.0);
    let Some(texture) = texture(context, name, dots, Look::AnySize) else {
        return false;
    };
    let scale = (area.size() / size).max_elem();
    let whole = Rect::from_center_size(area.center(), size * scale);
    let painter = painter.with_clip_rect(area.intersect(painter.clip_rect()));
    painter.image(texture.id(), whole, WHOLE, Color32::WHITE);
    true
}

/// A picture that fits every size: its corners stay as they are, and only what is
/// between them is stretched. The corners are `corner` large in points. `None` if there
/// is no such picture.
pub fn stretched(context: &Context, name: &str, area: Rect, corner: Vec2) -> Option<Shape> {
    let size = size(context, name)?;
    let dots = size * context.pixels_per_point();
    let texture = texture(context, name, dots, Look::AsItIs)?;
    let area = on_dots(context, area);
    // In a small area, the corners have to share the space.
    let corner = corner.min(size / 2.0);
    let shown = corner.min(area.size() / 2.0);
    let lines = |start: f32, end: f32, corner: f32| [start, start + corner, end - corner, end];
    let xs = lines(area.left(), area.right(), shown.x);
    let ys = lines(area.top(), area.bottom(), shown.y);
    let part = corner / size;
    let (us, vs) = (lines(0.0, 1.0, part.x), lines(0.0, 1.0, part.y));
    let mut mesh = Mesh::with_texture(texture.id());
    for row in 0..3 {
        for column in 0..3 {
            let between = |xs: [f32; 4], ys: [f32; 4]| {
                Rect::from_min_max(pos2(xs[column], ys[row]), pos2(xs[column + 1], ys[row + 1]))
            };
            mesh.add_rect_with_uv(between(xs, ys), between(us, vs), Color32::WHITE);
        }
    }
    Some(Shape::mesh(mesh))
}

/// Moves an area so that it starts exactly at a dot of the screen.
fn on_dots(context: &Context, area: Rect) -> Rect {
    let dots = context.pixels_per_point();
    let round = |at: f32| (at * dots).round() / dots;
    let corner: Pos2 = pos2(round(area.left()), round(area.top()));
    Rect::from_min_size(corner, area.size())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_picture_can_be_shown() {
        let is_picture = |name: &str| !name.starts_with("fonts/") && !name.ends_with("/colors");
        for (name, _) in FILES.iter().filter(|(name, _)| is_picture(name)) {
            let source = Source::load(name).unwrap_or_else(|| panic!("{name} is broken"));
            let picture = source.in_size([32, 32]).unwrap();
            let is_visible = picture.data().chunks(4).any(|dot| dot[3] > 0);
            assert!(is_visible, "{name} is empty");
        }
    }

    #[test]
    fn users_can_add_skins() {
        let skins_before = skins();
        let folder = own_folder().unwrap();
        for skin in [skin::DEFAULT, "oak", ".hidden"] {
            fs::create_dir_all(folder.join(skin)).unwrap();
        }
        fs::write(folder.join("oak/colors.json"), "{}").unwrap();
        fs::write(folder.join("a file"), "").unwrap();

        assert_eq!(skins(), [skins_before, vec!["oak".to_owned()]].concat());
        assert_eq!(file("skin/oak/colors").as_deref(), Some(&b"{}"[..]));
        // This one replaces the default skin, so nothing of that is left.
        assert_eq!(file("skin/default/colors"), None);

        fs::remove_dir_all(preferences::folder().unwrap()).unwrap();
        assert!(file("skin/default/colors").is_some());
    }

    #[test]
    fn scaling_keeps_the_average() {
        let mut old = Pixmap::new(6, 4).unwrap();
        for (n, value) in old.data_mut().iter_mut().enumerate() {
            *value = (n * 10 % 250) as u8;
        }
        let average = |picture: &Pixmap| {
            let sum: f64 = picture.data().iter().map(|value| f64::from(*value)).sum();
            sum / picture.data().len() as f64
        };
        for size in [[3, 2], [4, 3], [1, 1], [6, 4]] {
            let new = scaled(&old, size).unwrap();
            assert!((average(&new) - average(&old)).abs() < 0.5, "{size:?}");
        }
        assert_eq!(scaled(&old, [6, 4]).unwrap().data(), old.data());
    }
}
