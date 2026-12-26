# Contributing

Bug reports and ideas are welcome as [issues](https://github.com/auregosu/pequliar-eq/issues).
If you plan a larger change, please describe it there first.

This page is for people who want to change the code. You don't need to know much about digital
filters for most of it.

## Setting up

You need Rust 1.95 or newer and a C compiler. Then these commands are all there is:

```shell
cargo test                      # run all tests
cargo clippy --all-targets      # look for mistakes and bad style
cargo fmt --all                 # format the code
bash scripts/install.sh         # build the plugin and put it in your plugin folders
```

Quit your DAW completely after installing, because a running one keeps the old version.

To measure how much of a processor core the EQ needs, for example before and after your change:

```shell
cargo test --release speed -- --ignored --nocapture
```

## How it works

There are two crates. `pequliar-dsp` does the calculations with sound and knows nothing about
plugins. `pequliar-plugin` connects it to a DAW and draws the window. The framework for the
plugin is [nice-plug](https://codeberg.org/RustAudio/nice-plug), and the window uses
[egui](https://docs.rs/egui), which draws everything again for every frame.

The DAW calls the plugin on two threads:

- **The audio thread** gets a block of sound every few milliseconds. `lib.rs` passes it to `Engine::process` in `audio/engine.rs`. The engine reads the parameters, moves its bands towards them, and runs the sound through them.
- **The main thread** draws the window. `App::ui` in `editor/mod.rs` runs for every frame.

They never call each other. The window changes parameters through the DAW, and the engine reads
them. Everything else, such as the spectrum and the levels, goes through `shared.rs`.

Every file starts with a comment that says what it is for. These are the places to start:

| If it is about | Look at |
| --- | --- |
| The curve of a filter | `pequliar-dsp/src/filter/mod.rs`, where a `FilterSettings` becomes a `Cascade` of biquads |
| Dynamic bands | `pequliar-dsp/src/dynamics.rs` |
| Linear phase | `pequliar-dsp/src/linear_phase/` |
| Auto gain | `pequliar-dsp/src/auto_gain/` |
| The meter | `pequliar-dsp/src/meter.rs` for the measuring, `editor/meter.rs` for the drawing |
| What the DAW can automate and save | `params.rs`, and `choices.rs` for the lists |
| What the project remembers about the window | `editor/state.rs` |
| What the user wants in all projects | `preferences.rs` |
| The graph with its bands | `editor/graph/` |
| The spectrum | `editor/analyzer/` |
| The settings of a band | `editor/band_panel/` |
| Knobs, buttons and menus | `editor/widgets/` |
| Colors and pictures | `editor/skin/`, and [the guide to assets](assets/README.md) |

Paths without a crate are in `crates/pequliar-plugin/src`.

## Rules

- **Never block the audio thread.** Code in `audio/` and `pequliar-dsp` must not allocate memory, wait for a lock or use files while it processes sound. Otherwise, the sound can drop out. A debug build stops the program when the audio thread allocates memory, so the tests find that.
- **Never change what projects save.** After version 0.2.0, the ids of parameters and the names of the fields in `UiState` stay as they are. New ones are fine.
- **Change parameters only through `Setter`** in `editor/edit.rs`. It tells the DAW and makes undo work.
- **Say why.** A comment should tell what the code can't: a reason, a unit, a limit. If an idea comes from a paper or another project, name it and link to it.
- **Test what can be heard.** `tests/integrity.rs` in the plugin measures distortion, noise and clicks of the whole EQ. If you change the sound, add a test that would have failed before.

New files begin with the same two lines about copyright and license as the others.

## Common changes

**A hotkey:** `editor/shortcuts.rs` has all of them. The DAW gets every key that isn't listed in
`captured_keys`. Add it to `manual/Keys-and-mouse.md` too.

**A parameter:** Add a field with a new id in `params.rs`, and its usual value below. Undo, A/B
and copying bands then include it by themselves. Use it in `audio/engine.rs`, and give it a
control in the window, for example with `knob` or `choice` from `editor/widgets`.

**A filter shape:** Add it to `Shape` in `pequliar-dsp/src/filter/mod.rs`. The compiler then
leads you to the places that have to know it. Add it to `ShapeChoice` in `choices.rs` as well,
and give it an icon.

**An icon:** Save an SVG file in `assets/icons`, and add its name to the list in
`editor/widgets/icons.rs`. A test checks that both match.

**A color:** Add it to `editor/skin/colors.rs`, to `assets/skin/default/colors.json` and to the
table in `assets/README.md`. Don't write colors into the code that draws.

**The manual:** Change the pages in `manual`. A new page also needs a line in
`manual/_Sidebar.md`. Links to other pages end in `.md`. The build turns the pages into the
manual inside the plugin, and `scripts/publish-wiki.sh` publishes them as the wiki.

## Where the methods come from

The code names its sources where it uses them. This is the whole list:

| What | Source | Used in |
| --- | --- | --- |
| Bells and shelves of any slope | Sophocles J. Orfanidis, [High-Order Digital Parametric Equalizer Design](https://www.aes.org/e-lib/browse.cfm?elib=13397), 2005 | `filter/analog.rs` |
| Cuts | Butterworth filters | `filter/analog.rs`, `filter/scaled.rs` |
| Flat tilt | Julius O. Smith and Harrison F. Smith, [Closed Form Fractional Integration and Differentiation via Real Exponentially Spaced Pole-Zero Pairs](https://arxiv.org/abs/1606.06154), 2016 | `filter/analog.rs` |
| Digital filters that keep their shape near half the sample rate | Martin Vicanek, [Matched Second Order Digital Filters](https://www.vicanek.de/articles/BiquadFits.pdf), 2016, and [Matched One-Pole Digital Shelving Filters](https://www.vicanek.de/articles/ShelvingFits.pdf), 2019 | `filter/matched.rs` |
| All pass | Robert Bristow-Johnson, [Audio EQ Cookbook](https://www.w3.org/TR/audio-eq-cookbook/) | `filter/mod.rs` |
| Running biquads | Julius O. Smith, [Introduction to Digital Filters](https://ccrma.stanford.edu/~jos/filters/) | `filter/biquad.rs` |
| Following the level in dynamic bands | Giannoulis, Massberg and Reiss, [Digital Dynamic Range Compressor Design](https://www.aes.org/e-lib/browse.cfm?elib=16354), 2012 | `dynamics.rs` |
| Fast convolution for linear phase | Wefers and Vorländer, [Optimal Filter Partitions for Real-Time FIR Filtering](https://www.dafx.de/paper-archive/2011/Papers/74_e.pdf), 2011 | `linear_phase/convolver.rs` |
| Loudness | ITU-R BS.1770 and EBU R 128, with formulas from [libebur128](https://github.com/jiixyj/libebur128) | `loudness.rs`, `meter.rs` |
| VU | IEC 60268-17 | `meter.rs` |
| Average spectrum for auto gain | Welch's method | `auto_gain/prediction.rs` |
| Smoothing the spectrum by parts of an octave | Hatziantoniou and Mourjopoulos, [Generalized Fractional-Octave Smoothing of Audio and Acoustic Responses](https://aes.org/publications/elibrary-page/?id=12070), 2000 | `editor/analyzer/smoothing.rs` |

The files in `editor` are in `crates/pequliar-plugin/src`, the others in
`crates/pequliar-dsp/src`.
