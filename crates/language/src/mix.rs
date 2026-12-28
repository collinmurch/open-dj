use crate::{
    Error, Grammar, Line, Song,
    plan::plan,
    read::{Shades, read},
};

#[derive(Debug)]
pub struct Mix {
    pub songs: Vec<Song>,
    pub lines: Vec<Line>,
    pub shades: Shades,
}

impl Mix {
    pub fn read(text: &str, grammar: &Grammar) -> Result<Self, Error> {
        let (songs, blocks, shades) = read(text, grammar)?;
        let lines = plan(&blocks, &songs, grammar)
            .map_err(|(row, problem)| Error::new(text, row, problem))?;
        Ok(Self {
            songs,
            lines,
            shades,
        })
    }
}
