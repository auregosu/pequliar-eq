# Pequliar EQ

A parametric equalizer plugin in the CLAP and VST3 formats, written in Rust.

![The window of Pequliar EQ](manual/images/window.png)

- Up to 24 bands with ten shapes and slopes from 6 to 96 dB per octave
- Every band can work on the whole signal, or only on left, right, mid or side
- Dynamic bands, whose gain follows the sound of the track or of another one (side chain)
- No added delay with Zero Latency, or no change of the phase with Linear Phase
- A live spectrum of the sound before and after the EQ, of mid against side, of
  left against right, or of another track against this one
- Auto gain, to compare the EQ with the original sound at the same loudness
- The phase of the whole EQ on the graph
- Scaling that makes all bands weaker or stronger at once, from 0% to 200%
- An output meter for peak, VU, RMS and LUFS
- Undo, redo and A/B comparison

# Usage

Double-click the graph to add a band, drag it to move it, scroll over it to change its Q, and
right-click it for more. The [manual](https://github.com/auregosu/pequliar-eq/wiki) explains
the rest. The plugin also contains it, for reading it offline: click the name of
the plugin at the top left of its window, and then "Manual".

# Installation

Download the latest release for your system from GitHub and unpack it. Copy
`pequliar-eq.clap` or the whole folder `pequliar-eq.vst3` to its place, then restart
your DAW.

| System | Folder for the CLAP | Folder for the VST3 |
| --- | --- | --- |
| Linux | `~/.clap` | `~/.vst3` |
| Windows | `C:\Program Files\Common Files\CLAP` | `C:\Program Files\Common Files\VST3` |
| Mac | `~/Library/Audio/Plug-Ins/CLAP` | `~/Library/Audio/Plug-Ins/VST3` |

The manual says [what each system needs](https://github.com/auregosu/pequliar-eq/wiki/Installation),
and how to allow the plugin on a Mac.

> [!WARNING]
> Due to a current [bug](https://codeberg.org/RustAudio/nice-plug/issues/110) in [nice-plug](https://codeberg.org/RustAudio/nice-plug), the VST3 build is prone to crashing your DAW in some circumstances, so it's not advised to rely on it until it's fixed.

# Project structure

| Path | What it is |
| --- | --- |
| `crates/pequliar-dsp` | The audio processing. It knows nothing about plugins. |
| `crates/pequliar-plugin` | The plugin itself: it connects `pequliar-dsp` to a DAW, and draws the window. |
| `assets` | The skins, the icons, the font, and how to replace them with your own. |
| `manual` | The manual. It becomes a part of the plugin, and `scripts/publish-wiki.sh` publishes it as the wiki. |
| `scripts/bundle.sh` | Turns the built library into a CLAP and a VST3. |
| `scripts/install.sh` | Builds the plugin and puts both in your plugin folders. |
| `.github/workflows/release.yml` | Builds the plugin for all systems, and publishes it on GitHub for every version tag. |
| `about.toml`, `about.hbs` | How to collect the licenses of the libraries for a release. |

If you want to change something, [CONTRIBUTING.md](CONTRIBUTING.md) shows you around the code.

# Building

On Linux or a Mac, run:

```shell
cargo test                 # run all tests
bash scripts/install.sh    # build and install the CLAP and the VST3
```

Alternatively -- if you don't want to install it in your plugin folders -- run:

```shell
cargo test
cargo build --release -p pequliar-plugin

# Writes pequliar-eq.clap and pequliar-eq.vst3 to this folder
bash scripts/bundle.sh target/release/libpequliar_plugin.so
```

On a Mac, the library ends in `.dylib`. On Windows, run these in Git Bash, where the
library is `target/release/pequliar_plugin.dll`.

This needs Rust 1.95 or newer, and a C compiler.

# License

Copyright (C) 2026 Aureliusz Litwin

Pequliar EQ is free software: you can redistribute it and/or modify it under the
terms of the GNU General Public License as published by the Free Software
Foundation, either version 3 of the License, or (at your option) any later
version. It comes without any warranty. See [LICENSE](LICENSE) for the details.

It uses libraries, a font and icons with licenses of their own. Every release has their
notices in `THIRD-PARTY-LICENSES.txt`.
