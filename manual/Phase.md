## Zero latency or linear phase

A normal EQ shifts the phase of some frequencies: they come a little later than the others.
You rarely hear that. But it matters when you mix a track with a copy of itself, because the
two may then cancel each other out.

**Linear Phase**, at the top of the window, changes the level of each frequency and leaves its
phase alone. In return:

- It delays the sound. Your DAW makes up for that when it plays a project, but not when you play an instrument live.
- Strong bands can be heard slightly before a sharp sound, such as a drum.

**Zero Latency** has neither of these, so use it unless you need the other.

## The length of the filter

With Linear Phase, a second menu sets how long the filter is. A longer one is more exact at
low frequencies, but it delays the sound more. These are the numbers at 48 kHz:

![The lengths of the filter](images/filter-length.png)

[Dynamic bands](Dynamic-bands.md) need 16384 samples or less, or 32768 at 96 kHz.

## Seeing the phase

Click "Phase" at the bottom of the window to see how far all bands together turn the phase of
each frequency.

![The phase of three bands](images/phase.png)

The dotted curve goes from -180° to 180°, with 0° in the middle. Where it leaves this range,
it jumps from one end to the other. With Linear Phase, it stays at 0°. Bands that only work
on one side have a fainter curve of their own.
