use std::fmt;

/// What is wrong with a line, and what to write instead.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    /// Where it is, counted from 0.
    pub row: usize,
    pub problem: String,
    line: String,
}

impl Error {
    pub fn new(text: &str, row: usize, problem: impl Into<String>) -> Self {
        Self {
            row,
            problem: problem.into(),
            line: text.lines().nth(row).unwrap_or_default().trim().to_owned(),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "line {}: {}: {}",
            self.row + 1,
            self.line,
            self.problem
        )
    }
}

impl std::error::Error for Error {}
