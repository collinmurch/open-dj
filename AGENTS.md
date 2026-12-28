# Open DJ

A native DJ app for macOS, written in Rust with GPUI. `make help` lists every command.

## Structure

Each crate does one job:

- **engine** mixes and syncs. It is pure computation: no files, threads or UI.
- **analysis** decodes tracks, and finds their beats and waveforms.
- **library** finds tracks and mixes, and remembers the tracks.
- **language** reads mixes: what each line says, and when it happens. It knows of songs, decks and
  beats, and not what any move does.
- **settings** reads what the user has chosen, from a file that they edit.
- **host** talks to sound devices.
- **desktop** talks to the rest of macOS: the user's text editor, the media keys, and news of files. Its
  `mac.swift` is the only Swift, and is asked through the few functions that `mac.rs` declares.
- **app** is the interface.
- **cli** drives the real app without a window, for testing.

A file is named after the one thing it does, and those in a folder of the same name are its parts. In the
app, `view.rs` is the window: it holds the state of each part, and draws them.

The engine owns everything about the mix. The app sends it commands and draws what it reports back. A mix
(`mixes/*.dj`) is read by the app and performed by the engine, so it keeps time whatever the interface
is doing. Beside what is heard it keeps the mix as `written`, which hands never touch: moments come when
they do there, whatever differs from it has strayed, and a reset goes back to it. Its `Timeline` is the
short way to any line, and must stay small however long a mix is. When the file of a mix changes,
`performance/revising.rs` decides how to go on as it says now, and never lets that be heard unless it is
asked to. Slow work, such as reading files, never happens while drawing or playing sound.

## Settings and actions

- A setting is a field in the `settings` crate, in the section of the part it is for, and is described
  in `template.toml`, which new users start from. Raise the version only when an older file would be
  misread.
- The app has them in one `SettingsStore`. Whatever depends on one observes the store and does what has
  changed; nothing else reads the file. The app never writes in it: what it remembers by itself, such as
  the layout, is in `state.rs`.
- **`actions.rs`** names everything that can be asked of the app, and **`menus.rs`** says where that is in
  the menu bar and its shortcut. A menu item only names an action, so that anything else can too.

## Look and feel

It should feel like a part of macOS, and answer at once. Each of these is decided in one place, so
that a new control has nothing to choose:

- **`theme.rs`** names every colour, text size, corner and height by what it is for. Hues mean a deck,
  or a warning.
- **`widgets.rs`** has one of each part: `button` for what is played, `plain_button` for everything else,
  `list_row`, `separator`, `floating` and `ring`. **`sliders.rs`** has the `slider`. A white ring means
  that a mix is moving a control, and a ring in a deck's colour that something can be dropped there.
  Around the whole board, a white one means that a mix can. What is selected is always brighter than what
  is pointed at.
- **`popup.rs`** has the one menu that is open. What is in the menu of a control is decided in `menu_for`,
  and each item names an action: that is all it takes to give one to anything that can be right clicked.
- **`notices.rs`** has what is said over the text of a mix when it no longer goes as written, and what to
  press about it.
- **`list.rs`** is a `List` of things with one selected, and draws its rows: the music and the mixes are
  one each, and only add what is their own to a row.
- **`layout.rs`** says how the window is shared out. Every part that can be resized is a `Pane`, and all
  that differs between them is in its table. **`panes.rs`** draws each, with its edges, by the one `pane`.
- **`tabs.rs`** says which tab is shown beside the list at the bottom, and **`sidebar.rs`** draws them.
  Each has a list and a `Scroll` of its own; `Tab` is what to match on to add one. Those that come and go
  are under a `separator`.
- **`dragging.rs`** has everything that can be dragged, and where it can be dropped. **`pointer.rs`**,
  **`hands.rs`** and **`keyboard.rs`** have what the mouse, the trackpad and the keys do.
- **`motion.rs`** says how long everything takes, and has the only ways to move. Input is never delayed
  or animated: it shows at once, and only its aftermath fades (`Glow`), travels (`Glide`) or, on a meter,
  drops (`Peak`). Nothing bounces, and at rest nothing is drawn.
- **`scroll.rs`** is every list's scrolling, and its bar.
- A control has the same words on it and in its tooltip, written as macOS does: `Set Cue`, not `SET CUE`.

## Working on it

- Done means seen working. Every behaviour a user would notice has an end-to-end script, written as the
  user would do it, which checks what is heard and seen, not internal state. To fix a bug, first write the
  script that shows it. Test in proportion to what could go wrong.
- Look at the interface yourself: `shot` in a script, or `make film` for what moves. Look at a changed
  screenshot before approving it. A refactor changes no screenshot, and no sound.
- Give new behaviour a module that owns its state, and other modules a few words to ask it with. `DjView`
  only holds the parts together: do not add to it what one of them could own.
- `crates/cli/tests/suite/architecture.rs` and the `clippy.toml` files say what may use what, where things
  belong and how big they get. When one stops you, do what its message says rather than widen it. When a
  mistake could happen again, make it impossible, or else a lint. Write it here only if neither will do.
- Mixes, scripts, random use and `dj repl` speak one language. Read
  [its README](crates/language/README.md) before changing it: it has the principles, how packages work, and
  what to ask before adding a word. A change to the language, its parser or its packages is not done until
  that README is true of it, in the same commit. If a principle is in the way, ask before bending it.
- Words are declared as data: those of any mix in the app's `mixing.rs`, those of scripts in the cli's
  `e2e.rs`. A new control works in both as soon as the app defines it, its scale and what it shows.
- To make a mix like a recording of one, change it and repeat `make mix` until they agree.
- Give each piece of work a worktree of its own.
- Finish with `make check`. If you changed drawing, mixing or loading, compare `make bench` too.

The `tag` skill in `.agents/skills` takes a piece of work all the way to a pull request.
