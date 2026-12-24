#[path = "../tests/fam/files.rs"]
pub(crate) mod files;

use crate::project::LANGUAGE_VERSION;

/// Without its line break.
pub(crate) fn language_line() -> String {
    format!("language {LANGUAGE_VERSION}")
}
