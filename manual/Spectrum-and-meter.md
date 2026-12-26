## What the spectrum shows

The menu at the bottom of the window chooses the sound, and the buttons beside it turn each of
its two spectra on or off. None of this changes what you hear.

| Choice | The two spectra |
| --- | --- |
| Full, Left, Right, Mid or Side | That part of the sound before and after the EQ |
| Left + Right, Mid + Side | Both parts, after the EQ |
| Two tracks, such as Kick + Bass | The other track, and this one after the EQ. Only while a [dynamic band](Dynamic-bands.md) reacts to the other track |

The snowflake freezes the picture.

## How the graph shows it

The menu "±12 dB" at the top sets the range for the bands. The button beside it opens the
settings:

![The settings of the graph](images/settings.png)

- **Level range**: how far down the spectrum goes.
- **Frequency range**: the graph ends at half of this sample rate. At first, this is the rate that the plugin runs at, or the one of the project with the CLAP in REAPER.
- **FFT window size**: more samples show low frequencies more exactly, but react more slowly.
- **Smoothing**: every frequency shows the average over this part of an octave around it. This calms the jagged high frequencies, but still keeps low notes apart, which a smaller FFT window doesn't. High notes look quieter with it, because the average spreads them out.
- **Fall rate**: how fast the spectrum falls after a loud moment.
- **Tilt**: turns the spectrum around 1 kHz. Music usually has less energy at high frequencies, and with 4.5 dB per octave, most of it looks level.

These settings belong to the project.

## The meter

It shows the level after everything else in the plugin. Click its name to choose what it
measures:

![The kinds of meters](images/meter.png)

The number at the top is the highest one so far. Click it to reset it, which also starts
integrated LUFS again. The small arrow below the meter hides it.
