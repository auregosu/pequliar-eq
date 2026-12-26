Move the mouse over the loudspeaker at the bottom of the window to see everything that happens
after the bands. What isn't as usual has another color there, also while the menu is closed.

![The output menu](images/output.png)

## Output gain

It goes from -36 to 36 dB. You can also scroll over the numbers in the bar to change it.

The button with the two arrows inverts the phase of the whole sound.

## Scale

The scale makes all bands weaker or stronger, without changing their settings. At 50%, a band
with 6 dB adds 3 dB. At 0%, the bands do nothing. The graph shows the bands as you hear them,
so a band that you drag to 6 dB at 200% has a gain of 3 dB, and goes there when the scale is
back at 100%.

Bands without a gain scale something else:

- **Low cut, high cut, notch and band pass** scale their slope. With 24 dB per octave, 50% makes it 12, and 200% makes it 48. It never gets steeper than 96.
- **All pass** scales how far away from its frequency it shifts the phase.
- **Dynamic bands** scale their gain and range. The thresholds stay the same.

## Auto gain

Louder nearly always sounds better, which makes it hard to judge an EQ. Auto gain keeps the
loudness (LUFS) the same, whatever the bands do. The number on its button is the gain that
this takes. It depends on the sound, so it moves slowly when the music changes. The output
gain comes on top.

It is made for comparing. For a mix that should sound the same every time, turn it off in the
end and set the output gain to that number.

## Bypass

"Bypass" turns the whole EQ off, to compare it with the original sound. If auto gain is on,
both are about equally loud.
