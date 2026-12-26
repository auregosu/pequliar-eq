## The DAW doesn't show the plugin

Check that it is in the [right folder](Installation.md), and let your DAW look for plugins
again. In REAPER, that is under Preferences, Plug-ins, CLAP or VST.

## The DAW crashes

That can happen with the VST3, see [Installation](Installation.md). Use the CLAP if you can.

## An update changed nothing

Quit the DAW completely and start it again. Some keep the old version loaded while they run.

## The keys do nothing

They only work while the window has the keyboard. Click an empty space of the graph first.

## There is no "Auxiliary" to choose

The plugin only gets another track if your DAW sends it to the channels 3 and 4, see
[Dynamic bands](Dynamic-bands.md).

## A dynamic band doesn't move

- With Linear Phase, a long filter turns the dynamics off, see [Phase](Phase.md).
- The bar for the threshold shows whether the band hears anything. If it is empty, look at the detector.
- The power button beside "Threshold" turns only the dynamics off.

## The sound comes late

[Linear Phase](Phase.md) delays it. Use Zero Latency to play live.

## The "Manual" link doesn't work

The link opens a file in your browser. On Linux, a browser that was installed as a Snap or a
Flatpak may not be allowed to open it. The same manual is
[on GitHub](https://github.com/auregosu/pequliar-eq/wiki).

## Something else

Please [open an issue](https://github.com/auregosu/pequliar-eq/issues) on GitHub. Say which
system, which DAW and which version of the plugin you use.
