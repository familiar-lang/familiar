use std::fmt;
use std::io::Write;

#[cfg(test)]
mod tests;

/// The exit code of a tool error.
const EXIT_CODE: u8 = 2;

/// `fam` couldn't do what was asked. The message says what to do next.
#[derive(Debug)]
pub(crate) struct ToolError {
    message: String,
}

impl ToolError {
    pub(crate) fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }

    /// Writes the error to `err` as one line, and returns the exit code even when the write fails.
    pub(crate) fn print(&self, err: &mut dyn Write) -> u8 {
        // Nowhere is left to report a failed write to stderr, and the exit code still says it failed.
        let _ = writeln!(err, "{self}");
        EXIT_CODE
    }
}

/// `fam: ` and the escaped message.
impl fmt::Display for ToolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "fam: {}", escape(&self.message))
    }
}

/// Writes every control character but tab as `\u{...}`.
fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_control() && c != '\t' {
            escaped.extend(c.escape_unicode());
        } else {
            escaped.push(c);
        }
    }
    escaped
}
