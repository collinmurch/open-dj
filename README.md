# Open DJ

A DJ application built from scratch in Rust, with a [GPUI](https://www.gpui.rs) interface. Two
decks, beat sync, a mixer, private listening in headphones and a music library. The goal is to mix
with nothing but a keyboard.

![Two synced decks, one in the headphones](crates/cli/scripts/readme.golden/open-dj.png)

## Running it

You need [Rust](https://rustup.rs) and macOS.

```bash
make release MUSIC=~/Music
```

Keep your left hand on the keyboard and your right on the trackpad. The small letter on each control
is its key. Deck A has the top two rows, deck B the bottom two.

| | Deck A | Deck B |
|---|---|---|
| Cue, play | `1` `2` | `z` `x` |
| Sync; hold for tempo | `3` | `c` |
| Headphones; hold for trim | `4` | `v` |
| Jump four beats; hold to move the track | `5` | `b` |
| Hold for high, mid, low, level | `q` `w` `e` `r` | `a` `s` `d` `f` |

**Loading.** Hold `tab` and slide two fingers to choose a track, then press `q` to load it on deck A
or `a` for deck B. You can also drag it there.

**Sliders.** Hold the key and slide two fingers up or down; add shift for finer movement. Several held
together move together. Hold the same EQ band or level on both decks and slide sideways to trade it
between them. To ease one back to where it rests, tap its key twice, or for tempo and trim tap it once
with shift.

**The track.** Hold its key and slide sideways. A stopped track is pulled along like a record; a
playing one speeds up or slows down a little, to line up the beats by ear. Tap to jump forward four
beats, and with shift to jump back.

**The crossfader.** Hold space and slide sideways. With space down, `q` cuts to deck A and `a` to
deck B. Tap space twice for the middle.

Cue returns a deck to its marked starting place and stops. Stopped there, hold it to listen from that
place. Stopped anywhere else, the button reads SET CUE and moves the mark. A lit headphone button
means you hear that deck in your headphones, whatever its level in the room; light both to hear them
together. Choose speakers and headphones at the top right of the library.

**The window.** Drag the gap between two panels to resize them, or far enough to close the waveforms,
the mixer or the library. It catches at its original place, and a double click returns it there. Keys
go on working for whatever is closed.

## Working on it

`make help` lists the commands and [AGENTS.md](AGENTS.md) describes the design. The end-to-end tests
drive the real interface and engine without a window, and check what comes out of the speakers:

```
click a.play
wait 3.3
click b.play
click b.sync
wait 3
expect heard.offset_ms ~ 0 1
```
