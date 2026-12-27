//! The names that a file gives to things. Each is introduced once, and means one thing from there on.

/// A song, as it was prepared.
#[derive(Clone, Debug)]
pub struct Song {
    pub name: String,
    /// Part of what its track is called.
    pub title: String,
    /// Which deck it is on, from 0.
    pub deck: usize,
    pub row: usize,
    /// Places in it, in seconds.
    pub marks: Vec<(String, f64)>,
}

#[derive(Debug, Default)]
pub(crate) struct Names {
    /// Which package each is, where it comes from, and what it is called here.
    packages: Vec<(usize, usize, String)>,
    pub(crate) songs: Vec<Song>,
}

/// What a name is of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Named {
    Package(usize),
    Song(usize),
}

impl Names {
    fn check_is_new(&self, name: &str) -> Result<(), String> {
        let songs = self.songs.iter().map(|song| (song.row, &song.name));
        let packages = self.packages.iter().map(|(_, row, name)| (*row, name));
        let mut all = songs.chain(packages);
        match all.find(|(_, own)| *own == name) {
            Some((row, _)) => Err(format!(
                "{name} is the name of something else, on line {}",
                row + 1
            )),
            None => Ok(()),
        }
    }

    pub(crate) fn import(&mut self, package: usize, name: &str, row: usize) -> Result<(), String> {
        let mut packages = self.packages.iter();
        if let Some((_, row, _)) = packages.find(|(own, ..)| *own == package) {
            return Err(format!("it is imported already, on line {}", row + 1));
        }
        self.check_is_new(name)?;
        self.packages.push((package, row, name.to_owned()));
        Ok(())
    }

    /// Returns which song it is.
    pub(crate) fn prepare(&mut self, song: Song) -> Result<usize, String> {
        self.check_is_new(&song.name)?;
        self.songs.push(song);
        Ok(self.songs.len() - 1)
    }

    /// Of a song that is on its deck.
    pub(crate) fn mark(&mut self, song: usize, name: &str, time: f64) -> Result<(), String> {
        let song = &mut self.songs[song];
        if song.marks.iter().any(|(own, _)| own == name) {
            return Err(format!("{} has a mark called {name} already", song.name));
        }
        song.marks.push((name.to_owned(), time));
        Ok(())
    }

    /// What has this name, if it is still there.
    pub(crate) fn find(&self, name: &str) -> Result<Named, String> {
        let mut packages = self.packages.iter();
        if let Some((package, ..)) = packages.find(|(.., own)| own == name) {
            return Ok(Named::Package(*package));
        }
        let song = self.songs.iter().position(|song| song.name == name);
        let song = song.ok_or_else(|| match self.all() {
            all if all.is_empty() => format!("nothing is called {name}"),
            all => format!("nothing is called {name}, only {all}"),
        })?;
        let deck = self.songs[song].deck;
        let mut later = self.songs[song + 1..].iter();
        match later.find(|later| later.deck == deck) {
            Some(later) => Err(format!(
                "{name} is gone from its deck since line {}",
                later.row + 1
            )),
            None => Ok(Named::Song(song)),
        }
    }

    /// Everything that can be named now.
    fn all(&self) -> String {
        let packages = self.packages.iter().map(|(.., name)| name.as_str());
        let songs = self.songs.iter().map(|song| song.name.as_str());
        let names = packages.chain(songs.filter(|name| self.find(name).is_ok()));
        names.collect::<Vec<_>>().join(", ")
    }

    /// A song that is on its deck, and where a mark in it is.
    pub(crate) fn place(&self, song: &str, mark: &str) -> Result<(usize, f64), String> {
        match self.find(song)? {
            Named::Package(_) => Err(format!("{song} is a package, not a song")),
            Named::Song(song) => Ok((song, self.time_of(song, mark)?)),
        }
    }

    pub(crate) fn time_of(&self, song: usize, mark: &str) -> Result<f64, String> {
        let Song { name, marks, .. } = &self.songs[song];
        let found = marks.iter().find(|(own, _)| own == mark);
        found.map(|(_, time)| *time).ok_or_else(|| {
            let marks = marks.iter().map(|(name, _)| name.as_str());
            match marks.collect::<Vec<_>>().join(", ") {
                none if none.is_empty() => format!(
                    "{name} has no mark called {mark}. Under its `prepare`, write such as: \
                     mark 2:43.7 as {mark}"
                ),
                marks => format!("{name} has no mark called {mark}, only {marks}"),
            }
        })
    }
}
