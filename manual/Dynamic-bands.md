The gain of a dynamic band follows the sound. It can turn a harsh frequency down only while
it is loud, or make room in the bass for every kick.

Click "DYNAMICS" on the right side of a band's settings, and the band becomes dynamic. To make
it static again, click the X in the same place.

![The settings of a dynamic band](images/dynamics.png)

## Dynamic range

The ring around the gain knob is the dynamic range. The gain moves by up to that much when
the sound gets louder, and returns when it gets quieter.

- With **-6 dB**, loud moments get quieter, like with a compressor.
- With **+6 dB**, they get even louder.

On the graph, the range is the filled area beside the band. Drag the diamond at its end to
change it. The yellow curve moves along with the sound.

## Threshold

The gain starts to move at the lower threshold, and has moved by the whole range at the upper
one. The bar shows the level now.

Drag one of the two handles, or the space between them to move both. A double-click sets them
to Auto, where they follow the average level.

## Attack and release

They set how fast the gain follows when the sound gets louder (attack) and quieter
(release). At the end of their range, they are at Auto. Then the time depends on the frequency
of the band.

## Linear and Smooth

This is the way from one threshold to the other. Linear moves the gain equally far for every
dB. Smooth starts and stops gently, and moves faster in between.

## Detector

The detector chooses what the band reacts to.

- **This track** or an **auxiliary** input, see below.
- **Band range**: the frequencies that the band itself changes.
- **Custom range**: other ones. Drag the two lines on the graph.
- **Full range**: all of them. An auxiliary input is then taken as it is, in stereo even for a band that only works on one side.

Hold "Listen" to hear what the band reacts to.

## Reacting to another track (side chain)

Send the other track to the channels 3 and 4 of the track with the EQ. Then choose
"Auxiliary" in the menu of the detector.

In REAPER, the track with the EQ needs four channels first. You find that under "Route" in the
track panel. In the same window, add a receive from the other track, and set its destination
to 3/4. If you use the CLAP, the menus of Pequliar show the name of that track.

While a band reacts to another track, the [spectrum](Spectrum-and-meter.md) can show both, such
as "Kick + Bass".
