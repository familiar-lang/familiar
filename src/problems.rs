use std::borrow::Cow;
use std::fmt;
use std::io::Write;

#[cfg(test)]
mod tests;

/// The exit code of a tool error.
pub(crate) const EXIT_CODE: u8 = 2;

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

    /// Writes `fam: ` and the escaped message to `err`, and returns the exit code even when the write fails.
    pub(crate) fn print(&self, err: &mut dyn Write) -> u8 {
        // Nowhere is left to report a failed write to stderr, and the exit code still says it failed.
        let _ = writeln!(err, "fam: {}", escape(&self.to_string()));
        EXIT_CODE
    }
}

impl fmt::Display for ToolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

/// Writes every control character but tab as `\u{...}`.
pub(crate) fn escape(text: &str) -> Cow<'_, str> {
    if !text.chars().any(is_escaped) {
        return Cow::Borrowed(text);
    }
    let mut escaped = String::with_capacity(text.len());
    for c in text.chars() {
        if is_escaped(c) {
            escaped.extend(c.escape_unicode());
        } else {
            escaped.push(c);
        }
    }
    Cow::Owned(escaped)
}

fn is_escaped(c: char) -> bool {
    c.is_control() && c != '\t'
}
