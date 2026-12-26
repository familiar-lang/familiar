use std::collections::BTreeMap;
use std::mem::replace;

use crate::problems::{Code, Problem, counted, listed};
use crate::syntax::{NodeId, NodeKind, Parse, Token, TokenKind, Visit};

#[cfg(test)]
mod tests;

struct Function<'a> {
    parse: &'a Parse,
    id: NodeId,
    signature: Signature<'a>,
    is_private: bool,
    /// Whether a `}` that may be the one that ends its body stands between it and the next function.
    may_end_below: bool,
}

/// The project's functions by name, each with the token of its name. `None` when no call to the name can be judged: two functions may have it, or its one function may have parameters that weren't read.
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
                name: tree.declared_name(id).filter(|_| has_type),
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
        let mut nodes = tree.children(tree.root()).iter();
        while let Some(&id) = nodes.next() {
            if tree.kind(id) == NodeKind::Function {
                let mut below = nodes
                    .clone()
                    .take_while(|&&id| tree.kind(id) != NodeKind::Function);
                functions.push(Function {
                    parse,
                    id,
                    signature: Signature::read(parse, id, &mut unknown_types),
                    is_private: tree.is_private(id),
                    may_end_below: below.any(|&id| tree.ends_block_above(id)),
                });
            }
        }
    }
    let all_known = all_read
        && parses.iter().all(|parse| {
            let tree = &parse.tree;
            let mut declarations = tree.children(tree.root()).iter();
            // Only a function has `Parameters`, and only when its name is known.
            declarations.all(|&id| tree.child(id, NodeKind::Parameters).is_some())
        });
    let mut problems = if all_known { unknown_types } else { Vec::new() };
    // A problem names the first function of a group, so only that one is kept, and none is searched for.
    let mut first: BTreeMap<(&str, Group), (usize, &Parse, &Token)> = BTreeMap::new();
    let mut first_called_by_name = BTreeMap::new();
    let mut by_name = Functions::new();
    for (order, function) in functions.iter().enumerate() {
        let parse = function.parse;
        if let Some(word) = parse.tree.declared_word(function.id) {
            by_name
                .entry(word.text.as_str())
                .and_modify(|only| *only = None)
                .or_insert((!function.signature.broken).then_some((function, word)));
        }
        let Some(token) = parse.tree.declared_name(function.id) else {
            continue;
        };
        let name = token.text.as_str();
        // For each function in these two groups, one folder can call both it and this one.
        let (own, other) = if function.is_private {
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
        .chain(parse.tree.declared_name(function.id))
        .filter_map(|name| check_style(parse, name))
}

fn check_body(function: &Function, functions: &Functions, all_known: bool) -> Vec<Problem> {
    let parse = function.parse;
    let tree = &parse.tree;
    let Some(node) = tree.child(function.id, NodeKind::Body) else {
        return Vec::new();
    };
    let mut body = Body::new(function, functions, all_known);
    for visit in tree.visits(node) {
        match visit {
            Visit::Enter(id) => body.enter(id),
            Visit::Leave(id) => body.leave(id),
        }
    }
    let mut problems = body.problems;
    if all_known {
        let reason = "No parameter or local is named `{0}` here. `let` declares a local.";
        let unknown = body.kept_uses.into_values().flatten();
        problems.extend(unknown.map(|name| unknown_name(parse, name, &BUILT_IN_FAILURES, reason)));
    }
    if let Returns::Type(wanted) = function.signature.returns
        && !body.block.ends
        && !function.may_end_below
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

/// A local or a parameter that is in scope.
struct Local<'a> {
    /// Its name, where it is declared.
    declared: &'a Token,
    /// `None` when it isn't known.
    kind: Option<Type>,
    is_parameter: bool,
}

/// A block that is open, or the body, as far as the walk has come.
struct Block<'a> {
    /// The byte offset of its `{`, or 0 for the body.
    start: usize,
    /// The name of each `let` in it.
    declared: Vec<&'a str>,
    /// Whether any name may be declared above in this function: by text that wasn't read, in the first lines or a statement, or in a block that may end further down.
    may_declare_any: bool,
    /// Whether every path from its start to here has ended, or may have, in text that wasn't read.
    ends: bool,
    /// Whether every path ends in each block so far of the `if` that is open in it.
    ifs_blocks_end: bool,
}

impl Block<'_> {
    fn new(start: usize, may_declare_any: bool) -> Self {
        Self {
            start,
            declared: Vec::new(),
            may_declare_any,
            ends: false,
            ifs_blocks_end: false,
        }
    }
}

