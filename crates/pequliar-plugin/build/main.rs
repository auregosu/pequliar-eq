// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Puts everything from the folders `assets` and `manual` into the plugin, so that a new
//! picture or page only has to be saved there.

use std::{
    env, fs, io,
    path::{self, Path, PathBuf},
};

mod manual;

fn main() -> io::Result<()> {
    let project = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("../..");
    let output = PathBuf::from(env::var("OUT_DIR").unwrap());

    let assets = project.join("assets");
    let kinds = ["svg", "png", "ttf", "json"];
    embed(&assets, &kinds, &output.join("assets.rs"))?;

    let manual = project.join("manual");
    embed(&manual, &["png"], &output.join("manual.rs"))?;
    fs::write(output.join("manual.html"), manual::page(&manual)?)
}

/// Writes a list of all files of some `kinds` as Rust code, with the name of each one and
/// what is in it. The names leave out the endings.
fn embed(folder: &Path, kinds: &[&str], list: &Path) -> io::Result<()> {
    println!("cargo::rerun-if-changed={}", folder.display());
    let mut files = Vec::new();
    find(folder, kinds, &mut files)?;
    files.sort();

    let mut code = String::from("pub const FILES: &[(&str, &[u8])] = &[\n");
    for file in files {
        let name = file.strip_prefix(folder).unwrap().with_extension("");
        // Windows would write these with a backslash.
        let name = name.to_str().unwrap().replace('\\', "/");
        let path = path::absolute(&file)?;
        code += &format!("    ({name:?}, include_bytes!({path:?})),\n");
    }
    code += "];\n";
    fs::write(list, code)
}

fn find(folder: &Path, kinds: &[&str], files: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        // The templates are only there to be drawn over.
        if path.is_dir() && !path.ends_with("templates") {
            find(&path, kinds, files)?;
        } else if path
            .extension()
            .is_some_and(|kind| kinds.iter().any(|known| kind == *known))
        {
            files.push(path);
        }
    }
    Ok(())
}
