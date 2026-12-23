# Pequliar EQ

A parametric equalizer plugin in the CLAP format, written in Rust.

- Up to 24 bands with ten shapes and slopes from 6 to 96 dB per octave
- Every band can work on the whole signal, or only on left, right, mid or side
- No added delay
- A live spectrum of the sound before and after the EQ, or of mid against side or
  left against right
- An output meter for peak, VU, RMS and LUFS
- Undo, redo and A/B comparison

To add a band, double-click the graph. Drag a band to move it, scroll over it to
change its Q, double-click it to turn it off, and right-click it for more. Drag
over an empty space to select several bands and change them together. The
settings of the selected bands appear in a panel below the diagram. Its knobs
turn with the mouse or its wheel, and a click on a number lets you type a new one.

- Hold Alt for finer steps.
- Hold Ctrl before you drag a band to change only its frequency or only its gain, depending on the direction.
- Hold Shift to hear only the frequencies in a range. Near a band, that is the range that the band changes, with only that band applied. Elsewhere, the mouse wheel makes the range wider or narrower.
- Ctrl+C and Ctrl+V copy the selected bands (works between different instances of the plugin).

# Installing

On 64-bit Linux, unpack the latest release from GitHub, put `pequliar-eq.clap` in
`~/.clap`, then restart your DAW. It needs glibc 2.36 or newer, which Debian 12
and Ubuntu 24.04 have.

# Project structure

| Path | What it is |
| --- | --- |
| `crates/pequliar-dsp` | The audio processing. It has no dependencies and knows nothing about plugins. |
| `crates/pequliar-plugin` | The layer that connects `pequliar-dsp` to a DAW. |
| `scripts/install.sh` | Builds the plugin and copies it to `~/.clap`. |
| `.github/workflows/release.yml` | Builds the plugin and publishes it on GitHub for every version tag. |
| `about.toml`, `about.hbs` | How to collect the licenses of the libraries for a release. |

# Building

```shell
cargo test              # check the audio code
bash scripts/install.sh    # build and install for REAPER
```

Needs Rust 1.88 or newer.

# License

Copyright (C) 2026 Aureliusz Litwin

Pequliar EQ is free software: you can redistribute it and/or modify it under the
terms of the GNU General Public License as published by the Free Software
Foundation, either version 3 of the License, or (at your option) any later
version. It comes without any warranty. See [LICENSE](LICENSE) for the details.

It uses libraries with licenses of their own. Every release has their notices in
`THIRD-PARTY-LICENSES.txt`.
