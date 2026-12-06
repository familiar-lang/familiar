use super::escape;

#[test]
fn escape_writes_control_characters_but_tab_as_unicode_escapes() {
    assert_eq!(
        escape("a\u{1b}\t\n\r\u{7f}\u{9b}é"),
        "a\\u{1b}\t\\u{a}\\u{d}\\u{7f}\\u{9b}é"
    );
}
