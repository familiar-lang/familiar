use std::collections::BTreeMap;

use crate::problems::{Code, Problem, counted, listed};
use crate::syntax::{NodeId, NodeKind, Parse, Token, TokenKind, Visit};

#[cfg(test)]
mod tests;

struct Function<'a> {
    parse: &'a Parse,
    id: NodeId,
    signature: Signature<'a>,
}

/// The project's functions by name, each with the token of its name. `None` when no call to the name can be judged: two functions have it, or its one function may have parameters that weren't read.
type Functions<'a> = BTreeMap<&'a str, Option<(&'a Function<'a>, &'a Token)>>;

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

const BUILT_IN_FAILURES: [&str; 4] = ["NotFound", "Conflict", "Unauthenticated", "Forbidden"];

const BUILT_IN_FUNCTIONS: [&str; 3] = ["min", "max", "abs"];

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
    let mut by_name = Functions::new();
    for (order, function) in functions.iter().enumerate() {
        let parse = function.parse;
        let Some(token) = parse.tree.function_name(function.id) else {
            continue;
        };
        let name = token.text.as_str();
        by_name
            .entry(name)
            .and_modify(|only| *only = None)
            .or_insert((!function.signature.broken).then_some((function, token)));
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
        problems.extend(check_body(function, &by_name, all_known));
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

fn check_body(function: &Function, functions: &Functions, all_known: bool) -> Vec<Problem> {
    let (parse, signature) = (function.parse, &function.signature);
    let tree = &parse.tree;
    let Some(node) = tree.child(function.id, NodeKind::Body) else {
        return Vec::new();
    };
    let mut body = Body::new(parse, signature, functions, all_known);
    for &statement in tree.children(node) {
        for visit in tree.visits(statement) {
            match visit {
                Visit::Enter(id) => body.enter(id),
                Visit::Leave(id) => body.leave(id, statement),
            }
        }
    }
    let mut problems = body.problems;
    let reason = "No parameter or local is named `{0}` here. `let` declares a local.";
    let unknown = body.unknown_names.iter();
    problems.extend(unknown.map(|name| unknown_name(parse, name, &BUILT_IN_FAILURES, reason)));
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

/// What a call means.
enum Called<'a> {
    /// The function, with the token of its name.
    Function(&'a Function<'a>, &'a Token),
    /// A function that nothing declares.
    Unknown,
    /// It isn't known, so nothing is said about the call.
    Hidden,
}

/// Judges each node once, as the walk leaves it.
struct Body<'a> {
    parse: &'a Parse,
    signature: &'a Signature<'a>,
    functions: &'a Functions<'a>,
    /// Whether every declaration of the project is known.
    all_known: bool,
    /// The names in scope, each with its type, or `None` when that is unknown.
    names: BTreeMap<&'a str, Option<Type>>,
    problems: Vec<Problem>,
    /// Kept until the body ends. Only there is it known that no `let` below a use has its name.
    unknown_names: Vec<&'a Token>,
    /// Whether text that wasn't read may declare any name: another declaration, the first lines or a statement above.
    may_declare_any: bool,
    /// Whether the walk is in an `Unread` node. Nothing in one is judged, and none holds another.
    open_unread: bool,
}

impl<'a> Body<'a> {
    fn new(
        parse: &'a Parse,
        signature: &'a Signature<'a>,
        functions: &'a Functions<'a>,
        all_known: bool,
    ) -> Self {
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
            functions,
            all_known,
            names,
            problems: Vec::new(),
            unknown_names: Vec::new(),
            may_declare_any: !all_known || signature.broken,
            open_unread: false,
        }
    }

    fn enter(&mut self, id: NodeId) {
        if self.parse.tree.kind(id) == NodeKind::Unread {
            self.open_unread = true;
        }
    }

    /// `statement` is the one the walk is in, or the node itself.
    fn leave(&mut self, id: NodeId, statement: NodeId) {
        let tree = &self.parse.tree;
        let kind = tree.kind(id);
        if kind == NodeKind::Unread {
            self.open_unread = false;
        }
        if self.open_unread {
            return;
        }
        match kind {
            NodeKind::Return => self.problems.extend(self.check_return(id)),
            NodeKind::Call => self.problems.extend(self.check_call(id)),
            NodeKind::Comparison => self.problems.extend(self.compare(id)),
            NodeKind::Name => {
                if let Some(name) = tree.name(id)
                    && !self.may_declare_any
                    && !self.names.contains_key(name.text.as_str())
                {
                    self.unknown_names.push(name);
                }
            }
            // An expression on the line of the code before it is taken to hold no statement, so it hides nothing.
            NodeKind::Unread | NodeKind::Skipped if id == statement || !tree.is_on_one_line(id) => {
                self.may_declare_any = true;
            }
            _ => {}
        }
    }

    /// The type a value gives, or `None` when that isn't known.
    /// It never asks about a value inside this one, since values nest as deep as the source allows.
    fn type_of(&self, value: NodeId) -> Option<Type> {
        let tree = &self.parse.tree;
        match tree.kind(value) {
            NodeKind::String => Some(Type::String),
            NodeKind::Int => Some(Type::Int),
            NodeKind::Bool => Some(Type::Bool),
            NodeKind::Name => *self.names.get(tree.name(value)?.text.as_str())?,
            NodeKind::Call => {
                let Called::Function(function, _) = self.called(tree.name(value)?) else {
                    return None;
                };
                match function.signature.returns {
                    Returns::Type(returned) => Some(returned),
                    Returns::Nothing | Returns::Hidden => None,
                }
            }
            NodeKind::Comparison => tree.operator(value).map(|_| Type::Bool),
            _ => None,
        }
    }

    /// Whether the value is known to be one, also when its type isn't known. A call may give nothing.
    fn has_value(&self, value: NodeId) -> bool {
        let tree = &self.parse.tree;
        match tree.kind(value) {
            NodeKind::String | NodeKind::Int | NodeKind::Bool | NodeKind::Name => true,
            NodeKind::Call => tree.name(value).is_some_and(|name| {
                matches!(self.called(name), Called::Function(function, _)
                    if function.parse.tree.child(function.id, NodeKind::ReturnType).is_some())
            }),
            NodeKind::Comparison => tree.operator(value).is_some(),
            _ => false,
        }
    }

    /// What a call to `name` means.
    fn called(&self, name: &Token) -> Called<'a> {
        let text = name.text.as_str();
        // It may mean a parameter: one that wasn't read, or one of a type `fam` doesn't know, which may be a function.
        if self.signature.broken || self.names.get(text) == Some(&None) {
            return Called::Hidden;
        }
        match self.functions.get(text) {
            Some(&Some((function, declared))) => {
                let is_another_folders = function.parse.tree.is_private(function.id)
                    && top_folder(&function.parse.path) != top_folder(&self.parse.path);
                // This folder may have a private function of the name in what wasn't read.
                if is_another_folders && !self.all_known {
                    Called::Hidden
                } else {
                    Called::Function(function, declared)
                }
            }
            None if self.all_known || BUILT_IN_FUNCTIONS.contains(&text) => Called::Unknown,
            Some(None) | None => Called::Hidden,
        }
    }

    /// Judges a call, but not the names in its arguments.
    fn check_call(&self, id: NodeId) -> Vec<Problem> {
        let tree = &self.parse.tree;
        let Some(name) = tree.name(id) else {
            return Vec::new();
        };
        let (function, declared) = match self.called(name) {
            Called::Function(function, declared) => (function, declared),
            Called::Unknown => return vec![unknown_function(self.parse, name)],
            Called::Hidden => return Vec::new(),
        };
        let problem = |code, token, reason: &str| {
            Problem::new(code, self.parse.location(token), reason)
                .naming(&name.text)
                .seeing(function.parse.location(declared))
        };
        let (arguments, parameters) = (tree.children(id), &function.signature.parameters);
        let mut problems = Vec::new();
        if arguments.len() == parameters.len() {
            for (&argument, parameter) in arguments.iter().zip(parameters) {
                if let Some(wanted) = parameter.kind
                    && let Some(given) = self.type_of(argument)
                    && given != wanted
                    && let Some(start) = tree.first_token(argument)
                {
                    let (wanted, given) = (wanted.name(), given.name());
                    let reason = format!("`{{0}}` takes `{wanted}` here, and this is `{given}`.");
                    problems.push(problem(Code::WrongType, start, &reason));
                }
            }
        } else {
            let takes = counted(parameters.len(), "argument");
            let passes = arguments.len();
            let reason = format!("`{{0}}` takes {takes}, and this call passes {passes}.");
            problems.push(problem(Code::ArgumentCount, name, &reason));
        }
        // A call stands only where a value is needed.
        if matches!(function.signature.returns, Returns::Nothing) {
            let reason = "`{0}` returns nothing, so this call has no value.";
            problems.push(problem(Code::WrongType, name, reason));
        }
        problems
    }

    /// Judges a comparison's two values against each other, but not the names in them.
    fn compare(&self, id: NodeId) -> Option<Problem> {
        let tree = &self.parse.tree;
        let operator = tree.operator(id)?;
        let &[first, second] = tree.children(id) else {
            return None;
        };
        let (first, second) = (self.type_of(first)?, self.type_of(second)?);
        let text = operator.text.as_str();
        let reason = if first != second {
            format!(
                "`{text}` compares two values of one type, and these are `{}` and `{}`.",
                first.name(),
                second.name()
            )
        } else if first == Type::Bool && !matches!(text, "==" | "!=") {
            format!("`{text}` compares two `Int`s or two `String`s, never a `Bool`.")
        } else {
            return None;
        };
        let location = self.parse.location(operator);
        Some(Problem::new(Code::WrongType, location, reason))
    }

    fn check_return(&self, id: NodeId) -> Option<Problem> {
        let tree = &self.parse.tree;
        let value = tree.children(id).first().copied();
        let found = value.and_then(|value| self.type_of(value));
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
            (Returns::Nothing, Some(value), _) if self.has_value(value) => {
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

/// `name` is the one in a call.
fn unknown_function(parse: &Parse, name: &Token) -> Problem {
    let reason = if name.text.starts_with(|c: char| c.is_ascii_uppercase()) {
        "`{0}` is written as a type, and `fam` doesn't read a call to one yet."
    } else {
        "No function is named `{0}`."
    };
    unknown_name(parse, name, &BUILT_IN_FUNCTIONS, reason)
}

/// `reason` is for a name that isn't one of `built_in`.
fn unknown_name(parse: &Parse, name: &Token, built_in: &[&str], reason: &str) -> Problem {
    let text = name.text.as_str();
    let location = parse.location(name);
    if built_in.contains(&text) {
        let reason = format!("`{text}` is built in, and `fam` doesn't read it yet.");
        return Problem::new(Code::UnknownName, location, reason);
    }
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