/// Judges each node once: a new value's name as the walk enters the node, and anything else as the walk leaves it.
struct Body<'a> {
    function: &'a Function<'a>,
    parse: &'a Parse,
    functions: &'a Functions<'a>,
    /// Whether every declaration of the project is known.
    all_known: bool,
    /// What each name in scope was declared as, the innermost last. That one holds.
    names: BTreeMap<&'a str, Vec<Local<'a>>>,
    problems: Vec<Problem>,
    /// Each use of a name that isn't in scope, by the name and in order, until a `let` further down in its block or one around it declares the name, or the body ends.
    kept_uses: BTreeMap<&'a str, Vec<&'a Token>>,
    /// The innermost.
    block: Block<'a>,
    /// The open blocks around `block`, the innermost last.
    around: Vec<Block<'a>>,
    /// The `Unread` node that the walk is in. Nothing in one is judged, and none holds another.
    unread: Option<NodeId>,
}

impl<'a> Body<'a> {
    fn new(function: &'a Function<'a>, functions: &'a Functions<'a>, all_known: bool) -> Self {
        let mut names: BTreeMap<_, Vec<_>> = BTreeMap::new();
        // Of two parameters with one name, the later one holds.
        for parameter in &function.signature.parameters {
            if let Some(name) = parameter.name {
                let local = Local {
                    declared: name,
                    kind: parameter.kind,
                    is_parameter: true,
                };
                names.entry(name.text.as_str()).or_default().push(local);
            }
        }
        Self {
            function,
            parse: function.parse,
            functions,
            all_known,
            names,
            problems: Vec::new(),
            kept_uses: BTreeMap::new(),
            block: Block::new(0, function.signature.broken),
            around: Vec::new(),
            unread: None,
        }
    }

    fn enter(&mut self, id: NodeId) {
        let tree = &self.parse.tree;
        match tree.kind(id) {
            NodeKind::Unread => self.unread = Some(id),
            NodeKind::Reassignment => {
                if let Some(name) = tree.name(id) {
                    self.reassign(name);
                }
            }
            NodeKind::If => self.block.ifs_blocks_end = true,
            NodeKind::Block | NodeKind::Else => {
                let start = tree.first_token(id).map_or(0, |brace| brace.byte_offset);
                let block = Block::new(start, self.block.may_declare_any);
                self.around.push(replace(&mut self.block, block));
            }
            _ => {}
        }
    }

    fn leave(&mut self, id: NodeId) {
        if self.unread.is_some_and(|unread| unread != id) {
            return;
        }
        self.unread = None;
        let tree = &self.parse.tree;
        match tree.kind(id) {
            NodeKind::Return => {
                self.problems.extend(self.check_return(id));
                self.block.ends = true;
            }
            NodeKind::Let => {
                let value = tree.children(id).first();
                let kind = value.and_then(|&value| self.type_of(value));
                if let Some(name) = tree.declared_name(id) {
                    self.declare(name, kind);
                }
            }
            NodeKind::Call => self.problems.extend(self.check_call(id)),
            NodeKind::Comparison => self.problems.extend(self.compare(id)),
            NodeKind::Name => {
                if let Some(name) = tree.name(id)
                    && self.local(name).is_none()
                {
                    self.keep(name);
                }
            }
            NodeKind::Block | NodeKind::Else => self.end_block(),
            NodeKind::If => {
                for &child in tree.children(id) {
                    self.problems.extend(self.check_condition(child));
                }
                let has_else = tree.child(id, NodeKind::Else).is_some();
                // A block that is missing may be one that returns.
                self.block.ends |= tree.lacks_block(id) || has_else && self.block.ifs_blocks_end;
            }
            // Text that may declare a name may also end the block.
            NodeKind::Unread | NodeKind::Skipped if tree.may_hold_statement(id) => {
                self.block.may_declare_any = true;
                self.block.ends = true;
            }
            _ => {}
        }
    }

