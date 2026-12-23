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

The small letter on each button is its key. Drag a track from the library onto a deck, or select it
and press `1` or `0`. Pull a waveform to move through a track. Choose speakers and headphones at the
top right of the library.

| | Deck A | Deck B |
|---|---|---|
| Load the selected track | `1` | `0` |
| Play, cue, sync | `w` `q` `e` | `o` `p` `i` |
| Headphones | `d` | `k` |
| Slow down, speed up while held | `a` `s` | `l` `;` |
| Back, forward four beats | `z` `x` | `.` `/` |
| Pull the track, while held | `2` | `9` |
| Tempo, while held | `3` | `8` |
| Trim, high, mid, low, level, while held | `4` `r` `f` `v` `t` | `7` `u` `j` `n` `y` |

Cue returns a deck to its marked starting place and stops. Stopped there, hold it to listen from that
place. Stopped anywhere else, the button reads SET CUE and moves the mark. A lit headphone button
means you hear that deck in your headphones, whatever its level in the room; light both to hear them
together.

To move a slider, hold its key and slide two fingers up or down the trackpad; add shift for finer
movement. Tap the key twice to ease the slider back to where it rests. Several held together move
together. Hold the same EQ band or level on both decks and slide sideways to trade it between them.

To pull a track along like a record, hold its key and slide sideways. Hold space to do the same to
the crossfader.

`c` `b` `m` move the crossfader to A, the middle and B. The arrow keys move through the library.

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
