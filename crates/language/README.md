# The language

A mix should read the way a DJ thinks: landmarks in songs, bars counted from them, and hands on controls.

```dj
import e2e

prepare "Somebody That I Used To Know" as somebody on deck a
  mark 3:28.4 as drop
prepare "I Love You So" as sugar on deck b
  low to off

at start
  tempo to 127
  somebody.play
at somebody.drop
  sugar.play
  after 8 bars
    somebody.low to off over 1 bar
    sugar.low to flat over 1 bar
  after 16 bars
    somebody.stop
    e2e.expect low on deck b == flat
```

This is the design. `dj help` lists every word, and the [main README](../../README.md) shows how to write a mix.

## Principles

- **One way to say each thing.** Any other spelling is an error that gives the right one.
- **Time is counted from a landmark, never from the line above.** `after 8 bars` is eight bars after its `at`,
  so editing a line never moves another.
- **Indentation is the only structure.** What is under a line belongs to it.
- **Errors come early.** They appear before a mix starts, on the line at fault, with what to write instead.

## Names and dots

**A line that starts with a name you chose has a dot after it. The language's own words never do.**

`sugar.low to off` is about your song, `e2e.expect` is from a package you imported, and `tempo to 127` is the
language's. So:

- No word is reserved. A song can be called `tempo`, and new words never break old mixes.
- Every name comes after `as`, or is the package's own after `import`. It means one thing in the whole file.
- Inside its own block a name is left out: `low to off` under `prepare`, and `expect` under `e2e.test`.

## From text to sound

| | Knows | Does not know |
|---|---|---|
| `tree` | lines, words, indentation | any word |
| `grammar` | which words can follow each other | what is around the line |
| `read` | the names, and what each line says | when it happens |
| `plan` | when everything happens | what any of it does |
| the app | what each move does to a deck | how it was written |
| the engine | sound | that there was any text |

This crate is all but the last two.

## Packages

A package has no parser. It declares its words as data, such as this one of `e2e`:

```rust
form(WAIT, "wait 1.5 seconds", "let time go by"),
```

That is a pattern, an example and a description. Parsing, highlighting, errors and help all come from it. The
package gets back a `Say`: the pattern that was written, and its values.

Mixing is declared the same way, in the app's `mixing.rs`, except that its words need no package name.
Only what says who and when is built in: `import`, `section`, `prepare`, `mark`, `at`, `after`, `every` and `on beat`.

Packages never run on the audio thread. Anything heard is an engine step, prepared ahead of time.

**Not yet:** `e2e`, for tests, is the only package, and the app refuses mixes that import one. Packages cannot
make sound, add controls that a mix can move, or do anything `for` a while.

## Before adding a word

1. Can it be said already? Then it is not needed.
2. Is it a new control? Define that, and `to`, `for` and, if it slides, `over` work on it.
3. Is it only for some mixes? Then it belongs in a package.

Rejected:

- `then`: it counted from the line above, so every edit moved what followed.
- `snap to`: `to` is already instant.
- `sync to`, and a tempo per song: a mix has one tempo, and all songs follow it.
- Reserved words: each new one would break somebody's mix.
