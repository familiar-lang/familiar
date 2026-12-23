use std::collections::BTreeMap;

use crate::problems::{Code, Problem, listed};
use crate::syntax::{NodeId, NodeKind, Parse, Token, TokenKind, Visit};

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

/// The built-in failures that have no fields, so each name alone may be a value.
const BUILT_IN_FAILURES: [&str; 4] = ["NotFound", "Conflict", "Unauthenticated", "Forbidden"];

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
    /// Whether the first lines may hold parameters that weren't read: they have no `( )`, no `)`, or skipped text after the `)`.
    broken: bool,
}

struct Parameter<'a> {
    /// `None` for a reserved word, and when no type follows, since the word may then be the type, as in `(String name)`.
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
    /// `unknown` gains the problems of types `fam` doesn't know, which stand only when every declaration is known.
    fn read(parse: &'a Parse, function: NodeId, unknown: &mut Vec<Problem>) -> Self {
        let tree = &parse.tree;
        let mut parameters = Vec::new();
        let list = tree.child(function, NodeKind::Parameters);
        for &id in list.into_iter().flat_map(|list| tree.children(list)) {
            let has_type =
                tree.type_name(id).is_some() || tree.child(id, NodeKind::Unread).is_some();
            parameters.push(Parameter {
                name: tree.name(id).filter(|_| has_type),
                kind: read_type(parse, id, unknown),
            });
        }
        let children = tree.children(function).iter();
        let mut first_lines = children.take_while(|&&id| tree.kind(id) != NodeKind::Body);
        let closing = list.and_then(|list| tree.closing(list, TokenKind::CloseParen));
        let broken = closing.is_none() || first_lines.any(|&id| tree.kind(id) == NodeKind::Skipped);
        let header_lines = tree.child(function, NodeKind::Unread);
        let returns = match tree.child(function, NodeKind::ReturnType) {
            Some(id) => read_type(parse, id, unknown).map_or(Returns::Hidden, Returns::Type),
            // The `->` may be in the text that wasn't read.
            None if broken || header_lines.is_some_and(|id| tree.holds(id, TokenKind::Arrow)) => {
                Returns::Hidden
            }
            None => Returns::Nothing,
        };
        Self {
            parameters,
            returns,
            broken,
        }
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
        let tree = &parse.tree;
        let nodes = tree.children(tree.root()).iter().copied();
        for id in nodes.filter(|&id| tree.kind(id) == NodeKind::Function) {
            functions.push(Function {
                parse,
                id,
                signature: Signature::read(parse, id, &mut unknown_types),
            });
        }
    }
    let all_known = all_read
        && parses.iter().all(|parse| {
            let tree = &parse.tree;
            let mut declarations = tree.children(tree.root()).iter();
            declarations.all(|&id| tree.function_word(id).is_some())
        });
    let mut problems = if all_known { unknown_types } else { Vec::new() };
    // A problem names the first function of a group, so only that one is kept, and none is searched for.
    let mut first: BTreeMap<(&str, Group), (usize, &Parse, &Token)> = BTreeMap::new();
    let mut first_called_by_name = BTreeMap::new();
    for (order, function) in functions.iter().enumerate() {
        let parse = function.parse;
        let Some(token) = parse.tree.function_name(function.id) else {
            continue;
        };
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
    for function in &functions {
        problems.extend(check_names(function));
        problems.extend(check_body(function, all_known));
    }
    problems
}

/// The type of a parameter or a return type. `unknown` gains the problem of one that `fam` doesn't know.
fn read_type(parse: &Parse, id: NodeId, unknown: &mut Vec<Problem>) -> Option<Type> {
    let tree = &parse.tree;
    if tree.child(id, NodeKind::Unread).is_some() {
        return None;
    }
    let name = tree.type_name(id)?;
    let known = TYPES.into_iter().find(|known| known.name() == name.text);
    if known.is_none() {
        let reason = format!(
            "`fam` reads no type named `{{0}}` yet. It reads {}.",
            listed(&TYPES.map(Type::name), "and")
        );
        let problem = Problem::new(Code::UnknownName, parse.location(name), reason);
        unknown.push(problem.naming(&name.text));
    }
    known
}

fn check_names(function: &Function) -> impl Iterator<Item = Problem> {
    let parse = function.parse;
    let parameters = function.signature.parameters.iter();
    parameters
        .filter_map(|parameter| parameter.name)
        .chain(parse.tree.function_name(function.id))
        .filter_map(|name| check_style(parse, name))
}

