//! Whatever is in a file, it is a mix, or a line of it is wrong.

use crate::rig::read;

const WHOLE: &str = "\
import lab as test

section \"One\" # A note
prepare \"One, two\" as one on deck a
  cue at 0:10.5
  mark 1:00 as drop
  low to -6db
at start
  tempo to 127.5
  one.play
  one.roll 1/2 beat for 1 bar
  on beat 2.5
    one.key to +5 semitones for 1/3 beat
  every 2 bars for 8 bars
    on beat 7
      one.low to off for 1 beat
  after 4 bars
    one.jump to drop
    test.expect position on deck a == 1:00
at one.drop
  one.low to +3db over 2 bars
test.test \"Then\"
  look at row 1, tempo
  expect loop on deck a == 1/2 beat
  wait 1.5 seconds
";

/// Things that readers trip over.
const ODD: &[&str] = &[
    "\"",
    "\"\"",
    "#",
    ",",
    ".",
    "..",
    "one.",
    ".one",
    "\t",
    "\r",
    "\0",
    "\u{feff}",
    "é",
    "🎧",
    "\u{a0}",
    "-",
    "+",
    "/",
    "1/0",
    "0/0",
    ":",
    "1:",
    ":1",
    "-0",
    "1e999",
    "NaN",
    "inf",
    "99999999999999999999",
    "0.0000000001",
    "one.drop",
    "a",
    "at",
    "for",
    "  ",
    "\n",
    "\n  ",
    "\n                  ",
    "at start",
];

struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % limit.max(1) as u64) as usize
    }
}

/// Words are taken out, swapped, doubled and put in, a few at a time.
fn spoil(random: &mut Random) -> String {
    let mut parts = WHOLE.split_inclusive([' ', '\n']).collect::<Vec<_>>();
    for _ in 0..=random.below(3) {
        let (at, other) = (random.below(parts.len()), random.below(parts.len()));
        match random.below(5) {
            0 => drop(parts.remove(at)),
            1 => parts.swap(at, other),
            2 => parts.insert(at, parts[other]),
            _ => parts.insert(at, ODD[random.below(ODD.len())]),
        }
    }
    let mut text = parts.concat();
    // And sometimes a file is cut short, though never within a letter.
    if random.below(4) == 0 {
        let ends = text.char_indices().map(|(at, _)| at).collect::<Vec<_>>();
        text.truncate(ends[random.below(ends.len())]);
    }
    text
}

#[test]
fn nothing_breaks_the_reader() {
    assert!(read(WHOLE).is_ok());
    let mut random = Random(0x9E37_79B9_7F4A_7C15);
    let mut accepted = 0;
    for _ in 0..40_000 {
        let text = spoil(&mut random);
        match read(&text) {
            Ok(mix) => {
                accepted += 1;
                // Everything it found is really there, to be shown.
                for (line, shades) in text.lines().zip(&mix.shades) {
                    assert!(
                        shades
                            .iter()
                            .all(|(range, _)| line.get(range.clone()).is_some())
                    );
                }
                assert!(mix.lines.iter().all(|line| line.row < text.lines().count()));
            }
            Err(error) => {
                assert!(error.row < text.lines().count(), "{error}\n{text}");
                assert!(!error.problem.is_empty());
            }
        }
    }
    // Or it would have shown nothing.
    assert!(accepted > 500, "only {accepted} were read");
}

/// Files that are long, or go deep, take no more than they should.
#[test]
fn size_is_no_trouble() {
    let deep = (0..50_000).map(|depth| format!("{}a\n", " ".repeat(depth.min(2_000) + 1)));
    assert!(read(&format!("at start\n{}", deep.collect::<String>())).is_err());
    assert!(read(&"at start ".repeat(100_000)).is_err());
    let rounds = "  every 1 beat for 250 bars\n    one.low to off for 1/2 beat\n";
    let text = format!("prepare \"A\" as one on deck a\nat start\n{rounds}");
    assert_eq!(read(&text).unwrap().lines.len(), 2 + 1_000 * 4 + 1);
}
