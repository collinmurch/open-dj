# Verifying

Test in proportion to what could go wrong for the user. A change of several kinds needs all of theirs.

| What changed | What shows that it works |
|---|---|
| Words, comments, this skill | Read it as its reader would, and run every command in it |
| Inside, with nothing to notice | `make check` with no script or screenshot changed, and the same sound to the byte |
| A lint | Break the rule on purpose, and see that its message says what to do |
| What is heard: `engine`, `analysis` | A test in that crate's `tests`, and a script if a user would hear it |
| What a user can do | A script that does it as they would, and fails without the change |
| What is seen | All of that, and you have looked at every changed screenshot, and a film if it moves |
| Drawing, mixing or loading | `make bench` on both sides, one at a time and with nothing else running |
| `host`, `desktop`: real devices | What can be tested, and a line under "Not tested" for the rest |

A bug is first shown by a test that fails, and a check that has never failed has shown nothing. `make
fuzz` is for whatever takes input.

## With `dj`

`make help` lists the commands, and `cargo run -q -p cli -- help` the language. Try things in
`dj repl` before writing a script, then keep a script to what matters: it does one thing a user would,
and expects what they would see or hear.

- `make e2e E2E=crates/cli/scripts/NAME.dj` runs one. Its screenshots, sound, and what went wrong are in `target/dj`.
- `make film E2E=...` also makes a video of it, with its sound.
- `shot NAME CONTROL...` keeps only the part of the window with those controls. Prefer it, as a screenshot
  of everything changes with everything. Name none when it is the whole window that matters.
- The sound of a script is the same each time, so compare `target/dj/*/main.wav` from `make e2e` before a
  refactor and after it. Filming cuts it a little shorter.

## Looking

Open each picture. A test only says that it changed; you say whether it is right. Look at what was meant
to change, then at everything else: what is cut off, out of line, too faint, or no longer there. Look at
frames of a film from before, during and after what moves:
`ffmpeg -i film.mp4 -vf fps=4,scale=640:-1,tile=4x4 frames%d.png`.

`make bless` only after that. After a rebase, take the screenshots of `main`, bless again, and look again.
