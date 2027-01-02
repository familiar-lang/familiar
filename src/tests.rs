#[path = "../tests/fam/files.rs"]
pub(crate) mod files;
pub(crate) mod schema;

use crate::problems::Position;
use crate::project::LANGUAGE_VERSION;

pub(crate) const PATH: &str = "test.fam";

/// Without its line break.
pub(crate) fn language_line() -> String {
    format!("language {LANGUAGE_VERSION}")
}

pub(crate) fn at(line: usize, column: usize) -> Position {
    Position::new(line, column)
}
