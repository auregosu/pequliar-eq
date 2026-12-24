#!/usr/bin/env bash
# Copyright (C) 2026 Aureliusz Litwin
# SPDX-License-Identifier: GPL-3.0-or-later

# Builds the plugin and puts it in the default folders for CLAP and VST3 plugins
# on Linux or a Mac. Options such as `--features paint` go to `cargo build`.
set -euo pipefail
cd "$(dirname "$0")/.."

case $(uname -s) in
Linux)
    library=libpequliar_plugin.so
    clap=~/.clap
    vst3=~/.vst3
    ;;
Darwin)
    library=libpequliar_plugin.dylib
    clap=~/Library/Audio/Plug-Ins/CLAP
    vst3=~/Library/Audio/Plug-Ins/VST3
    ;;
*)
    echo "This script is only for Linux and Macs. The README says what to do on Windows." >&2
    exit 1
    ;;
esac

cargo build --release -p pequliar-plugin "$@"

# Ask Cargo where it builds, because .cargo/config.toml can move that folder.
target=$(cargo metadata --format-version 1 --no-deps |
    sed -n 's/.*"target_directory":"\([^"]*\)".*/\1/p')

bash scripts/bundle.sh "$target/release/$library" "$clap" "$vst3"
# A running DAW keeps the version it already loaded, even after a rescan.
echo "If your DAW is open, quit and reopen it to use this version."
