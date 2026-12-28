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

This plays the music in `~/Music`. For another folder, use `make release MUSIC=folder`.

`make app` builds `target/Open DJ.app`, which can also open mixes and music from the Finder.

### Settings

Open DJ › Settings… (`⌘,`) opens `~/.config/open-dj/settings.toml` in your text editor. Changes apply when
you return to the app.

```toml
version = 1

[library]
folder = "~/Music"

[mixes]
folder = "~/Developer/open-dj/mixes"
lead_time = 5
```

Without a mixes folder, the app looks for mixes in your music folder. Clicking a line of a mix starts
`lead_time` seconds before it.

### Playing

Keep your left hand on the keyboard and your right on the trackpad. Each control shows its key.

| | Deck A | Deck B |
|---|---|---|
| Cue, play | `1` `2` | `z` `x` |
| Sync; hold for tempo | `3` | `c` |
| Headphones; hold for trim | `4` | `v` |
| Jump four beats; hold to move the track | `5` | `b` |
| Loop; hold with option and slide, or press arrows, to resize it; hold with shift to roll | `6` | `n` |
| Hold for key | `7` | `m` |
| Hold for high, mid, low, fader, filter, echo | `q` `w` `e` `r` `t` `y` | `a` `s` `d` `f` `g` `h` |

**Loading.** Hold `tab` and slide two fingers to choose a track, then press `q` for deck A or `a` for
deck B. Or drag it from the library or the Finder.

**Sliders.** Hold the key and slide two fingers up or down, with shift for finer movement. Hold several to
move them together. Hold the same EQ band or fader on both decks and slide sideways to trade between them.
Double tap to reset; for tempo and trim, tap with shift.

**The track.** Hold its key and slide sideways. A stopped track moves like a record; a playing one bends its
speed, to line up beats by ear. Tap to jump forward four beats, or with shift, back.

**Loops.** Loops run from 1/32 of a beat to 16 bars. To resize one, use the arrows beside the button, or hold
option and the loop's key and slide or press the arrow keys.

**Effects.** Echo repeats the last beat and outlasts the fader, so it can carry a song out. Roll repeats half
a beat, then resumes where the song would have been. Key changes pitch without changing speed.

**Headphones.** A lit headphone button sends that deck to your headphones, whatever its fader. Hold `` ` ``
and slide up to blend in what the room hears. Choose outputs and headphone volume at the top right.

**The crossfader.** Hold space and slide sideways. With space held, `q` cuts to deck A and `a` to deck B.
Double tap space for the middle.

**Cue.** Returns to the cue point and stops. Hold it there to listen. If the deck is stopped anywhere else, the
button reads Set Cue and moves the cue point.

**Everything at once.** The button beside the title, `⌘P` and media keys pause and resume everything, in sync.
With nothing to resume, they play the mix selected in the Mixes tab.

**The window.** Drag the lines between panes to resize or close them. Double click a line to reset it. Keys
still work for closed panes.

## Mixes as text

A mix can be written as text, and the app performs it. In the Mixes tab (`⌘2`), double click a mix or drag
it to the decks to load it, or press Play to load and play it. Edit opens it in your text editor. You can also
use File › Load Mix, drop a file on the window, or run `make release MIX=mixes/tech-house-1.dj`. The eject button at
the top left stops the mix and puts it away. Right click a song, a mix, or the open
mix's tab for a menu, which can also reveal the file in the Finder.

Save an open mix, and the app follows. Edits to what is still to come are applied without a sound, even during
playback. If you edit a part that has already played, the music goes on as it was. Press Load Changes to continue
from the same place in the new version. The app does so by itself if nothing is playing, or when you go to another
line. A mistake in the file is shown in the title bar, and changes nothing.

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

- `prepare` loads a song on a deck by part of its title, with every slider at rest, and names it.
- `mark` names the beat nearest a time.
- `at` waits for a song to reach a mark, and for everything under the previous `at` to happen. `at start` begins
  the mix.
- `after` counts bars from its `at`, never from the line above. `on beat 3` is the third beat of its block.
- `to` moves a slider at once, or `over` a length. `for` moves it, then returns it.
- `tempo to 128 over 4 bars` changes the tempo of every song. It never changes their key.
- `section` is a heading.

`every` repeats alongside whatever comes `after`:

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

The app shows when each moment comes, and counts down to the next. If a line has a mistake, the app says
what to write instead before the mix starts.

You can take over at any time. The mix leaves whatever you change alone until it next mentions it, and
keeps going with the rest. Reset to Mix undoes your changes. If you load another song over one of the mix's,
its lines are struck out until the mix loads the next song on that deck.

Click a line to go there, or double click to also play. The mix sounds as if it had been played up to that
point. It never changes your headphones.

`cargo run -p cli -- help` describes the language, and [its README](crates/language/README.md) explains the
design. [mixes/tech-house-1.dj](mixes/tech-house-1.dj) is a full example: eight songs in thirteen minutes.
[mixes/tech-house-2.dj](mixes/tech-house-2.dj) is a busier one: twelve songs in twenty minutes.
`make mix` renders a mix in seconds, and can compare it with a recording.

## Development

`make help` lists the commands, and [AGENTS.md](AGENTS.md) describes the design. End-to-end tests drive the real
interface and engine without a window, and check the sound:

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

Tests are mixes that `import e2e`, a package of hands, devices and checks. `make film` records one as a video.

The [`tag` skill](.agents/skills/tag/SKILL.md), inspired by Claude Tag, has a coding agent take a task to a
tested pull request. The [`recreate` skill](.agents/skills/recreate/SKILL.md) has one turn a DJ set on YouTube into
a mix.

## License

[MIT](LICENSE)
