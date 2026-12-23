# Open DJ

A native DJ app for macOS, written in Rust with GPUI. `make help` lists every command.

## Structure

Each crate does one job:

- **engine** mixes and syncs. It is pure computation: no files, threads or UI.
- **analysis** decodes tracks, and finds their beats and waveforms.
- **library** remembers which tracks there are.
- **host** talks to sound devices.
- **app** is the interface.
- **cli** drives the real app without a window, for testing.

The engine owns everything about the mix. The app sends it commands and draws what it reports back.
Slow work, such as reading files, never happens while drawing or playing sound.

## Working on it

- Every behaviour a user would notice has an end-to-end script, written as the user would do it. To
  fix a bug, first write the script that shows it.
- Check what is heard and seen, not internal state.
- Scripts, random use and `dj repl`, for trying things by hand, all speak one language. A new control
  works in it as soon as the app defines the control and what it shows. Extend the language only for
  a new kind of gesture, device or measurement.
- Look at a changed screenshot before approving it.
- Finish with `make check`. If you changed drawing, mixing or loading, compare `make bench` too.
