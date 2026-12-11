use super::{format, trim_comment};
use crate::syntax::{Step, TokenKind, Tree, parse};

/// The path each text is parsed at.
const PATH: &str = "source.fam";

/// Sources in the one format that between them hold every form `fam` reads and every place a comment can stand.
/// The gap test's time grows with the square of a source's length, so a new form goes in a new, small source.
pub(crate) const SOURCES: [&str; 3] = [
    "\
// The file.

// Says f.
private function f() -> String // one
// two
{ // three
    // four
    return // five

    // six
    return \"a\"
    return \"b\" // seven
    // eight
} // nine

// Says g.
function g()
{
    // ten
}

function h()
{}
// eleven
",
    "\
function p( // one
    // two
)
{}
",
    "\u{feff}// marked\nfunction m()\n{}\n",
];

/// What `regapped` may put between two tokens.
pub(crate) const GAPS: [&str; 10] = [
    "",
    " ",
    "\t ",
    "\n",
    "\r\n",
    "\n\n\n",
    " // c \r\n",
    "\n// c\n",
    "\n// c \t\n",
    "\n\n// c\r\r\n\n",
];

/// Whether `text` has no problem from parsing. When it has none, asserts the four properties of the one format:
///
/// - Formatting gives a text with no problem and the same program.
/// - Formatting that text again changes nothing.
/// - With other spaces between its tokens, `text` has the same program.
/// - With other spaces between its tokens, `text` has the same formatted text.
pub(crate) fn check(text: &str) -> bool {
    let parsed = parse(PATH, text);
    let Some(formatted) = format(&parsed) else {
        return false;
    };
    let program = program(&parsed.tree);
    assert_holds(&formatted, &program, &formatted);
    for respaced in respaced(&parsed.tree) {
        assert_holds(&respaced, &program, &formatted);
    }
    true
}

/// Asserts that `text` has no problem, and that its program is `expected` and its formatted text `formatted`.
fn assert_holds(text: &str, expected: &[Step], formatted: &str) {
    let parsed = parse(PATH, text);
    assert_eq!(program(&parsed.tree), expected, "the program of {text:?}");
    assert_eq!(
        format(&parsed).as_deref(),
        Some(formatted),
        "the formatted text of {text:?}"
    );
}

/// What a tree's source says: the steps of its walk without the spaces and the line breaks, and each comment without what the format drops at its end.
fn program(tree: &Tree) -> Vec<Step<'_>> {
    tree.walk()
        .filter_map(|step| match step {
            Step::Token(kind, _) if is_gap(kind) => None,
            Step::Token(TokenKind::Comment, text) => {
                Some(Step::Token(TokenKind::Comment, trim_comment(text)))
            }
            step => Some(step),
        })
        .collect()
}

/// Whether a token is a space or a line break, which the gaps between tokens are made of.
pub(super) fn is_gap(kind: TokenKind) -> bool {
    matches!(kind, TokenKind::Space | TokenKind::Newline)
}

/// The tree's tokens, each as its kind and its text.
pub(super) fn tokens(tree: &Tree) -> impl Iterator<Item = (TokenKind, &str)> {
    tree.walk().filter_map(|step| match step {
        Step::Token(kind, text) => Some((kind, text)),
        Step::Enter(_) | Step::Leave => None,
    })
}

/// The tree's text twice, with nothing and then with a space and a tab in place of the spaces between its tokens, line breaks included.
/// Two tokens that would read as something else side by side get one space. Nothing goes after a comment, since it would become part of it.
pub(super) fn respaced(tree: &Tree) -> [String; 2] {
    let mut texts = [String::new(), String::new()];
    let mut before = None;
    for token in tokens(tree).filter(|&(kind, _)| kind != TokenKind::Space) {
        if let Some(before) = before
            && !matches!(before, (TokenKind::Comment, _))
        {
            let apart = stay_apart(before, token);
            for (text, space) in texts.iter_mut().zip(["", " \t"]) {
                text.push_str(if apart { space } else { " " });
            }
        }
        for text in &mut texts {
            text.push_str(token.1);
        }
        before = Some(token);
    }
    texts
}

/// Whether two tokens side by side still read as those two.
fn stay_apart(first: (TokenKind, &str), second: (TokenKind, &str)) -> bool {
    let parsed = parse(PATH, &[first.1, second.1].concat());
    tokens(&parsed.tree).eq([first, second])
}

/// `text` with other gaps between its tokens. Each byte of `choices` is for what follows one token that isn't a space or a line break, in order.
/// The byte's remainder by one more than the length of `GAPS` picks: 0 keeps the gap, and `n` puts the `n`th of `GAPS` in its place. After a comment any pick but 0 puts one LF. With no byte left, every gap is kept.
pub(crate) fn regapped(text: &str, choices: &[u8]) -> String {
    let parsed = parse(PATH, text);
    let mut choices = choices.iter();
    let mut regapped = String::new();
    let mut keeps = true;
    for (kind, token) in tokens(&parsed.tree) {
        if is_gap(kind) {
            if keeps {
                regapped.push_str(token);
            }
            continue;
        }
        regapped.push_str(token);
        let gap = choices.next().and_then(|&choice| picked(choice));
        keeps = gap.is_none();
        if let Some(gap) = gap {
            regapped.push_str(if kind == TokenKind::Comment {
                "\n"
            } else {
                gap
            });
        }
    }
    regapped
}

/// The gap that `choice` picks, or `None` to keep the one the text has.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "the divisor is one more than the length of `GAPS`, so it is never 0"
)]
fn picked(choice: u8) -> Option<&'static str> {
    let pick = usize::from(choice) % (GAPS.len() + 1);
    GAPS.get(pick.checked_sub(1)?).copied()
}
