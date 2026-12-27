//! Lines, their words, and what is indented under what.

use crate::Error;
use std::{iter::Peekable, ops::Range};

/// Deeper than anything goes, so that whatever is in a file, reading it takes little room.
const DEEPEST: usize = 8;

#[derive(Debug)]
pub(crate) struct Node<'a> {
    /// Counted from 0.
    pub(crate) row: usize,
    pub(crate) words: Vec<Word<'a>>,
    pub(crate) under: Vec<Node<'a>>,
}

/// A word, something in quotes with its quotes, or a comma.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Word<'a> {
    pub(crate) text: &'a str,
    /// Where it is in its line, in bytes.
    pub(crate) range: Range<usize>,
}

struct Row<'a> {
    number: usize,
    indent: usize,
    words: Vec<Word<'a>>,
}

/// Every line that says something.
pub(crate) fn tree(text: &str) -> Result<Vec<Node<'_>>, Error> {
    let mut rows = Vec::new();
    for (number, line) in text.lines().enumerate() {
        let words = words(line).map_err(|problem| Error::new(text, number, problem))?;
        if let Some(first) = words.first() {
            rows.push(Row {
                number,
                indent: line[..first.range.start].matches(' ').count(),
                words,
            });
        }
    }
    let wrong = |row, problem: &str| Error::new(text, row, problem);
    if let Some(first) = rows.first().filter(|row| row.indent > 0) {
        return Err(wrong(first.number, "the first line starts at the left"));
    }
    let mut rows = rows.into_iter().peekable();
    let nodes = beside(&mut rows, 0, 0, &wrong)?;
    Ok(nodes)
}

/// Lines side by side, so many spaces in, each with those under it.
fn beside<'a>(
    rows: &mut Peekable<impl Iterator<Item = Row<'a>>>,
    indent: usize,
    depth: usize,
    wrong: &dyn Fn(usize, &str) -> Error,
) -> Result<Vec<Node<'a>>, Error> {
    let mut nodes = Vec::<Node<'_>>::new();
    while let Some(next) = rows.peek() {
        if next.indent < indent {
            break;
        }
        if next.indent > indent {
            // The first line has nothing over it, and is this far in.
            let over = nodes.last_mut().expect("the first is at the indent");
            if depth == DEEPEST {
                return Err(wrong(next.number, "nothing goes as far in as this"));
            }
            let (deeper, row) = (next.indent, next.number);
            // What is left is less far in than the lines before it, but not as far out as those over them.
            if !over.under.is_empty() {
                return Err(wrong(row, "it is not indented like the lines beside it"));
            }
            over.under = beside(rows, deeper, depth + 1, wrong)?;
            continue;
        }
        let row = rows.next().expect("it is there");
        nodes.push(Node {
            row: row.number,
            words: row.words,
            under: Vec::new(),
        });
    }
    Ok(nodes)
}

/// The words of a line, up to a `#` that starts one.
pub(crate) fn words(line: &str) -> Result<Vec<Word<'_>>, String> {
    let line = line.trim_end();
    let mut words = Vec::new();
    // Some editors start a file with a mark that is not to be seen.
    let mut at = line.len() - line.trim_start_matches('\u{feff}').len();
    while let Some(next) = line[at..].chars().next() {
        let rest = &line[at..];
        let length = match next {
            ' ' => {
                at += 1;
                continue;
            }
            '#' if line[..at].ends_with([' ', '\u{feff}']) || at == 0 => break,
            ',' => 1,
            '"' => {
                let end = rest[1..].find('"');
                end.ok_or("it has a quote that never ends")? + 2
            }
            _ => {
                let end = rest.find(|c: char| " ,\"".contains(c) || c.is_whitespace());
                end.unwrap_or(rest.len())
            }
        };
        if length == 0 {
            return Err("only spaces go before and between words, not tabs".into());
        }
        words.push(Word {
            text: &rest[..length],
            range: at..at + length,
        });
        at += length;
    }
    let touching = words.windows(2).find(|pair| {
        let is_apart = pair[0].range.end < pair[1].range.start;
        !is_apart && pair[1].text != "," && pair[0].text != ","
    });
    match touching {
        Some(pair) => Err(format!("a space goes before {}", pair[1].text)),
        None => Ok(words),
    }
}
