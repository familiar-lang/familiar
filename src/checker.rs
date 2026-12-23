use std::collections::BTreeMap;

use crate::problems::{Code, Problem};
use crate::syntax::{NodeId, NodeKind, Parse, Token, TokenKind, Tree};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy)]
struct Function<'a> {
    parse: &'a Parse,
    name: &'a Token,
    /// The one top folder that can call it, or `None` when every folder can.
    private_in: Option<&'a str>,
    called_by_name: bool,
}

/// Some of the functions of one name.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Group<'a> {
    All,
    Visible,
    /// The `private` ones of one top folder.
    PrivateIn(&'a str),
}

/// Takes the parses in any order.
pub(crate) fn check(parses: &[Parse]) -> Vec<Problem> {
    let mut parses: Vec<&Parse> = parses.iter().collect();
    parses.sort_by(|a, b| a.path.cmp(&b.path));
    // A problem names the first function of a group, so only that one is kept, and none is searched for.
    let mut first: BTreeMap<(&str, Group), (usize, Function)> = BTreeMap::new();
    let mut first_called_by_name = BTreeMap::new();
    let mut problems = Vec::new();
    for (order, function) in parses.into_iter().flat_map(functions).enumerate() {
        problems.extend(check_style(function.parse, function.name));
        let name = function.name.text.as_str();
        // For each function in these two groups, one folder can call both it and this one.
        let (own, other) = match function.private_in {
            Some(folder) => (Group::PrivateIn(folder), Group::Visible),
            None => (Group::Visible, Group::All),
        };
        let clashing = if function.called_by_name {
            &first
        } else {
            &first_called_by_name
        };
        let clash = [own, other]
            .into_iter()
            .filter_map(|group| clashing.get(&(name, group)))
            .min_by_key(|&&(order, _)| order);
        if let Some(&(_, earlier)) = clash {
            let reason =
                "Another function is named `{0}`, and a function called by name can't share it.";
            let location = function.parse.location(function.name);
            problems.push(
                Problem::new(Code::NameClash, location, reason)
                    .naming(name)
                    .seeing(earlier.parse.location(earlier.name)),
            );
        }
        for group in [own, Group::All] {
            first.entry((name, group)).or_insert((order, function));
            if function.called_by_name {
                first_called_by_name
                    .entry((name, group))
                    .or_insert((order, function));
            }
        }
    }
    problems
}

/// For a name that is to be `camelCase`.
fn check_style(parse: &Parse, name: &Token) -> Option<Problem> {
    let text = name.text.as_str();
    if text.starts_with(|c: char| c.is_ascii_lowercase())
        && text.bytes().all(|byte| byte.is_ascii_alphanumeric())
    {
        return None;
    }
    let reason = "`{0}` isn't `camelCase`, which is a lowercase ASCII letter, then ASCII letters and digits.";
    Some(Problem::new(Code::NameStyle, parse.location(name), reason).naming(text))
}

/// Those whose name can be read, in the order of the text.
fn functions(parse: &Parse) -> impl Iterator<Item = Function<'_>> {
    let tree = &parse.tree;
    let nodes = tree.children(tree.root()).iter().copied();
    nodes
        .filter(|&id| tree.kind(id) == NodeKind::Function)
        .filter_map(|id| {
            Some(Function {
                parse,
                name: tree.function_name(id)?,
                private_in: tree.is_private(id).then(|| top_folder(&parse.path)),
                called_by_name: called_by_name(tree, id),
            })
        })
}

/// Empty for a source directly in the project folder.
fn top_folder(path: &str) -> &str {
    path.split_once('/').map_or("", |(folder, _)| folder)
}

/// Whether the function is known to be called by name: its `( )` is closed and holds nothing. Any other may be a dot function.
fn called_by_name(tree: &Tree, function: NodeId) -> bool {
    tree.child(function, NodeKind::Parameters)
        .is_some_and(|parameters| {
            tree.children(parameters).is_empty()
                && tree.closing(parameters, TokenKind::CloseParen).is_some()
        })
}
