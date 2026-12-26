#!/usr/bin/env bash
# Copyright (C) 2026 The Pequliar EQ contributors
# SPDX-License-Identifier: GPL-3.0-or-later

# Turns the built library into a CLAP and a VST3 for the system this runs on.
# Usage: bundle.sh library [folder for the CLAP] [folder for the VST3]
set -euo pipefail

library=$1
clap=${2:-.}/pequliar-eq.clap
vst3=${3:-.}/pequliar-eq.vst3

# The library is a CLAP and a VST3 at the same time, so both get a copy of it.
copy_to() {
    mkdir -p "$(dirname "$1")"
    # Writing over a loaded file can crash the DAW, so swap it in with a rename.
    cp "$library" "$1.new"
    mv "$1.new" "$1"
}

# On a Mac, both are folders that describe themselves.
mac_bundle() {
    local version
    version=$(sed -n 's/^version = "\(.*\)"$/\1/p' "$(dirname "$0")/../Cargo.toml")
    copy_to "$1/Contents/MacOS/pequliar-eq"
    printf 'BNDL????' > "$1/Contents/PkgInfo"
    cat > "$1/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>
    <key>CFBundlePackageType</key>
    <string>BNDL</string>
    <key>CFBundleSignature</key>
    <string>????</string>
    <key>CFBundleIdentifier</key>
    <string>dev.pequliar.eq.${1##*.}</string>
    <key>CFBundleName</key>
    <string>Pequliar EQ</string>
    <key>CFBundleExecutable</key>
    <string>pequliar-eq</string>
    <key>CFBundleShortVersionString</key>
    <string>$version</string>
    <key>CFBundleVersion</key>
    <string>$version</string>
    <key>NSHumanReadableCopyright</key>
    <string>Copyright (C) 2026 Aureliusz Litwin</string>
</dict>
</plist>
EOF
    # Macs with Apple's own processors refuse code without a signature. This one
    # names no author, because that takes a paid account at Apple.
    codesign --force --sign - "$1"
}

case $(uname -s) in
Linux)
    copy_to "$clap"
    copy_to "$vst3/Contents/$(uname -m)-linux/pequliar-eq.so"
    ;;
Darwin)
    mac_bundle "$clap"
    mac_bundle "$vst3"
    ;;
MINGW* | MSYS*)
    copy_to "$clap"
    copy_to "$vst3/Contents/x86_64-win/pequliar-eq.vst3"
    ;;
*)
    echo "This script doesn't know how plugins look on $(uname -s)." >&2
    exit 1
    ;;
esac
echo "Wrote $clap and $vst3"
