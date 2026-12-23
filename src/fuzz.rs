//! The entry points of the fuzz targets, which only the fuzz build has.

use crate::fmt::{self, properties};
use crate::{checker, problems, project, syntax};

/// Runs one file's bytes through decoding, parsing, the format check, the checker and rendering, as `fam check` does.
///
/// # Panics
///
/// Only when the tree doesn't print back the text, `Tree::check_ranges` fails, or the formatter finds a source with no problem from parsing that closes what it didn't open.
pub fn source(bytes: &[u8]) {
    let path = "fuzz.fam";
    let problems = match project::decode(path, bytes) {
        Ok(text) => {
            let parse = syntax::parse(path, text);
            assert_eq!(parse.tree.text(), text, "the tree prints back the text");
            parse.tree.check_ranges();
            fmt::check(text, &parse)
                .into_iter()
                .chain(checker::check(std::slice::from_ref(&parse), true))
                .chain(parse.problems)
                .collect()
        }
        Err(problem) => vec![*problem],
    };
    let report = problems::Report::new(problems);
    report.text();
    report.json();
}

/// Checks the formatter's properties on the one of `SOURCES` the first byte picks, counting round, with the gaps the other bytes pick. No bytes checks nothing.
///
/// # Panics
///
/// Only when one of the properties fails.
#[expect(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "`SOURCES` isn't empty"
)]
pub fn format(bytes: &[u8]) {
    let Some((&first, choices)) = bytes.split_first() else {
        return;
    };
    let source = properties::SOURCES[usize::from(first) % properties::SOURCES.len()];
    properties::check(&properties::regapped(source, choices));
}
