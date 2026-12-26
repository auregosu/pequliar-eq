# Skins, icons and the font

Everything in this folder becomes a part of the plugin when it is built. To replace
something, save your own file under the same name, and build the plugin again.

You can make a skin without building anything, because the plugin also looks for skins in
its settings folder.

# Skins

A skin is a folder. Its name is what users see in the settings, starting with a capital
letter. The ones in `skin`, beside this file, are a part of the plugin. `default` is the one
that everybody gets at first. Users can add their own skins in this folder. The button beside
the list of skins opens it, and creates it the first time:

| System | Folder |
| --- | --- |
| Linux | `~/.config/pequliar-eq/skins` |
| Windows | `%APPDATA%\pequliar-eq\skins` |
| Mac | `~/Library/Application Support/pequliar-eq/skins` |

To make a new skin, copy the folder `default` there, rename it, and change what is in it:

- `colors.json` has the colors of the window.
- PNG files replace the shapes that the window draws.

A skin doesn't need all of them. If a picture is missing, the window draws the plain
shape in the colors of the skin. If a color is missing, it stays the usual one. So a
skin can be only a few colors, or only one picture.

Then choose it in the settings of the plugin. After you have saved a change, choose it
again, or reopen the window. To make a finished skin a part of the plugin, move it to
`skin`.

A skin of your own replaces one in the plugin that has the same name. So you can also work
on `default` like this. On Linux, a link saves you the copying. Run this in the folder of
the project:

```shell
mkdir -p ~/.config/pequliar-eq/skins
ln -s "$PWD/assets/skin/default" ~/.config/pequliar-eq/skins/
```

## Colors

A color is `#`, followed by two hexadecimal digits each for red, green, blue and how
opaque it is. `#ff0000ff` is a solid red, and `#ff000080` lets half of the background
through. If something is wrong with the file, the skin has the usual colors, and the
settings of the plugin say what to correct.

| Name | What it is for |
| --- | --- |
| `text` | Text, and icons that can be clicked. |
| `text-dim` | What matters less, such as names and units. |
| `accent` | What is switched on, changed, or under the mouse. Also links, and the name of the plugin. |
| `warning` | Levels that are too high, and everything else that is wrong. |
| `background` | Behind the meter, and where the graph shows frequencies that can't be heard. |
| `panel` | Menus, the box with the settings of a band, and the lower bar. |
| `border` | Around menus and the box. Also the empty part of knobs and sliders, and what can't be used now. |
| `button` | Buttons, menus with a frame, and the round face of knobs. |
| `button-hover` | The same with the mouse over it. |
| `button-pressed` | The same while the mouse button is down. |
| `button-on` | The same while it is switched on. This one should be partly transparent. |
| `graph` | The middle of the graph. Also the empty meter, and the numbers in the band handles. |
| `graph-edge` | The graph fades to this color towards its edges. |
| `grid` | The lines in the graph. |
| `zero-line` | The line for 0 dB. |
| `curve` | What all bands do together, and the numbers beside it. |
| `spectrum-before` | The spectrum before the EQ. Also Left, Mid, or the other track. |
| `spectrum-after` | The spectrum after the EQ. Also Right, Side, or this track. |
| `listen` | The ends of the range that you hear while you hold Shift. |
| `meter` | The level meter. |
| `bands` | A list of colors that the bands take in turn. It can have any length. |

A light skin works as well: then make `text` dark, and `graph-edge` a light color.

## Pictures

The folder `templates` has the plain shapes in the right size, to draw over. Save your
version in the folder of your skin, without changing its size.

| File | Size in dots | What to know |
| --- | --- | --- |
| `button.png` | 96 × 80 | Every button and menu with a frame. |
| `button-hover.png` | 96 × 80 | The same with the mouse over it. Without it, nothing changes there. |
| `button-on.png` | 96 × 80 | The same while it is switched on, such as "Bypass". Its text has the color `accent` then. |
| `knob.png` | 256 × 256 | The round face, without the line that shows the value and the ring around it. |
| `panel.png` | 1984 × 472 | The box with the settings of a band. Its bump is behind the large knob. |
| `panel-dynamic.png` | 2744 × 472 | The same box with the part for the dynamics on the right. |
| `footer.png` | 800 × 152 | The bar at the bottom of the window. |
| `graph.png` | about 2240 × 1364 | The background of the graph. Any size works, up to 4096 dots. |

- **Format**: PNG with 8 bits per channel, in sRGB, with a transparent background. What is outside of the shape has to be transparent.
- **Leave out text and icons.** The plugin draws them on top, in the colors `text` and `accent`. So the picture behind them has to stay dark if these are light.
- **Details need at least 4 dots.** Anything smaller disappears on a normal screen.
- **Buttons get stretched.** Only their corners, 24 dots in each direction, stay as they are. Everything between them becomes as wide and as high as the button. A soft gradient survives that, but a pattern looks smeared.
- **The lower bar gets stretched** as well, but only between the 96 dots at its left end and the 96 dots at its right end.
- **The graph's background always fills the whole graph**, so its edges are cut off when the window has another shape. Keep it calm, because the curves and the spectrum are on top of it.
- **Knobs don't rotate.** Only the line on them moves. So a highlight at the top stays at the top, like on a real knob under a lamp. All knobs use this picture, and the smallest ones show it with only 14 dots on a normal screen.

# Raster or vector?

Both work. A vector graphic (SVG) is sharp in every size. A raster picture (PNG) isn't,
but it doesn't have to be: the parts of the window always have the same size in points,
and only the number of dots per point differs between screens. That is 1 on a normal
screen, 2 on most fine ones, and rarely 3. So draw with **4 dots per point**, and the
plugin makes a smaller copy that fits the screen exactly.

- **Icons**: SVG, because they are tiny and have to be sharp.
- **Logo**: SVG if you can, but a raster works too.
- **Buttons, knobs, panels, backgrounds**: Raster.

# Logo

Save it as `logo.svg` or `logo.png` in this folder. It replaces the name at the top left
of the window, and keeps its own colors. It is shown as large as possible within 160 × 28
points, which is 640 × 112 dots for a raster. Leave no empty space around it.

# Icons

They are in `icons`, as SVG files with 24 × 24 units and lines that are 2 units wide.
The plugin shows them with 14 or 16 points, so simple shapes work best. It also colors
them, so only their shape counts.

# Font

`fonts/window.ttf` is IBM Plex Sans. Every other TTF file works too, also one with a
variable weight. Choose one whose digits are all equally wide ("tabular figures"),
because otherwise the numbers shake while you turn a knob.

# For all SVG files

Turn text into paths before you save, because the plugin has no fonts for it.

# Licenses

The plugin is under the GPLv3, so everything in here has to go together with it. Your
own work does. From others, take only what is in the public domain (CC0) or under a
license such as MIT, ISC, CC BY 4.0, CC BY-SA 4.0 or, for fonts, OFL. A license that
forbids commercial use or changes ("NC" or "ND") doesn't work. Add the license to a
`LICENSE.txt` beside the file, and to `about.hbs`, which makes the list that comes with
every release.
