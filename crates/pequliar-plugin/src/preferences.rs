// Copyright (C) 2026 The Pequliar EQ contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the user wants in every project. Projects don't save this. It is in a small file
//! in the folder where the system keeps the settings of programs.

use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process, thread,
};

use serde::{Deserialize, Serialize};

const FILE: &str = "settings.json";

/// A file from before a field was added doesn't have it, so all of them need a usual value.
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    /// The name of a skin, or nothing if the user never chose one.
    pub skin: String,
}

impl Preferences {
    pub fn load() -> Self {
        folder()
            .map(|folder| Self::read(&folder.join(FILE)))
            .unwrap_or_default()
    }

    /// Without a place for the file, or without space for it, a preference only lasts
    /// until the user closes the DAW. That isn't worth an error message.
    pub fn save(&self) {
        let _ = folder().map(|folder| self.write(&folder.join(FILE)));
    }

    fn read(file: &Path) -> Self {
        let text = fs::read(file).unwrap_or_default();
        serde_json::from_slice(&text).unwrap_or_default()
    }

    fn write(&self, file: &Path) -> io::Result<()> {
        if let Some(folder) = file.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::write(file, serde_json::to_string_pretty(self)?)
    }
}

/// Pequliar's own folder on the user's computer. It may not exist yet.
pub fn folder() -> Option<PathBuf> {
    if cfg!(test) {
        // Tests must not depend on the settings of the developer, or change them. Each test
        // has its own thread, and so its own folder.
        let name = format!("pequliar-{}-{:?}", process::id(), thread::current().id());
        return Some(env::temp_dir().join(name));
    }
    let from = |variable| {
        let folder = PathBuf::from(env::var_os(variable)?);
        folder.is_absolute().then_some(folder)
    };
    let settings = if cfg!(target_os = "windows") {
        from("APPDATA")
    } else if cfg!(target_os = "macos") {
        from("HOME").map(|home| home.join("Library/Application Support"))
    } else {
        from("XDG_CONFIG_HOME").or_else(|| Some(from("HOME")?.join(".config")))
    };
    Some(settings?.join("pequliar-eq"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preferences_are_remembered() {
        assert_eq!(Preferences::load(), Preferences::default());
        let preferences = Preferences {
            skin: "oak".to_owned(),
        };
        preferences.save();
        assert_eq!(Preferences::load(), preferences);
        let folder = folder().unwrap();
        fs::write(folder.join(FILE), "broken").unwrap();
        assert_eq!(Preferences::load(), Preferences::default());
        fs::remove_dir_all(folder).unwrap();
    }
}
