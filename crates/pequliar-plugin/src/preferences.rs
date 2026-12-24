// Copyright (C) 2026 Aureliusz Litwin
// SPDX-License-Identifier: GPL-3.0-or-later

//! What the user wants in every project. Projects don't save this. It is in a small file
//! in the folder where the system keeps the settings of programs.

use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

/// Older files don't have all fields, so they need a usual value.
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    /// The name of a skin, or nothing if the user never chose one.
    pub skin: String,
}

impl Preferences {
    pub fn load() -> Self {
        place().map(|file| Self::read(&file)).unwrap_or_default()
    }

    /// Without a place for the file, or without space for it, a preference only lasts
    /// until the user closes the DAW. That isn't worth an error message.
    pub fn save(&self) {
        let _ = place().map(|file| self.write(&file));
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

/// Where the file is.
fn place() -> Option<PathBuf> {
    let folder = |name| {
        let folder = PathBuf::from(env::var_os(name)?);
        folder.is_absolute().then_some(folder)
    };
    let settings = if cfg!(target_os = "windows") {
        folder("APPDATA")
    } else if cfg!(target_os = "macos") {
        folder("HOME").map(|home| home.join("Library/Application Support"))
    } else {
        folder("XDG_CONFIG_HOME").or_else(|| Some(folder("HOME")?.join(".config")))
    };
    Some(settings?.join("pequliar-eq/settings.json"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preferences_are_remembered() {
        let folder = env::temp_dir().join(format!("pequliar-test-{}", std::process::id()));
        let file = folder.join("new/settings.json");
        assert_eq!(Preferences::read(&file), Preferences::default());
        let preferences = Preferences {
            skin: "oak".to_owned(),
        };
        preferences.write(&file).unwrap();
        assert_eq!(Preferences::read(&file), preferences);
        fs::write(&file, "broken").unwrap();
        assert_eq!(Preferences::read(&file), Preferences::default());
        fs::remove_dir_all(folder).unwrap();
    }
}
