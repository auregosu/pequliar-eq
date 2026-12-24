// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! Puts everything from the folder `assets` into the plugin, so that a new picture
//! only has to be saved there.

use std::{
    env, fs, io,
    path::{self, Path, PathBuf},
};

/// The endings of the files that the plugin needs.
const KINDS: [&str; 4] = ["svg", "png", "ttf", "json"];

fn main() -> io::Result<()> {
    let folder = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("../../assets");
    println!("cargo::rerun-if-changed={}", folder.display());
    let mut files = Vec::new();
    find(&folder, &mut files)?;
    files.sort();

    let mut code = String::from("pub const FILES: &[(&str, &[u8])] = &[\n");
    for file in files {
        let name = file.strip_prefix(&folder).unwrap().with_extension("");
        // Windows would write these with a backslash.
        let name = name.to_str().unwrap().replace('\\', "/");
        let path = path::absolute(&file)?;
        code += &format!("    ({name:?}, include_bytes!({path:?})),\n");
    }
    code += "];\n";
    fs::write(
        Path::new(&env::var("OUT_DIR").unwrap()).join("assets.rs"),
        code,
    )
}

fn find(folder: &Path, files: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        // The templates are only there to be painted over.
        if path.is_dir() && !path.ends_with("templates") {
            find(&path, files)?;
        } else if path
            .extension()
            .is_some_and(|kind| KINDS.iter().any(|known| kind == *known))
        {
            files.push(path);
        }
    }
    Ok(())
}
