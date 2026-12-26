// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The manual. It is inside the plugin, so that it works offline and belongs to
//! this version. `build/manual.rs` makes it from the folder `manual`.

use std::{fs, io, path::Path};

use crate::preferences;

/// The same manual on GitHub, for the newest version.
pub const WIKI: &str = "https://github.com/auregosu/pequliar-eq/wiki";

const FILE: &str = "manual.html";
const PAGE: &str = include_str!(concat!(env!("OUT_DIR"), "/manual.html"));

// This has the pictures: the name of each one without ".png", and what is in it.
include!(concat!(env!("OUT_DIR"), "/manual.rs"));

/// Puts the manual where the browser can open it, and returns its address. If that fails, it
/// is the one on GitHub.
///
/// This writes the files again every time, because the ones that are there may belong to
/// another version.
pub fn unpack() -> String {
    let folder = preferences::folder().map(|folder| folder.join("manual"));
    match folder {
        Some(folder) if write(&folder).is_ok() => folder.join(FILE).display().to_string(),
        _ => WIKI.to_owned(),
    }
}

fn write(folder: &Path) -> io::Result<()> {
    for (name, picture) in FILES {
        let file = folder.join(name).with_extension("png");
        if let Some(folder) = file.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::write(file, picture)?;
    }
    fs::write(folder.join(FILE), PAGE)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    #[test]
    fn the_manual_has_all_its_pictures() {
        let file = PathBuf::from(unpack());
        let folder = file.parent().unwrap();
        let page = fs::read_to_string(&file).unwrap();
        let pictures: Vec<&str> = page
            .split("<img src=\"")
            .skip(1)
            .filter_map(|rest| rest.split('"').next())
            .collect();
        assert_eq!(pictures.len(), FILES.len());
        for picture in pictures {
            assert!(folder.join(picture).exists(), "{picture} is missing");
        }
        fs::remove_dir_all(preferences::folder().unwrap()).unwrap();
    }
}
