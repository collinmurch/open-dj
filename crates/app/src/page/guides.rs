//! The lines down the text of a mix that show how far each block goes.

use std::ops::Range;

/// At which columns each row has one. `columns` are where the rows start, or `None` for empty ones, and
/// `under` the rows that are under each.
pub(crate) fn guides<'a>(
    columns: &[Option<usize>],
    under: impl Iterator<Item = &'a Range<usize>>,
) -> Vec<Vec<usize>> {
    let mut guides = vec![Vec::new(); columns.len()];
    for (column, under) in columns.iter().zip(under) {
        let Some(column) = *column else { continue };
        let is_in = |row: usize| columns[row].is_some_and(|other| other > column);
        // What is written after a block is not in it, but an empty row between two of its lines is.
        let end = under.clone().rfind(|row| is_in(*row));
        for row in under.start..end.map_or(under.start, |end| end + 1) {
            if is_in(row) || columns[row].is_none() {
                guides[row].push(column);
            }
        }
    }
    guides
}
