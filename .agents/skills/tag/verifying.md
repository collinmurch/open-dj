# Verifying

Test in proportion to what could go wrong for the user. A change of several kinds needs all of their checks.

| What changed | What shows that it works |
|---|---|
| Words, comments, this skill | Read it as its reader would, and run every command in it |
| Internals only | `make check` with no script or screenshot changed, and identical sound |
| A lint | Break the rule, and see that its message says what to do |
| What is heard: `engine`, `analysis` | A test in that crate's `tests`, and a script if a user would hear it |
| What a user can do | A script that does it as they would, and fails without the change |
| What is seen | All of that, and you have looked at every changed screenshot, and a film if it moves |
| Drawing, mixing or loading | `make bench` on both sides, one at a time with nothing else running |
| `host`, `desktop`: real devices | What can be tested, and a line under "Not tested" for the rest |

See every new test fail first. Use `make fuzz` for anything that takes input.

## With `dj`

`make help` lists the commands, and `cargo run -q -p cli -- help` the language. Try things in `dj repl` first. A
script does one thing a user would, and expects what they would see or hear.

- `make e2e E2E=crates/cli/scripts/NAME.dj` runs one. Screenshots, sound and errors go to `target/dj`.
- `make film E2E=...` also makes a video of it.
- `shot NAME CONTROL...` captures only the part of the window with those controls. Prefer it to the whole
  window, which changes with everything.
- A script always makes the same sound, so compare `target/dj/*/main.wav` from `make e2e` before and after a
  refactor. Filming cuts it slightly shorter.

## Looking

Open each picture. A test only says that it changed; you say whether it is right. Look at what was meant to
change, then for anything cut off, out of line, too faint or missing. For a film, look at frames from before,
during and after the motion: `ffmpeg -i film.mp4 -vf fps=4,scale=640:-1,tile=4x4 frames%d.png`.

Only then run `make bless`. After a rebase, take the screenshots of `main`, bless again, and look again.