    /// Ends the innermost block, and the names that its `let`s gave with it.
    #[expect(
        clippy::expect_used,
        reason = "the walk leaves only a block that it entered"
    )]
    fn end_block(&mut self) {
        let around = self
            .around
            .pop()
            .expect("the walk leaves only a block that it entered");
        let ended = replace(&mut self.block, around);
        self.block.ifs_blocks_end &= ended.ends;
        // When the function may end further down, so may `ended`, and its names with it.
        if self.function.may_end_below {
            self.block.may_declare_any = true;
        }
        for name in ended.declared {
            if let Some(locals) = self.names.get_mut(name) {
                locals.pop();
            }
        }
    }

    /// The local has the name from here to the end of its block. Any use of the name kept since the start of that block is above its `let`.
    fn declare(&mut self, name: &'a Token, kind: Option<Type>) {
        let parse = self.parse;
        self.problems.extend(check_style(parse, name));
        if let Some(uses) = self.kept_uses.get_mut(name.text.as_str()) {
            while let Some(used) = uses.pop_if(|used| used.byte_offset >= self.block.start) {
                let reason = "`{0}` is used before its `let`.";
                self.problems.push(
                    Problem::new(Code::UsedBeforeLet, parse.location(used), reason)
                        .naming(&name.text)
                        .seeing(parse.location(name)),
                );
            }
        }
        let local = Local {
            declared: name,
            kind,
            is_parameter: false,
        };
        self.names.entry(&name.text).or_default().push(local);
        self.block.declared.push(&name.text);
    }

    /// Judges the name that gets a new value.
    fn reassign(&mut self, name: &'a Token) {
        let Some(declared) = self.local(name).map(|local| local.declared) else {
            self.keep(name);
            return;
        };
        let reason = "`{0}` can't change. Give the new value its own `let` with another name, or inside an `if`, `return` it there.";
        self.problems.push(
            Problem::new(Code::Reassigned, self.parse.location(name), reason)
                .naming(&name.text)
                .seeing(self.parse.location(declared)),
        );
    }

    /// Keeps a use of a name that isn't in scope, unless text above may declare the name.
    fn keep(&mut self, name: &'a Token) {
        if !self.block.may_declare_any {
            self.kept_uses.entry(&name.text).or_default().push(name);
        }
    }

    /// The local or the parameter that `name` means here, or `None` when none in scope has the name.
    fn local(&self, name: &Token) -> Option<&Local<'a>> {
        self.names.get(name.text.as_str())?.last()
    }

    /// The type a value gives, or `None` when that isn't known.
    /// It never asks about a value inside this one, since values nest as deep as the source allows.
    fn type_of(&self, value: NodeId) -> Option<Type> {
        let tree = &self.parse.tree;
        match tree.kind(value) {
            NodeKind::String => Some(Type::String),
            NodeKind::Int => Some(Type::Int),
            NodeKind::Bool => Some(Type::Bool),
            NodeKind::Name => self.local(tree.name(value)?)?.kind,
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

    /// Whether the value is known to be one, also when its type isn't known. A call may give nothing, and so may a local of a type that isn't known.
    fn has_value(&self, value: NodeId) -> bool {
        let tree = &self.parse.tree;
        match tree.kind(value) {
            NodeKind::Name => tree
                .name(value)
                .and_then(|name| self.local(name))
                .is_none_or(|local| local.is_parameter || local.kind.is_some()),
            NodeKind::Call => tree.name(value).is_some_and(|name| {
                matches!(self.called(name), Called::Function(function, _)
                    if function.parse.tree.child(function.id, NodeKind::ReturnType).is_some())
            }),
            _ => self.type_of(value).is_some(),
        }
    }

    /// What a call to `name` means.
    fn called(&self, name: &Token) -> Called<'a> {
        let text = name.text.as_str();
        // It may mean a parameter: one that wasn't read, or one of a type `fam` doesn't know, which may be a function. A local is never one.
        let may_be_a_function = |local: &Local| local.is_parameter && local.kind.is_none();
        if self.function.signature.broken || self.local(name).is_some_and(may_be_a_function) {
            return Called::Hidden;
        }
        match self.functions.get(text) {
            Some(&Some((function, declared))) => {
                let is_another_folders = function.is_private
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

    /// Judges a child of an `if`, but not the names in it. Only a condition has a type.
    fn check_condition(&self, id: NodeId) -> Option<Problem> {
        let found = self.type_of(id).filter(|&found| found != Type::Bool)?;
        let reason = format!(
            "An `if` condition is `Bool`, and this is `{}`.",
            found.name()
        );
        self.wrong_type(id, reason)
    }

    fn check_return(&self, id: NodeId) -> Option<Problem> {
        let tree = &self.parse.tree;
        let value = tree.children(id).first().copied();
        let found = value.and_then(|value| self.type_of(value));
        let reason = match (self.function.signature.returns, value, found) {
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
        self.wrong_type(value.unwrap_or(id), reason)
    }

    /// The problem is at the first token of `id`.
    fn wrong_type(&self, id: NodeId, reason: String) -> Option<Problem> {
        let start = self.parse.tree.first_token(id)?;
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
