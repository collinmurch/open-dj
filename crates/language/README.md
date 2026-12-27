# The language

A mix should read the way a DJ thinks: landmarks in songs, bars counted from them, and hands on controls.
Anyone who has mixed should follow it without being taught, and change one line without fear for the rest.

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

This is why it is as it is. `dj help` has every word, and the [main README](../../README.md) shows how to
write a mix.

## Principles

- **One way to say each thing.** Mixes that do the same look the same, and nobody has to choose. Another
  spelling is an error that gives the right one.
- **Time is counted from a landmark, never from the line above.** `after 8 bars` is eight bars after its
  `at`. Adding, moving or removing a line changes when nothing else happens.
- **Indentation is the only structure.** What is under a line belongs to it, and is about it.
- **Wrong is found early.** Before a mix starts, on the line that is wrong, saying what to write there.

## Names and dots

**A line that starts with a name you chose has a dot after it. The language's own words never do.**

`sugar.low to off` is about your song, `e2e.expect` is a word of a package you imported, and
`tempo to 127` is the language's. So:

- No word is reserved. A song can be called `tempo`, and a new word can never break an old mix.
- Every name comes after `as`, or is the package's own after `import`. It means one thing in the whole file.
- Inside a thing's own block its name is left out: `low to off` under `prepare`, and `expect` under
  `e2e.test`.

## From text to sound

| | Knows | Does not know |
|---|---|---|
| `tree` | lines, words, what is under what | any word |
| `grammar` | which words can follow each other | what is around the line |
| `read` | the names, and what each line says | when it happens |
| `plan` | when everything happens | what any of it does |
| the app | what each move does to a deck | how it was written |
| the engine | sound | that there was any text |

This crate is all but the last two. It says *when*; whoever declared a word says *what*.

## Packages

A package has no parser. It declares its words as data, such as this one of `e2e`:

```rust
form(WAIT, "wait 1.5 seconds", "let time go by"),
```

That is a pattern, an example and what it is for. Where it can be written is declared too. Reading, colours,
errors and help all come from that, so every package has them, and all read alike. A package gets back a
`Say`: which of its patterns was written, with the values in it.

Mixing is declared the same way, in the app's `mixing.rs`: `play`, `low to off` and the rest. All that sets
it apart is that its words go without its name, and after a song's. Only what says who and when is built in:
`import`, `section`, `prepare`, `mark`, `at`, `after`, `every` and `on beat`.

A package never runs on the thread that plays sound. What is heard is a step of the engine, made ready
before it is due.

**Not yet:** only `dj` has a package, `e2e`, which tests are written with. The app has none, and refuses a
mix that imports one. Nor can a package make sound of its own, add a control that a mix can move, or do
anything `for` a while.

## Before adding a word

1. Can it be said already? Then it is not needed.
2. Is it a new control? Define that, and `to`, `for` and, if it slides, `over` work on it.
3. Is it only for some mixes? Then it belongs in a package.

Decided against, and why:

- `then`: it counted from the line above, so every edit moved what followed.
- `snap to`: `to` is at once already.
- `sync to`, and a tempo for each song: a mix has one tempo, and all songs follow it.
- Reserved words: each new one would break somebody's mix.
