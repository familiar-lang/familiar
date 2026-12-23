use std::collections::BTreeMap;

use crate::problems::{Code, Problem, listed};
use crate::syntax::{NodeId, NodeKind, Parse, Token, TokenKind, Tree, Visit};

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

/// The types `fam` reads.
const TYPES: [Type; 3] = [Type::Bool, Type::Int, Type::String];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Type {
    Bool,
    Int,
    String,
}

impl Type {
    fn name(self) -> &'static str {
        match self {
            Type::Bool => "Bool",
            Type::Int => "Int",
            Type::String => "String",
        }
    }
}

/// What a function's first lines say to the code that calls it.
struct Signature {
    returns: Returns,
}

#[derive(Clone, Copy)]
enum Returns {
    Nothing,
    Type(Type),
    Hidden,
}

impl Signature {
    /// The problem is that of a type `fam` doesn't know, and stands only when every declaration is known.
    fn read(parse: &Parse, function: NodeId) -> (Self, Option<Problem>) {
        let tree = &parse.tree;
        let (returns, unknown) = match tree.child(function, NodeKind::ReturnType) {
            Some(node) => read_type(parse, node),
            None if may_hide_an_arrow(tree, function) => (Returns::Hidden, None),
            None => (Returns::Nothing, None),
        };
        (Self { returns }, unknown)
    }
}

/// What a problem hides is unknown, and a check that meets something unknown finds nothing wrong.
/// Takes the parses in any order. `all_read` says whether they are of every source of the project.
pub(crate) fn check(parses: &[Parse], all_read: bool) -> Vec<Problem> {
    let mut parses: Vec<&Parse> = parses.iter().collect();
    parses.sort_by(|a, b| a.path.cmp(&b.path));
    // A problem names the first function of a group, so only that one is kept, and none is searched for.
    let mut first: BTreeMap<(&str, Group), (usize, Function)> = BTreeMap::new();
    let mut first_called_by_name = BTreeMap::new();
    let mut problems = Vec::new();
    for (order, function) in parses.iter().copied().flat_map(functions).enumerate() {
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
    let all_known = all_read
        && parses.iter().all(|parse| {
            let tree = &parse.tree;
            let mut declarations = tree.children(tree.root()).iter();
            declarations.all(|&id| tree.function_word(id).is_some())
        });
    for parse in parses {
        for function in function_nodes(parse) {
            let (signature, unknown) = Signature::read(parse, function);
            problems.extend(unknown.filter(|_| all_known));
            problems.extend(check_body(parse, function, &signature));
        }
    }
    problems
}

/// `node` is a return type, and the problem is as for `Signature::read`.
fn read_type(parse: &Parse, node: NodeId) -> (Returns, Option<Problem>) {
    let tree = &parse.tree;
    let is_read = tree.child(node, NodeKind::Unread).is_none();
    let Some(name) = tree.type_name(node).filter(|_| is_read) else {
        return (Returns::Hidden, None);
    };
    if let Some(known) = TYPES.into_iter().find(|known| known.name() == name.text) {
        return (Returns::Type(known), None);
    }
    let reason = format!(
        "`fam` reads no type named `{{0}}` yet. It reads {}.",
        listed(&TYPES.map(Type::name), "and")
    );
    let problem = Problem::new(Code::UnknownName, parse.location(name), reason);
    (Returns::Hidden, Some(problem.naming(&name.text)))
}

/// Whether a function whose `->` wasn't read may have one: its `( )` isn't there or breaks off, text before its body was skipped, or its header lines hold an `->`.
fn may_hide_an_arrow(tree: &Tree, function: NodeId) -> bool {
    let closed = tree
        .child(function, NodeKind::Parameters)
        .is_some_and(|parameters| tree.closing(parameters, TokenKind::CloseParen).is_some());
    let children = tree.children(function).iter();
    let mut first_lines = children.take_while(|&&id| tree.kind(id) != NodeKind::Body);
    !closed
        || first_lines.any(|&id| match tree.kind(id) {
            NodeKind::Skipped => true,
            NodeKind::Unread => tree.holds(id, TokenKind::Arrow),
            _ => false,
        })
}

fn check_body(parse: &Parse, function: NodeId, signature: &Signature) -> Vec<Problem> {
    let tree = &parse.tree;
    let mut problems = Vec::new();
    let Some(body) = tree.child(function, NodeKind::Body) else {
        return problems;
    };
    for visit in tree.visits(body) {
        if let Visit::Leave(id) = visit
            && tree.kind(id) == NodeKind::Return
        {
            problems.extend(check_return(parse, id, signature.returns));
        }
    }
    // Any statement is a `return` or may hold one.
    if let Returns::Type(wanted) = signature.returns
        && tree.children(body).is_empty()
        && let Some(brace) = tree.closing(body, TokenKind::CloseBrace)
    {
        let reason = format!(
            "This function returns `{}`, and its body can end here without a `return`.",
            wanted.name()
        );
        problems.push(Problem::new(
            Code::MissingReturn,
            parse.location(brace),
            reason,
        ));
    }
    problems
}

fn check_return(parse: &Parse, id: NodeId, returns: Returns) -> Option<Problem> {
    let tree = &parse.tree;
    let value = match tree.children(id).first() {
        Some(&value) if tree.kind(value) == NodeKind::String => Some((value, Type::String)),
        Some(_) => return None,
        None => None,
    };
    let (place, reason) = match (returns, value) {
        (Returns::Type(wanted), None) => (
            id,
            format!(
                "This function returns `{}`, and this `return` has no value.",
                wanted.name()
            ),
        ),
        (Returns::Type(wanted), Some((value, found))) if found != wanted => (
            value,
            format!(
                "This function returns `{}`, and this is `{}`.",
                wanted.name(),
                found.name()
            ),
        ),
        (Returns::Nothing, Some((value, _))) => (
            value,
            "This function returns nothing, and this `return` has a value. A function's type goes after `->`."
                .to_owned(),
        ),
        _ => return None,
    };
    let location = parse.location(tree.first_token(place)?);
    Some(Problem::new(Code::WrongType, location, reason))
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
    function_nodes(parse).filter_map(|id| {
        Some(Function {
            parse,
            name: tree.function_name(id)?,
            private_in: tree.is_private(id).then(|| top_folder(&parse.path)),
            called_by_name: called_by_name(tree, id),
        })
    })
}

fn function_nodes(parse: &Parse) -> impl Iterator<Item = NodeId> {
    let tree = &parse.tree;
    let nodes = tree.children(tree.root()).iter().copied();
    nodes.filter(|&id| tree.kind(id) == NodeKind::Function)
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
