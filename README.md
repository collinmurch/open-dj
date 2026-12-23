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
| Loop four beats; with shift, roll while held | `6` | `n` |
| Hold for key | `7` | `m` |
| Hold for high, mid, low, level, filter, echo | `q` `w` `e` `r` `t` `y` | `a` `s` `d` `f` `g` `h` |

**Loading.** Hold `tab` and slide two fingers to choose a track, then press `q` to load it on deck A
or `a` for deck B. You can also drag it there, or point at it and press Load A or Load B.

**Sliders.** Hold the key and slide two fingers up or down; add shift for finer movement. Several held
together move together. Hold the same EQ band or level on both decks and slide sideways to trade it
between them. To ease one back to where it rests, tap its key twice, or for tempo and trim tap it once
with shift.

**The track.** Hold its key and slide sideways. A stopped track is pulled along like a record; a
playing one speeds up or slows down a little, to line up the beats by ear. Tap to jump forward four
beats, and with shift to jump back.

**Effects.** An echo repeats the last beat, quieter each time, and goes on after the level closes, so it
can carry a song out. A roll repeats half a beat, and when let go the song is where it would have been
without it. Changing the key moves a song up or down in semitones without changing its speed.

**The crossfader.** Hold space and slide sideways. With space down, `q` cuts to deck A and `a` to
deck B. Tap space twice for the middle.

Cue returns a deck to its marked starting place and stops. Stopped there, hold it to listen from that
place. Stopped anywhere else, the button reads SET CUE and moves the mark. A lit headphone button
means you hear that deck in your headphones, whatever its level in the room; light both to hear them
together. Choose speakers and headphones at the top right of the library.

**The window.** Drag the gap between two panels to resize them, or far enough to close the waveforms,
the mixer or the library. It catches at its original place, and a double click returns it there. Keys
go on working for whatever is closed.

## Mixes as text

A mix can be written down, performed by the app, and followed on screen as it happens. Choose File ›
Perform Mix, or `make release MUSIC=~/Music MIX=mixes/tech-house.dj`.

```
# Bring the next song in without its bass.
load somebody "Somebody That I Used To Know"
load future "Future Avenue"
somebody.play on
future.sync on
future.low off
future.fader off
wait until somebody 3:28.4
future.position 4:05.8
future.play on
future.fader rest over 4 bars
wait 8 bars

# Trade the bass.
somebody.low off over 1 bar
future.low rest over 1 bar
```

A track is called by the name it is loaded under, on whichever deck is free. Lines happen at once and
together; only `wait` takes time. A place in a track means the beat nearest it. A song needs only
part of its title, and controls stay where the last song left them, as on a real mixer. Changing a song's
tempo does not change its key. Take hold of a control at any time: the mix leaves that one to you and
goes on with the rest.

Click any line to go on from there, forwards or back. It sounds as it would have if the mix had been
played that far, because it has been: the engine goes through it again from the top, silently, in about
a tenth of a second. Songs that have not been read yet take a second or two more.

`cargo run -p cli -- help` has the whole language, which the tests are written in too.
[mixes/tech-house.dj](mixes/tech-house.dj) is a whole set: eight songs in thirteen minutes. To work on a mix by ear and by
numbers, `make mix` performs one in seconds, and can compare it with a recording.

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
