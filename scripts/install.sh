#!/usr/bin/env bash
# Builds the plugin and puts it where REAPER looks for CLAP plugins.
set -euo pipefail
cd "$(dirname "$0")/.."

cargo build --release -p pequliar-plugin

# Ask Cargo where it builds, because .cargo/config.toml can move that folder.
target=$(cargo metadata --format-version 1 --no-deps |
    sed -n 's/.*"target_directory":"\([^"]*\)".*/\1/p')

mkdir -p ~/.clap
# On Linux, a CLAP plugin is an ordinary shared library with a new extension.
# Installing over a loaded file can crash the DAW, so swap it in with a rename.
cp "$target/release/libpequliar_plugin.so" ~/.clap/.eq.clap.new
mv ~/.clap/.eq.clap.new ~/.clap/eq.clap
echo "Installed ~/.clap/eq.clap"
