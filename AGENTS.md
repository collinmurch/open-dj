# Open DJ

A native DJ app for macOS, written in Rust with GPUI. `make help` lists every command.

## Structure

- **engine** mixes and syncs. Pure computation: no files, threads or UI.
- **analysis** decodes tracks, and finds their beats and waveforms.
- **library** finds tracks and mixes, and stores what is known about tracks.
- **language** parses mixes: what each line says and when it happens, but not what a move does.
- **settings** reads the user's settings file.
- **host** talks to sound devices.
- **desktop** talks to the rest of macOS: the text editor, media keys and file changes. Its `mac.swift` is the
  only Swift, called only through `mac.rs`.
- **app** is the interface. `view.rs` is the window: it holds each part's state, and draws them.
- **cli** drives the real app without a window, for testing.

Name a file after the one thing it does. Its parts go in a folder of the same name.

The engine owns everything about the mix. The app sends it commands and draws its snapshots. The app parses
mixes (`mixes/*.dj`) and the engine performs them, so timing never depends on the interface.

The engine also keeps the mix as `written`, unaffected by hands. Moments are timed from it, straying is
measured against it, and a reset restores it. The engine's `Timeline` finds the way to any line, and must stay
small however long the mix.

When a mix's file changes, `performance/revising.rs` decides how to apply the edit. An edit is never heard unless
the user asks for it.

Never do slow work, such as reading files, while drawing or playing sound.

## Settings and actions

- To add a setting, add a field to the `settings` crate and describe it in `template.toml`. Raise the version
  only when an older file would be misread.
- Observe `SettingsStore` for changes; nothing else reads the file. The app never writes to it: what the app
  remembers by itself, such as the layout, is in `state.rs`.
- **`actions.rs`** names everything that can be asked of the app. **`menus.rs`** gives actions their menu items
  and shortcuts.

## Look and feel

It should feel like part of macOS, and respond at once. Each decision is made in one place:

- **`theme.rs`** names every colour, text size, corner and height by purpose. Hues mean a deck, or a warning.
- **`widgets.rs`** has one of each part: `button` for what is played, `plain_button` for everything else,
  `list_row`, `separator`, `floating` and `ring`. **`sliders.rs`** has the `slider`.
- A white ring means a mix is moving a control. A ring in a deck's colour means something can be dropped there,
  and a white one around the board means a mix can. Selected is always brighter than hovered.
- **`popup.rs`** has the one open menu. To give a control a right click menu, add it to `menu_for`. Each item
  names an action.
- **`notifications.rs`** shows notifications at the bottom right. Call `notify` to show one for a while. Add one
  that lasts while something is true to `lasting`.
- **`list.rs`** draws lists with a selected row, for both music and mixes. **`scroll.rs`** scrolls every list.
- **`layout.rs`** sizes each `Pane`, from one table of their differences. **`panes.rs`** draws them.
- **`tabs.rs`** decides which bottom tab is shown, and **`sidebar.rs`** draws them. To add one, start from `Tab`.
  Temporary tabs go under a `separator`.
- **`dragging.rs`** has drag and drop, **`pointer.rs`** the mouse, **`keyboard.rs`** the keys, and
  **`hands.rs`** what they hold and how the trackpad moves it.
- **`motion.rs`** has every duration, and the only ways to move. Input shows at once; only its aftermath fades
  (`Glow`), travels (`Glide`) or drops (`Peak`). Nothing bounces, and at rest nothing is drawn.
- **`keys.rs`** has every key. A key does one thing, and a held key gives others a second meaning. Two hands must
  be able to play anything, so a script can press only what a left hand can hold. Play the hard parts of a new mix
  in `by_hand.dj`.
- Use the same words on a control and in its tooltip, in macOS style: `Set Cue`, not `SET CUE`.

## Working on it

- Give each piece of work its own worktree.
- Every behaviour a user would notice has an end-to-end script, written as the user would do it, that checks
  what is heard and seen, not internal state. To fix a bug, first write a script that shows it.
- Look at the interface yourself: `shot` in a script, or `make film` for motion. Look at a changed screenshot
  before approving it. A refactor changes no screenshot and no sound.
- Put new behaviour in a module that owns its state, behind a small interface. Do not add to `DjView` what a
  module could own.
- `architecture.rs` in the cli's tests and the `clippy.toml` files enforce dependencies, placement and size. Do
  what their messages say rather than widen them. To prevent a repeated mistake, make it impossible, or else
  add a lint. Write it here only if neither works.
- Mixes, scripts, fuzzing and `dj repl` share one language. Read [its README](crates/language/README.md) before
  changing it, and update that in the same commit. Ask before bending one of its principles.
- Words are declared as data: those of mixes in the app's `mixing.rs`, those of scripts in the cli's `e2e.rs`. A
  new control works in both once the app defines it, its scale and what it shows.
- To match a mix to a recording, change it and repeat `make mix` until they agree. It cannot see a slip of a
  whole beat, but the `recreate` skill says how to.
- Write docs and comments in plain, short sentences. Name things instead of hinting at them, and leave out what
  the code or the interface already shows.
- Finish with `make check`. After changing drawing, mixing or loading, compare `make bench` too.

The `tag` skill in `.agents/skills` takes a piece of work all the way to a pull request. The `recreate` skill
turns a DJ set on YouTube into a mix.
