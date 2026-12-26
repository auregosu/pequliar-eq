[Download the latest release](https://github.com/auregosu/pequliar-eq/releases/latest) for
your system and unpack it. Copy `pequliar-eq.clap`, or the whole folder `pequliar-eq.vst3`,
to its place. Then restart your DAW.

| System | Folder for the CLAP | Folder for the VST3 |
| --- | --- | --- |
| Linux | `~/.clap` | `~/.vst3` |
| Windows | `C:\Program Files\Common Files\CLAP` | `C:\Program Files\Common Files\VST3` |
| Mac | `~/Library/Audio/Plug-Ins/CLAP` | `~/Library/Audio/Plug-Ins/VST3` |

Pequliar is made on Linux. The versions for Windows and Mac haven't been tested in a DAW yet,
so [reports](https://github.com/auregosu/pequliar-eq/issues) are welcome.

## CLAP or VST3?

Take the CLAP if your DAW supports both. In REAPER, only the CLAP can show the names of other
tracks and follow the sample rate of the project.

> [!WARNING]
> Because of a [bug](https://codeberg.org/RustAudio/nice-plug/issues/110) in the library that
> connects Pequliar to DAWs, the VST3 can crash some of them. Don't rely on it until that is
> fixed.

## Linux

You need an x86-64 processor and glibc 2.36 or newer, which Debian 12 and Ubuntu 24.04 have.

## Windows

You need Windows 10 or 11 and an x86-64 processor. If Smart App Control is on in Windows 11,
it can block the plugin, because it has no paid signature.

## Mac

You need macOS 11 or newer. Processors from Apple and from Intel both work.

macOS blocks downloaded plugins that Apple hasn't checked, which takes a paid account. To
allow this one, copy it to its place and run this in the Terminal:

```shell
xattr -dr com.apple.quarantine ~/Library/Audio/Plug-Ins/CLAP/pequliar-eq.clap
xattr -dr com.apple.quarantine ~/Library/Audio/Plug-Ins/VST3/pequliar-eq.vst3
```

## Building it yourself

The [README](https://github.com/auregosu/pequliar-eq#building) says how.
