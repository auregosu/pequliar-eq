#!/usr/bin/env bash
# Copyright (C) 2026 Aureliusz Litwin
# SPDX-License-Identifier: GPL-3.0-or-later

# Builds the plugin and puts it in the default folders for CLAP and VST3 plugins
set -euo pipefail
cd "$(dirname "$0")/.."

cargo build --release -p pequliar-plugin

# Ask Cargo where it builds, because .cargo/config.toml can move that folder.
target=$(cargo metadata --format-version 1 --no-deps |
    sed -n 's/.*"target_directory":"\([^"]*\)".*/\1/p')

# The library is a CLAP and a VST3 at the same time.
install_as() {
    mkdir -p "$(dirname "$1")"
    # Installing over a loaded file can crash the DAW, so swap it in with a rename.
    cp "$target/release/libpequliar_plugin.so" "$1.new"
    mv "$1.new" "$1"
    echo "Installed $1"
}

# On Linux, a CLAP is an ordinary shared library with a new extension.
install_as ~/.clap/pequliar-eq.clap
# A VST3 is a folder, with a library for every system that it supports. It has to
# have the same name as the folder.
install_as ~/.vst3/pequliar-eq.vst3/Contents/"$(uname -m)"-linux/pequliar-eq.so
# A running DAW keeps the version it already loaded, even after a rescan.
echo "If your DAW is open, quit and reopen it to use this version."
