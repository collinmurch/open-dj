# Open DJ

A DJ application built from scratch in Rust, with a [GPUI](https://www.gpui.rs) interface. Two
decks, beat sync, a mixer, private listening in headphones and a music library. The goal is to mix
with nothing but a keyboard.

![Two synced decks, one in the headphones](crates/cli/scripts/readme.golden/open-dj.png)

## Running it

You need [Rust](https://rustup.rs) and macOS.

```bash
make release
```

It plays the music in `~/Music`, and in every folder within it. `make release MUSIC=folder` plays
another folder this once.

`make app` builds `target/Open DJ.app`, to put in Applications. It also opens mixes and music from the
Finder.

### Settings

Choose Open DJ › Settings…, or press `⌘,`, to edit `~/.config/open-dj/settings.toml` in the app that you
have chosen for such files. Save it and go back to the app, and it follows. A mistake is pointed out in
the title bar, and changes nothing.

```toml
version = 1

[library]
folder = "~/Music"

[mixes]
folder = "~/Developer/open-dj/mixes"
lead_time = 5
```

Every mix in the mixes folder, however deep, is in the Mixes tab. Without one, they are looked for among
your music. A folder or a track that you open or drop in is there until you quit.

Clicking a line of a mix goes to `lead_time` seconds before it: 5 unless you say, and 0 for the line itself.

### Playing

Keep your left hand on the keyboard and your right on the trackpad. The small letter on each control
is its key. Deck A has the top two rows, deck B the bottom two.

| | Deck A | Deck B |
|---|---|---|
| Cue, play | `1` `2` | `z` `x` |
| Sync; hold for tempo | `3` | `c` |
| Headphones; hold for trim | `4` | `v` |
| Jump four beats; hold to move the track | `5` | `b` |
| Loop; hold with option and slide, or press arrows, to resize it; hold with shift to roll | `6` | `n` |
| Hold for key | `7` | `m` |
| Hold for high, mid, low, fader, filter, echo | `q` `w` `e` `r` `t` `y` | `a` `s` `d` `f` `g` `h` |

**Loading.** Hold `tab` and slide two fingers to choose a track, then press `q` to load it on deck A
or `a` for deck B. You can also drag it there, from the library or the
Finder, or point at it and press Load A or Load B.

**Sliders.** Hold the key and slide two fingers up or down; add shift for finer movement. Several held
together move together. Hold the same EQ band or fader on both decks and slide sideways to trade it
between them. To ease one back to where it rests, tap its key twice, or for tempo and trim tap it once
with shift.

**The track.** Hold its key and slide sideways. A stopped track is pulled along like a record; a
playing one speeds up or slows down a little, to line up the beats by ear. Tap to jump forward four
beats, and with shift to jump back.

**Loops.** The loop button shows how many beats it goes round. The arrows beside it halve and double
that, before the loop starts or while it goes round, from 1/32 of a beat to 16 bars. From the keyboard,
hold option and the loop's key, and slide right for longer or left for shorter, or press the arrow keys.
Without option the key starts the loop or lets it go as well. The arrow keys work while the button is held
with the mouse too.

**Effects.** An echo repeats the last beat, quieter each time, and goes on after the fader closes, so it
can carry a song out. A roll repeats half a beat, and when let go the song is where it would have been
without it. Changing the key moves a song up or down in semitones without changing its speed.

**Headphones.** A lit headphone button means you hear that deck in your headphones, whatever its fader
is at; light both to hear them together. To hear how they blend before the room does, hold `` ` `` and
slide up: Phones goes from only the lit decks to exactly what the room hears, and two taps put it back.
Choose speakers and headphones at the top right of the window. Once there are headphones, how loud they
are is there too.

**The crossfader.** Hold space and slide sideways. With space down, `q` cuts to deck A and `a` to
deck B. Tap space twice for the middle.

Cue returns a deck to its marked starting place and stops. Stopped there, hold it to listen from that
place. Stopped anywhere else, the button reads Set Cue and moves the mark.

**Everything at once.** The button beside the title, `⌘P` and the play key of a keyboard or headphones
pause whatever is playing, and then play what they paused, still in step. While a mix is performed, they
pause and play that. With nothing to go on with, they play the mix selected in the Mixes tab.

**The window.** Drag the line between two panes to resize them, or far enough to close the waveforms, the
mixer, the library or the tabs beside it. It catches at its original place, and a double click returns it
there. Keys go on working for whatever is closed.

## Mixes as text

A mix can be written down, performed by the app, and followed on screen as it happens. The Mixes tab
(`⌘2`; `⌘1` is the music) lists yours: double click one, or drag it onto the decks, and it is loaded,
ready to be played from its start. Play loads one and plays it. Edit opens it in the text editor that
the settings open in. To load one from elsewhere, choose File › Load Mix, drop it on the window, or
`make release MIX=mixes/tech-house.dj`. Its text has a tab of its own for as long as it lasts, so you
can go on browsing. The eject button that shows when you point at that tab, or at the top left, stops the
music and puts the mix away; to go on without it, press play. Right click the tab for the same, or to open
the mix in your text editor.

Save a mix that is open, and it follows. What is still to come changes without a sound, even while it plays.
If something that has been already is different, the music goes on as it was, and Load Changes, over the
text, takes the mix to the same place as it is written now. With nothing playing, or once you go to another
line, that happens by itself. A mistake is pointed out in the title bar, and changes nothing.

```
section "Trade the bass"

prepare "Somebody That I Used To Know" as somebody on deck a
  mark 3:28.4 as second_drop

# It will come in without its bass.
prepare "Future Avenue" as future on deck b
  low to off
  cue at 4:05.8

# On the second drop, bring it in.
at somebody.second_drop
  future.play
  future.fader to full over 4 bars
  after 8 bars
    somebody.low to off over 1 bar
    future.low to flat over 1 bar
```

`prepare` puts a song on a deck, by part of its title, with every slider at rest, and gives it a name.
Indented under it is what should be otherwise, and names for its landmarks: a `mark` is the beat nearest
that time. Every song follows the tempo of the mix, which moves as the crossfader does:
`tempo to 128 over 4 bars`. A song's tempo never changes its key.

Lines at the left say when, and what happens then is indented under them. `at start` begins the mix, and
`at` waits for a song to get to a mark. `after` counts whole bars from there, never from the line above,
and `on beat 3` is the third beat of whatever it is under. What is under an `at` all happens before the
next one, which waits if its mark comes sooner, and what moves `over` a few bars holds nothing up.
`section` is a heading, to find your way by.

A slider goes `to` a value at once, or `over` a length. With `for` it is only there for so long, and then
back where it was, which is all it takes to cut a voice in on the same beats of every round. The rounds
go on beside whatever comes `after`:

```
at steppa.groove
  show.play
  every 2 bars for 22 bars
    on beat 3
      crossfader to center for 1/2 beat
    on beat 7
      crossfader to b for 1/2 beat
  after 14 bars
    steppa.high to +5db over 1 bar
```

Beside each moment is when in the mix it comes, and beside the next one, while the mix plays, how long is
left until then. Songs are written in the colour of their deck, what is over is dimmed, and the text keeps up
by itself until you scroll away from it.

There is one way to write everything. A mix that is written otherwise, or could not go as written, such
as one that waits for a song that is not playing, says which line is wrong, and what to write there, before
it starts. A line that starts with a name you chose has a dot after it, so no name is taken: a song can be
called `tempo`.

Take hold of anything at any time: move a slider, stop or start a deck, or load another song on it. The
mix leaves that to you and goes on with the rest, in time with the music, until it next says something of
what you changed. Then it has it back. Until then, Reset to Mix, over the text, makes everything as the mix
would have it by now. In place of a song that you load another over, the mix has nothing to tell: what it
says of the one that is gone is struck out, until it prepares the next one on that deck. Moments that wait
for that song still come when they would have, for the sake of the other deck. The button beside the title
plays and pauses the whole mix, and leaves a deck that you have stopped as it is.

Click a line to go to five seconds before it, or as many as your settings
say, forwards or back. The mix goes on from there if anything is playing, and waits there if all is paused.
Double click, and it always plays from there. A section leads to the first line in it, and one
inside an `every` to its first round. The line stays marked, counting down, until it happens. It sounds
as it would have if the mix had been played that far, because the last of it has been, silently, from the
nearest place that the engine remembers. That takes a tenth or two of a second, however long the mix is.
Your headphones are never up to the mix, and stay as you set them.

`cargo run -p cli -- help` has the whole language, and [its README](crates/language/README.md) the ideas
behind it.
[mixes/tech-house.dj](mixes/tech-house.dj) is a whole set: eight songs in thirteen minutes. To work
on a mix by ear and by numbers, `make mix` performs one in seconds, and can compare it with a
recording.

## Working on it

`make help` lists the commands and [AGENTS.md](AGENTS.md) describes the design. The end-to-end tests
drive the real interface and engine without a window, and check what comes out of the speakers:

```
import e2e

e2e.test "A song that comes in late is on the beat"
  library "house, 120 bpm, 40 seconds", "techno, 126 bpm, 40 seconds"
  double click track 0
  double click track 1
  click play on deck a
  wait 3.3 seconds
  click play on deck b
  click sync on deck b
  wait 3 seconds
  expect phase error == 0 within 0.0001
```

They are mixes too. `import` adds the words of a package, here one that has hands, devices and checks, and
its words go after its name. In a mix, `e2e.expect` checks a moment once all else in it has begun.

`make film` makes a video of a script, with its sound.

Work can be handed to a coding agent with the [`tag` skill](.agents/skills/tag/SKILL.md), which comes
back with a pull request that has been tested and looked at. It is inspired by Claude Tag.

## License

[MIT](LICENSE)
