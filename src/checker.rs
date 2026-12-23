use std::collections::BTreeMap;

use crate::problems::{Code, Problem, listed};
use crate::syntax::{NodeId, NodeKind, Parse, Token, TokenKind, Tree, Visit};

#[cfg(test)]
mod tests;

struct Function<'a> {
    parse: &'a Parse,
    id: NodeId,
    signature: Signature<'a>,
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

struct Signature<'a> {
    parameters: Vec<Parameter<'a>>,
    returns: Returns,
}

struct Parameter<'a> {
    /// `None` for a reserved word too.
    name: Option<&'a Token>,
    kind: Option<Type>,
}

#[derive(Clone, Copy)]
enum Returns {
    Nothing,
    Type(Type),
    Hidden,
}

impl<'a> Signature<'a> {
    /// The problems are those of types `fam` doesn't know, and stand only when every declaration is known.
    fn read(parse: &'a Parse, function: NodeId) -> (Self, Vec<Problem>) {
        let tree = &parse.tree;
        let mut unknown = Vec::new();
        let mut parameters = Vec::new();
        let list = tree.child(function, NodeKind::Parameters);
        for &id in list.into_iter().flat_map(|list| tree.children(list)) {
            let (kind, problem) = read_type(parse, id);
            unknown.extend(problem);
            // With no type after it, the word may be the type itself, as in `(String name)`.
            let has_type =
                tree.type_name(id).is_some() || tree.child(id, NodeKind::Unread).is_some();
            let name = tree.name(id).filter(|_| has_type);
            parameters.push(Parameter { name, kind });
        }
        let returns = match tree.child(function, NodeKind::ReturnType) {
            Some(id) => {
                let (kind, problem) = read_type(parse, id);
                unknown.extend(problem);
                kind.map_or(Returns::Hidden, Returns::Type)
            }
            None if may_hide_an_arrow(tree, function) => Returns::Hidden,
            None => Returns::Nothing,
        };
        let signature = Self {
            parameters,
            returns,
        };
        (signature, unknown)
    }
}

/// What a problem hides is unknown, and a check that meets something unknown finds nothing wrong.
/// Takes the parses in any order. `all_read` says whether they are of every source of the project.
pub(crate) fn check(parses: &[Parse], all_read: bool) -> Vec<Problem> {
    let mut parses: Vec<&Parse> = parses.iter().collect();
    parses.sort_by(|a, b| a.path.cmp(&b.path));
    let mut functions = Vec::new();
    let mut unknown_types = Vec::new();
    for &parse in &parses {
        for id in function_nodes(parse) {
            let (signature, unknown) = Signature::read(parse, id);
            unknown_types.extend(unknown);
            functions.push(Function {
                parse,
                id,
                signature,
            });
        }
    }
    // A problem names the first function of a group, so only that one is kept, and none is searched for.
    let mut first: BTreeMap<(&str, Group), (usize, &Parse, &Token)> = BTreeMap::new();
    let mut first_called_by_name = BTreeMap::new();
    let mut problems = Vec::new();
    for (order, function) in functions.iter().enumerate() {
        let parse = function.parse;
        let parameters = function.signature.parameters.iter();
        let names = parameters.filter_map(|parameter| parameter.name);
        problems.extend(names.filter_map(|name| check_style(parse, name)));
        let Some(token) = parse.tree.function_name(function.id) else {
            continue;
        };
        problems.extend(check_style(parse, token));
        let name = token.text.as_str();
        // For each function in these two groups, one folder can call both it and this one.
        let (own, other) = if parse.tree.is_private(function.id) {
            (Group::PrivateIn(top_folder(&parse.path)), Group::Visible)
        } else {
            (Group::Visible, Group::All)
        };
        let called_by_name = called_by_name(function);
        let clashing = if called_by_name {
            &first
        } else {
            &first_called_by_name
        };
        let clash = [own, other]
            .into_iter()
            .filter_map(|group| clashing.get(&(name, group)))
            .min_by_key(|&&(order, ..)| order);
        if let Some(&(_, earlier_parse, earlier)) = clash {
            let reason =
                "Another function is named `{0}`, and a function called by name can't share it.";
            problems.push(
                Problem::new(Code::NameClash, parse.location(token), reason)
                    .naming(name)
                    .seeing(earlier_parse.location(earlier)),
            );
        }
        for group in [own, Group::All] {
            first.entry((name, group)).or_insert((order, parse, token));
            if called_by_name {
                first_called_by_name
                    .entry((name, group))
                    .or_insert((order, parse, token));
            }
        }
    }
    let all_known = all_read
        && parses.iter().all(|parse| {
            let tree = &parse.tree;
            let mut declarations = tree.children(tree.root()).iter();
            declarations.all(|&id| tree.function_word(id).is_some())
        });
    if all_known {
        problems.extend(unknown_types);
    }
    for function in &functions {
        problems.extend(check_body(function));
    }
    problems
}

