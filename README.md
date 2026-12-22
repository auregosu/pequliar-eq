# EQ

A parametric equalizer plugin in the CLAP format, written in Rust.

| Path | What it is |
| --- | --- |
| `crates/pequliar-dsp` | The audio processing. It has no dependencies and knows nothing about plugins. |
| `crates/pequliar-plugin` | The layer that connects `pequliar-dsp` to a DAW. |
| `scripts/install.sh` | Builds the plugin and copies it to `~/.clap`. |
| `docs/step-1.md` | The current task. |

```shell
cargo test              # check the audio code
bash scripts/install.sh    # build and install for REAPER
```

Needs Rust 1.88 or newer.
