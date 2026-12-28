//! The lines in a mix's text that show how far each block goes.

use std::ops::Range;

/// The columns of each row's guides. `columns` are the rows' indents, or `None` for empty ones, and
/// `under` the rows under each.
pub(crate) fn guides<'a>(
    columns: &[Option<usize>],
    under: impl Iterator<Item = &'a Range<usize>>,
) -> Vec<Vec<usize>> {
    let mut guides = vec![Vec::new(); columns.len()];
    for (column, under) in columns.iter().zip(under) {
        let Some(column) = *column else { continue };
        let is_in = |row: usize| columns[row].is_some_and(|other| other > column);
        // Rows after a block are not in it, but empty rows between its lines are.
        let end = under.clone().rfind(|row| is_in(*row));
        for row in under.start..end.map_or(under.start, |end| end + 1) {
            if is_in(row) || columns[row].is_none() {
                guides[row].push(column);
            }
        }
    }
    guides
}