/// The type of a parameter or a return type.
fn read_type(parse: &Parse, id: NodeId) -> (Option<Type>, Option<Problem>) {
    let tree = &parse.tree;
    let unread = tree.child(id, NodeKind::Unread);
    let (Some(name), None) = (tree.type_name(id), unread) else {
        return (None, None);
    };
    let known = TYPES.into_iter().find(|known| known.name() == name.text);
    if known.is_some() {
        return (known, None);
    }
    let reason = format!(
        "`fam` reads no type named `{{0}}` yet. It reads {}.",
        listed(&TYPES.map(Type::name), "and")
    );
    let problem = Problem::new(Code::UnknownName, parse.location(name), reason);
    (None, Some(problem.naming(&name.text)))
}

/// For a function whose `->` wasn't read. When it has a body after a `( )` that breaks off, the text before the body was skipped.
fn may_hide_an_arrow(tree: &Tree, function: NodeId) -> bool {
    let children = tree.children(function).iter();
    let mut first_lines = children.take_while(|&&id| tree.kind(id) != NodeKind::Body);
    tree.child(function, NodeKind::Parameters).is_none()
        || first_lines
            .any(|&id| tree.kind(id) == NodeKind::Skipped || tree.holds(id, TokenKind::Arrow))
}

fn check_body(function: &Function) -> Vec<Problem> {
    let (parse, returns) = (function.parse, function.signature.returns);
    let tree = &parse.tree;
    let mut problems = Vec::new();
    let Some(body) = tree.child(function.id, NodeKind::Body) else {
        return problems;
    };
    for visit in tree.visits(body) {
        if let Visit::Leave(id) = visit
            && tree.kind(id) == NodeKind::Return
        {
            problems.extend(check_return(parse, id, returns));
        }
    }
    // Any statement is a `return` or may hold one.
    if let Returns::Type(wanted) = returns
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
    let value = tree.children(id).first().copied();
    let found = match value.map(|value| tree.kind(value)) {
        Some(NodeKind::String) => Some(Type::String),
        Some(_) => return None,
        None => None,
    };
    let reason = match (returns, found) {
        (Returns::Type(wanted), None) => format!(
            "This function returns `{}`, and this `return` has no value.",
            wanted.name()
        ),
        (Returns::Type(wanted), Some(found)) if found != wanted => format!(
            "This function returns `{}`, and this is `{}`.",
            wanted.name(),
            found.name()
        ),
        (Returns::Nothing, Some(_)) => {
            "This function returns nothing, and this `return` has a value. A function's type goes after `->`."
                .to_owned()
        }
        _ => return None,
    };
    let location = parse.location(tree.first_token(value.unwrap_or(id))?);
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

fn function_nodes(parse: &Parse) -> impl Iterator<Item = NodeId> {
    let tree = &parse.tree;
    let nodes = tree.children(tree.root()).iter().copied();
    nodes.filter(|&id| tree.kind(id) == NodeKind::Function)
}

/// Empty for a source directly in the project folder.
fn top_folder(path: &str) -> &str {
    path.split_once('/').map_or("", |(folder, _)| folder)
}

/// Whether the function is known to be called by name: its first parameter is of a type `fam` reads, or its `( )` is closed and holds nothing. Any other may be a dot function.
fn called_by_name(function: &Function) -> bool {
    if let Some(first) = function.signature.parameters.first() {
        return first.kind.is_some();
    }
    let tree = &function.parse.tree;
    tree.child(function.id, NodeKind::Parameters)
        .is_some_and(|list| tree.closing(list, TokenKind::CloseParen).is_some())
}
