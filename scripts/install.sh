#!/usr/bin/env bash
# Copyright (C) 2026 Aureliusz Litwin
# SPDX-License-Identifier: GPL-3.0-or-later

# Builds the plugin and puts it in the default folder for CLAP plugins
set -euo pipefail
cd "$(dirname "$0")/.."

cargo build --release -p pequliar-plugin

# Ask Cargo where it builds, because .cargo/config.toml can move that folder.
target=$(cargo metadata --format-version 1 --no-deps |
    sed -n 's/.*"target_directory":"\([^"]*\)".*/\1/p')

mkdir -p ~/.clap
# On Linux, a CLAP plugin is an ordinary shared library with a new extension.
# Installing over a loaded file can crash the DAW, so swap it in with a rename.
cp "$target/release/libpequliar_plugin.so" ~/.clap/.pequliar-eq.clap.new
mv ~/.clap/.pequliar-eq.clap.new ~/.clap/pequliar-eq.clap
echo "Installed ~/.clap/pequliar-eq.clap"
# A running DAW keeps the version it already loaded, even after a rescan.
echo "If your DAW is open, quit and reopen it to use this version."