/// `all_known` says whether every declaration of the project is known.
fn check_body(function: &Function, all_known: bool) -> Vec<Problem> {
    let (parse, signature) = (function.parse, &function.signature);
    let tree = &parse.tree;
    let mut problems = Vec::new();
    let Some(node) = tree.child(function.id, NodeKind::Body) else {
        return problems;
    };
    let mut body = Body::new(parse, signature, all_known);
    for &statement in tree.children(node) {
        for visit in tree.visits(statement) {
            match visit {
                Visit::Enter(id) => body.enter(id),
                Visit::Leave(id) => problems.extend(body.leave(id, statement)),
            }
        }
    }
    let unknown = body.unknown_names.iter();
    problems.extend(unknown.map(|name| unknown_name(parse, name)));
    // Any statement is a `return` or may hold one.
    if let Returns::Type(wanted) = signature.returns
        && tree.children(node).is_empty()
        && let Some(brace) = tree.closing(node, TokenKind::CloseBrace)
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

/// What the check of one body needs. It judges each node once, as the walk leaves it.
struct Body<'a> {
    parse: &'a Parse,
    signature: &'a Signature<'a>,
    /// The names in scope, each with its type, or `None` when that is unknown.
    names: BTreeMap<&'a str, Option<Type>>,
    /// Reported when the body ends.
    unknown_names: Vec<&'a Token>,
    /// Whether text that wasn't read may declare any name: another declaration, the first lines or a statement above.
    may_declare_any: bool,
    /// How many `Unread` nodes the walk is in. Nothing in one is judged.
    open_unread: usize,
}

impl<'a> Body<'a> {
    fn new(parse: &'a Parse, signature: &'a Signature<'a>, all_known: bool) -> Self {
        let mut names = BTreeMap::new();
        // Of two parameters with one name, the later one holds.
        for parameter in &signature.parameters {
            if let Some(name) = parameter.name {
                names.insert(name.text.as_str(), parameter.kind);
            }
        }
        Self {
            parse,
            signature,
            names,
            unknown_names: Vec::new(),
            may_declare_any: !all_known || signature.broken,
            open_unread: 0,
        }
    }

    #[expect(
        clippy::arithmetic_side_effects,
        reason = "the open nodes are at most the tree's nodes"
    )]
    fn enter(&mut self, id: NodeId) {
        if self.parse.tree.kind(id) == NodeKind::Unread {
            self.open_unread += 1;
        }
    }

    /// `statement` is the one the walk is in, or the node itself.
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "the walk leaves only a node it entered"
    )]
    fn leave(&mut self, id: NodeId, statement: NodeId) -> Option<Problem> {
        let tree = &self.parse.tree;
        let kind = tree.kind(id);
        if kind == NodeKind::Unread {
            self.open_unread -= 1;
        }
        if self.open_unread > 0 {
            return None;
        }
        match kind {
            NodeKind::Return => return self.check_return(id),
            NodeKind::Name => {
                let name = tree.name(id)?;
                if !self.may_declare_any && !self.names.contains_key(name.text.as_str()) {
                    self.unknown_names.push(name);
                }
            }
            // An expression that ends on its line holds no statement, so it declares nothing.
            NodeKind::Unread | NodeKind::Skipped if id == statement || !tree.is_on_one_line(id) => {
                self.may_declare_any = true;
            }
            _ => {}
        }
        None
    }

    fn check_return(&self, id: NodeId) -> Option<Problem> {
        let tree = &self.parse.tree;
        let value = tree.children(id).first().copied();
        let found = match value.map(|value| tree.kind(value)) {
            Some(NodeKind::String) => Some(Type::String),
            Some(NodeKind::Int) => Some(Type::Int),
            Some(NodeKind::Bool) => Some(Type::Bool),
            Some(NodeKind::Name) => {
                let name = tree.name(value?)?;
                self.names.get(name.text.as_str()).copied().flatten()
            }
            Some(_) => return None,
            None => None,
        };
        let reason = match (self.signature.returns, value, found) {
            (Returns::Type(wanted), None, _) => format!(
                "This function returns `{}`, and this `return` has no value.",
                wanted.name()
            ),
            (Returns::Type(wanted), _, Some(found)) if found != wanted => format!(
                "This function returns `{}`, and this is `{}`.",
                wanted.name(),
                found.name()
            ),
            (Returns::Nothing, Some(_), _) => {
                "This function returns nothing, and this `return` has a value. A function's type goes after `->`."
                    .to_owned()
            }
            _ => return None,
        };
        let start = tree.first_token(value.unwrap_or(id))?;
        let location = self.parse.location(start);
        Some(Problem::new(Code::WrongType, location, reason))
    }
}

/// The problem of a name that no parameter or local has.
fn unknown_name(parse: &Parse, name: &Token) -> Problem {
    let text = name.text.as_str();
    let location = parse.location(name);
    if BUILT_IN_FAILURES.contains(&text) {
        let reason = format!("`{text}` is built in, and `fam` doesn't read it yet.");
        return Problem::new(Code::UnknownName, location, reason);
    }
    let reason = "No parameter or local is named `{0}` here. `let` declares a local.";
    Problem::new(Code::UnknownName, location, reason).naming(text)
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
