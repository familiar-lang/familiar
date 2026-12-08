use strum::IntoEnumIterator;

use super::lexer::{TokenKind, lex};
use super::{NodeKind, Start, declaration_start, parse};

/// A description comment and one function that returns a string.
const HELLO: &str =
    "// Says hello.\nfunction hello() -> String\n{\n    return \"Hello, world!\"\n}\n";

/// Texts that a lexer or a parser could get wrong: line breaks, a byte order mark, open strings and comments, controls.
pub(super) const INPUTS: [&str; 10] = [
    "",
    HELLO,
    "a\r\nb",
    "\tx",
    "\u{feff}// c",
    "\"open",
    "/* open",
    "'it\\'s",
    "\u{1b}é",
    "a\u{feff}b",
];

/// A text that holds every kind of token, and `é`.
const SAMPLE: &str = "\u{feff}// Says hello.\r\nfunction hello() -> String\n{\n\treturn \"Hello, é\";\n}\n/* a\n*/ x === 'c' _1\n\"open";

#[test]
fn the_sample_holds_every_kind_of_token() {
    let kinds: Vec<_> = lex(SAMPLE).iter().map(|token| token.kind).collect();
    for kind in TokenKind::iter() {
        assert!(kinds.contains(&kind), "the sample holds no {kind:?}");
    }
}

#[test]
fn declaration_start_reads_a_keyword_then_a_name_or_string() {
    for keyword in [
        "type", "data", "enum", "const", "external", "provide", "function", "api", "test",
    ] {
        assert_eq!(
            declaration_start(&format!("{keyword} x")),
            Start::Strong,
            "{keyword:?}"
        );
    }
    for (line, start) in [
        ("function f()", Start::Strong),
        ("  private function f", Start::Strong),
        ("test \"a name\"", Start::Strong),
        ("function \"open", Start::Strong),
        ("export function f", Start::Strong),
        ("export private function f", Start::Strong),
        ("private export function f", Start::Strong),
        ("\t export\tfunction \tf", Start::Strong),
        ("function\"a\"", Start::Strong),
        ("function (", Start::Keyword),
        ("type", Start::Keyword),
        ("function 'a'", Start::Keyword),
        ("export function (", Start::Keyword),
        ("function(x)", Start::Keyword),
        ("function_f", Start::Keyword),
        ("function 1", Start::Keyword),
        ("functioné f", Start::Keyword),
        ("function é", Start::Keyword),
        ("/* x */ function f", Start::None),
        ("private x", Start::None),
        ("export x", Start::None),
        ("let x", Start::None),
        ("// function f", Start::None),
        ("functions f", Start::None),
        ("exportfunction f", Start::None),
        ("function1 f", Start::None),
        ("export export function f", Start::None),
        ("private private function f", Start::None),
        ("export private export function f", Start::None),
        ("\u{feff}function f", Start::None),
    ] {
        assert_eq!(declaration_start(line), start, "{line:?}");
    }
}

#[test]
fn parsing_any_prefix_never_fails_and_prints_back_exactly() {
    let prefixes = SAMPLE
        .char_indices()
        .map(|(end, _)| end)
        .chain([SAMPLE.len()])
        .map(|end| SAMPLE.get(..end).unwrap());
    for text in prefixes.chain(INPUTS) {
        let tree = parse(text).tree;
        tree.check_ranges();
        let root = tree.root();
        assert_eq!(tree.kind(root), NodeKind::File, "{text:?}");
        assert!(tree.children(root).is_empty(), "{text:?}");
        assert_eq!(tree.text(), text);
        assert_eq!(tree.text_of(root), text);
    }
}
