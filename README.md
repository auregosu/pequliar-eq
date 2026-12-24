# Pequliar EQ

A parametric equalizer plugin in the CLAP format, written in Rust.

- Up to 24 bands with ten shapes and slopes from 6 to 96 dB per octave
- Every band can work on the whole signal, or only on left, right, mid or side
- Dynamic bands, whose gain follows the sound of the track or of another one (side chain)
- No added delay with Zero Latency, or no change of the phase with Linear Phase
- A live spectrum of the sound before and after the EQ, of mid against side, of
  left against right, or of another track against this one
- Auto gain, to compare the EQ with the original sound at the same loudness
- Scaling that makes all bands weaker or stronger at once, from 0% to 200%
- An output meter for peak, VU, RMS and LUFS
- Undo, redo and A/B comparison

# Features and usage

To add a band, double-click the graph. Drag a band to move it, scroll over it to
change its Q, double-click it to turn it off, and right-click it for more. Drag
over an empty space to select several bands and change them together. The
settings of the selected bands appear in a panel below the diagram. Its knobs
turn with the mouse or its wheel, and a click on a number lets you type a new one.

## Dynamic bands

Click "DYNAMICS" on the right side of the panel to make the gain of a band follow
the sound. The panel then also shows the settings below, and the gain knob gets a
ring around it for the dynamic range. The gain moves by up to that much when the
sound gets louder, and returns when it gets quieter. A range of -6 dB turns loud moments down like a
compressor, and one of +6 dB turns them up. The range is also visible on the
graph, where you can drag its end, and the yellow curve moves along with the
sound. To make the band static again, click the X beside these settings.

- **Threshold** has two handles. The gain starts to move at the lower level and has moved by the whole range at the upper one. The bar shows the level now. Drag the space between the handles to move both, and double-click for Auto, where they follow the average level.
- **Linear** and **Smooth** are the ways to get from one threshold to the other. Linear moves the gain equally far for every dB. Smooth starts and stops gently.
- **Attack** and **Release** set how fast the gain follows the level. They start at Auto, which is at the end of their range.
- **Detector** chooses what the band reacts to: this track or an auxiliary input (side chain), and which part of that sound: the band's own frequencies, a custom range or the full range. For a custom range, drag the two lines on the graph. The full range takes an auxiliary input as it is, in stereo even for a band that only works on one side.
- **Listen** plays what the band reacts to while you hold it.

To react to another track in REAPER, give the track of the EQ four channels, and
send the other track to channels 3/4 of it. Then choose 3+4 under Detector >
Auxiliary. The EQ can use the channels up to 8, so three stereo tracks fit.

While a band reacts to another track, the spectrum menu at the bottom of the window
has an entry for the two, such as "Kick + Bass". It shows the other track, and this
one after the EQ.

## Output

Move the mouse over "Output" at the bottom of the window to see everything that
happens after the bands: the output gain, the scale, the phase (Ø) and auto gain.
What isn't as usual is yellow, also while the menu is closed. Scroll there to change
the output gain. The small arrow in the corner hides the meter.

## Scale

The scale makes all bands weaker or stronger, without changing their settings. At
50%, a band with 6 dB adds 3 dB. At 0%, the bands do nothing. The graph shows the
bands as you hear them, so a band that you drag to 6 dB at 200% has a gain of 3 dB,
and goes there when the scale is back at 100%.

Bands without a gain scale something else:

- **Low cut, high cut, notch and band pass** scale their slope. With 24 dB per octave, 50% makes it 12, and 200% makes it 48. It never gets steeper than 96.
- **All pass** scales how far away from its frequency it shifts the phase.
- **Dynamic bands** scale their gain and range. The thresholds stay the same.

## Auto gain

Louder nearly always sounds better, which makes it hard to judge an EQ. Auto gain
keeps the loudness (LUFS) the same, whatever the bands do. The number on its
button in the Output menu is the gain that this takes. It depends on the sound, so it moves slowly
when the music changes. The output gain comes on top. A and B each have their own
auto gain, so you can turn it on in only one of them.

It is made for comparing. For a mix that should sound the same every time, turn it
off in the end and set the output gain to that number.

## Linear phase

A normal EQ shifts the phase of some frequencies. Linear Phase, at the top of the
window, avoids that, which helps when you mix a track with a copy of itself. In
return, it delays the sound, which the DAW makes up for, and strong bands can be
heard slightly before a sharp sound. A longer filter is more exact at low
frequencies, but it delays the sound more. Dynamic bands need 16384 samples or
less.

## Hotkeys

- Hold Alt for finer steps.
- Hold Ctrl while you drag a band to change only its frequency or only its gain, depending on where you moved it first. You can press and release Ctrl at any time during the drag.
- Hold Shift to hear only the frequencies in a range. Near a band, that is the range that the band changes, with only that band applied. Elsewhere, the mouse wheel makes the range wider or narrower.
- Scroll over a band with Ctrl to change its dynamic range.
- Ctrl+C and Ctrl+V copy the selected bands (works between different instances of the plugin).
- Ctrl+Z undoes the last change, and Shift+Ctrl+Z redoes it. Click the window first, so that it gets the keys.

# Installation

On 64-bit Linux, unpack the latest release from GitHub, put `pequliar-eq.clap` in
`~/.clap`, then restart your DAW. It needs glibc 2.36 or newer, which Debian 12
and Ubuntu 24.04 have.

# Project structure

| Path | What it is |
| --- | --- |
| `crates/pequliar-dsp` | The audio processing. It knows nothing about plugins, and only uses a library for Fourier transforms. |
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
