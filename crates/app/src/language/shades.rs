//! How the text of a mix is shown.

use super::words::{deck_named, without_comment};
use engine::DeckId;
use std::ops::Range;

/// What a part of the text is, for showing it.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Shade {
    /// Of the grammar, which says nothing by itself.
    Word,
    /// A track, or what is said of it, on this deck.
    Track(DeckId),
    Note,
}

/// Which parts of each line of a mix to show differently. A name belongs to the deck it was last
/// prepared on.
pub(crate) fn shades(text: &[String]) -> Vec<Vec<(Range<usize>, Shade)>> {
    const WORDS: [&str; 13] = [
        "after", "at", "beat", "deck", "every", "for", "on", "over", "prepare", "snap", "start",
        "then", "to",
    ];
    let mut names = [None::<&str>; 2];
    let shade = |line| {
        let code: &str = without_comment(line);
        let mut shades = Vec::new();
        let mut rest = code;
        if let Some((song, deck)) = code.rsplit_once(" on deck ")
            && let Some(deck) = deck_named(deck.trim())
            && let Some(song) = song.strip_prefix("prepare ")
        {
            names[deck as usize] = song.split_whitespace().next();
            shades.push((0.."prepare".len(), Shade::Word));
            shades.push(("prepare ".len()..code.len(), Shade::Track(deck)));
            rest = "";
        }
        let mut words = rest.split_whitespace().peekable();
        while let Some(word) = words.next() {
            let start = word.as_ptr() as usize - line.as_ptr() as usize;
            let name = word.split('.').next().unwrap_or(word);
            let on = |deck: &DeckId| names[*deck as usize] == Some(name);
            // `play on` says something, and `on beat 3` does not.
            let is_value = word == "on" && words.peek() != Some(&"beat");
            // So does `beat` after a number.
            let is_unit = word == "beat" && words.peek().is_none_or(|next| WORDS.contains(next));
            if let Some(deck) = DeckId::ALL.into_iter().find(on) {
                shades.push((start..start + name.len(), Shade::Track(deck)));
            } else if WORDS.contains(&word) && !is_value && !is_unit {
                shades.push((start..start + word.len(), Shade::Word));
            }
        }
        if code.len() < line.len() {
            shades.push((code.len()..line.len(), Shade::Note));
        }
        shades
    };
    text.iter().map(String::as_str).map(shade).collect()
}
