## Adding and changing bands

Double-click the graph to add a band. Near the left and right ends, you get a cut below 0 dB
and a shelf above it, and everywhere else a bell.

- **Drag** a handle to change the frequency and the gain.
- **Scroll** over it to change the Q.
- **Double-click** it to turn the band off, and on again.
- **Right-click** it for more.

![The menu of a band](images/band-menu.png)

## The settings of a band

They appear over the graph while a band is selected.

![The settings of a band](images/band-panel.png)

Drag a knob up or down, or scroll over it. Double-click it to reset it. To type a number, click
the one above the knob. Numbers such as `1.5k` work as well.

On the right side, the arrows go to the next band, and the bin deletes this one. Below the
placement, "Invert gain" turns a boost into an equal cut, and the button beside it makes a
copy of the band.

If a handle is behind these settings, move the mouse to it. The settings fade and let you
reach it.

## Several bands at once

Drag over an empty space to draw a box around some bands. Everything you change now applies
to all of them: drag one handle, and the others follow. If they have different settings, the
menus show "Mixed".

## Shapes

| Shape | What it does |
| --- | --- |
| Bell | Raises or lowers the surroundings of a frequency. |
| Low Shelf | Raises or lowers everything below a frequency. |
| Low Cut | Removes everything below a frequency. |
| High Shelf | Raises or lowers everything above a frequency. |
| High Cut | Removes everything above a frequency. |
| Notch | Removes a single frequency. |
| Band Pass | Removes everything except the surroundings of a frequency. |
| Tilt Shelf | Raises one side of a frequency and lowers the other. |
| Flat Tilt | Tilts the whole spectrum evenly. It has no slope and no Q. |
| All Pass | Changes only the [phase](Phase.md), and no level. |

The slope goes from 6 to 96 dB per octave. It says how steep a cut is. For a bell or a shelf,
a higher one makes the edges sharper and the top flatter.

## Placement

A band can work on the whole signal (stereo), or on only a part of it:

- **Left** or **Right**
- **Mid**, which is what both sides have in common, such as vocals and bass
- **Side**, which is how they differ, such as reverb and wide guitars

Such a band has a letter in its handle, and the graph shows more than one yellow curve. The
solid one has only the bands for the whole signal. Each dashed one is what all bands together
do to one part.
