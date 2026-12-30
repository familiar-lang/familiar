use std::collections::BTreeMap;
use std::mem::replace;

use crate::problems::{Code, Problem, counted, listed};
use crate::syntax::{NodeId, NodeKind, Parse, Token, TokenKind, Visit, string_value};

#[cfg(test)]
mod tests;

pub(crate) struct Checked<'a> {
    pub(crate) problems: Vec<Problem>,
    /// Every function and test, by path and then in the order of the text.
    pub(crate) declarations: Vec<CheckedDeclaration<'a>>,
}

pub(crate) struct CheckedDeclaration<'a> {
    pub(crate) parse: &'a Parse,
    pub(crate) id: NodeId,
    /// What a test's name says. `None` for a function, and for a test whose name wasn't read or has a `\` that starts no escape.
    pub(crate) test_name: Option<String>,
    /// What each `Name` and each `Call` in its body means. One that a problem hides has none, and nothing reads the map then.
    pub(crate) meanings: BTreeMap<NodeId, Meaning>,
}

pub(crate) enum Meaning {
    /// The `Parameter` or the `Let` that a name reads.
    Local(NodeId),
    /// The function that a call runs, by its place in `Checked::declarations`.
    Function(usize),
}

/// A function or a test.
struct Declaration<'a> {
    parse: &'a Parse,
    id: NodeId,
    signature: Signature<'a>,
    /// As for a `CheckedDeclaration`.
    test_name: Option<String>,
    /// Whether a `}` that may be the one that ends its body stands between it and the next function or test.
    may_end_below: bool,
}

/// A function with its place among the declarations and the token of its name.
type Named<'a> = (usize, &'a Declaration<'a>, &'a Token);

/// The project's functions by name and group, never `All`. `None` when no call to the function can be judged: two may have the name in the group, or the only one may have parameters that weren't read.
type Functions<'a> = BTreeMap<(&'a str, Group<'a>), Option<Named<'a>>>;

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

/// What a function, a local or an expression gives.
#[derive(Clone, Copy)]
enum Gives {
    Nothing,
    /// `None` when its type isn't known.
    Value(Option<Type>),
    /// It isn't known, so nothing is said about it.
    Hidden,
}

struct Signature<'a> {
    parameters: Vec<Parameter<'a>>,
    returns: Gives,
    /// Whether the first lines may hold parameters that weren't read: they have no `( )`, no `)`, or skipped text after the `)`.
    broken: bool,
    /// Whether the function is known to be called by name: its first parameter is of a type `fam` reads, or its `( )` is closed and holds nothing. Any other may be a dot function.
    called_by_name: bool,
}

struct Parameter<'a> {
    id: NodeId,
    /// `None` for a reserved word, and when no type follows, since the word may then be the type, as in `(String name)`.
    name: Option<&'a Token>,
    kind: Option<Type>,
}

impl<'a> Signature<'a> {
    /// `unknown` gains the problems of types `fam` doesn't know, which stand only when every declaration is known.
    fn read(parse: &'a Parse, declaration: NodeId, unknown: &mut Vec<Problem>) -> Self {
        let tree = &parse.tree;
        if tree.kind(declaration) == NodeKind::Test {
            return Self {
                parameters: Vec::new(),
                returns: Gives::Nothing,
                broken: false,
                called_by_name: false,
            };
        }
        let mut parameters = Vec::new();
        let list = tree.child(declaration, NodeKind::Parameters);
        for &id in list.into_iter().flat_map(|list| tree.children(list)) {
            let has_type =
                tree.type_name(id).is_some() || tree.child(id, NodeKind::Unread).is_some();
            parameters.push(Parameter {
                id,
                name: tree.declared_name(id).filter(|_| has_type),
                kind: read_type(parse, id, unknown),
            });
        }
        let children = tree.children(declaration).iter();
        let mut first_lines = children.take_while(|&&id| tree.kind(id) != NodeKind::Body);
        let closing = list.and_then(|list| tree.closing(list, TokenKind::CloseParen));
        let broken = closing.is_none() || first_lines.any(|&id| tree.kind(id) == NodeKind::Skipped);
        let header_lines = tree.child(declaration, NodeKind::Unread);
        let returns = match tree.child(declaration, NodeKind::ReturnType) {
            Some(id) => Gives::Value(read_type(parse, id, unknown)),
            // The `->` may be in the text that wasn't read.
            None if broken || header_lines.is_some_and(|id| tree.holds(id, TokenKind::Arrow)) => {
                Gives::Hidden
            }
            None => Gives::Nothing,
        };
        let called_by_name = match parameters.first() {
            Some(first) => first.kind.is_some(),
            None => closing.is_some(),
        };
        Self {
            parameters,
            returns,
            broken,
            called_by_name,
        }
    }
}

/// What a problem hides is unknown, and a check that meets something unknown finds nothing wrong.
/// `parses` must be sorted by the path's bytes, since a clash is at the later of two functions. `all_read` says whether `parses` holds every source of the project.
pub(crate) fn check(parses: &[Parse], all_read: bool) -> Checked<'_> {
    let mut unknown_types = Vec::new();
    let declarations = read_declarations(parses, &mut unknown_types);
    let all_known = all_read && parses.iter().all(knows_every_declaration);
    let mut problems = if all_known { unknown_types } else { Vec::new() };
    let by_name = by_name(&declarations, &mut problems);
    problems.extend(check_test_names(&declarations));
    let mut checked = Vec::new();
    for declaration in &declarations {
        let (found, meanings) = check_body(declaration, &by_name, all_known);
        problems.extend(found);
        checked.push(CheckedDeclaration {
            parse: declaration.parse,
            id: declaration.id,
            test_name: declaration.test_name.clone(),
            meanings,
        });
    }
    Checked {
        problems,
        declarations: checked,
    }
}

/// In the order of `parses`, then of the text.
fn read_declarations<'a>(
    parses: &'a [Parse],
    unknown_types: &mut Vec<Problem>,
) -> Vec<Declaration<'a>> {
    let mut declarations = Vec::new();
    for parse in parses {
        let tree = &parse.tree;
        let is_read = |id| matches!(tree.kind(id), NodeKind::Function | NodeKind::Test);
        let mut nodes = tree.children(tree.root()).iter();
        while let Some(&id) = nodes.next() {
            if is_read(id) {
                let mut below = nodes.clone().take_while(|&&id| !is_read(id));
                let test_name = tree.test_name(id);
                declarations.push(Declaration {
                    parse,
                    id,
                    signature: Signature::read(parse, id, unknown_types),
                    test_name: test_name.and_then(|name| string_value(&name.text).ok()),
                    may_end_below: below.any(|&id| tree.ends_block_above(id)),
                });
            }
        }
    }
    declarations
}

fn knows_every_declaration(parse: &Parse) -> bool {
    let tree = &parse.tree;
    let mut declarations = tree.children(tree.root()).iter();
    // Nothing in a source refers to a test by its name. Only a function has `Parameters`, and only when its name is known.
    declarations.all(|&id| {
        tree.kind(id) == NodeKind::Test || tree.child(id, NodeKind::Parameters).is_some()
    })
}

/// A test has no `declared_word`, so it is in no group. `problems` gains the clashes and the problems of a function name's style.
fn by_name<'a>(declarations: &'a [Declaration<'a>], problems: &mut Vec<Problem>) -> Functions<'a> {
    // A problem names the first function of a group, so only that one is kept, and none is searched for.
    let mut first: BTreeMap<(&str, Group), (usize, &Parse, &Token)> = BTreeMap::new();
    let mut first_called_by_name = BTreeMap::new();
    let mut by_name = Functions::new();
    for (order, declaration) in declarations.iter().enumerate() {
        let parse = declaration.parse;
        // For each function in these two groups, one folder can call both it and this one.
        let (own, other) = if parse.tree.is_private(declaration.id) {
            (private_in(parse), Group::Visible)
        } else {
            (Group::Visible, Group::All)
        };
        if let Some(word) = parse.tree.declared_word(declaration.id) {
            by_name
                .entry((word.text.as_str(), own))
                .and_modify(|only| *only = None)
                .or_insert((!declaration.signature.broken).then_some((order, declaration, word)));
        }
        let Some(token) = parse.tree.declared_name(declaration.id) else {
            continue;
        };
        problems.extend(check_style(parse, token));
        let name = token.text.as_str();
        let clashing = if declaration.signature.called_by_name {
            &first
        } else {
            &first_called_by_name
        };
        let clash = [own, other]
            .into_iter()
            .filter_map(|group| clashing.get(&(name, group)))
            .min_by_key(|&&(order, ..)| order);
        if let Some(&(_, earlier_parse, earlier)) = clash {
            let reason = "Another function is named `{0}`. Give one of the two another name.";
            problems.push(
                Problem::new(Code::NameClash, parse.location(token), reason)
                    .naming(name)
                    .seeing(earlier_parse.location(earlier)),
            );
        }
        for group in [own, Group::All] {
            first.entry((name, group)).or_insert((order, parse, token));
            if declaration.signature.called_by_name {
                first_called_by_name
                    .entry((name, group))
                    .or_insert((order, parse, token));
            }
        }
    }
    by_name
}

/// Judges the names of each file's tests against each other.
fn check_test_names(declarations: &[Declaration]) -> Vec<Problem> {
    let mut first = BTreeMap::new();
    let mut problems = Vec::new();
    for declaration in declarations {
        let parse = declaration.parse;
        if let Some(name) = &declaration.test_name
            && let Some(token) = parse.tree.test_name(declaration.id)
        {
            let key = (&parse.path, name);
            if let Some(&earlier) = first.get(&key) {
                let reason =
                    "Another test in this file is named `{0}`. Give one of the two another name.";
                let problem = Problem::new(Code::NameClash, parse.location(token), reason);
                problems.push(problem.naming(name).seeing(parse.location(earlier)));
            } else {
                first.insert(key, token);
            }
        }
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

/// The problems of the body, and what its names and calls mean.
fn check_body(
    declaration: &Declaration,
    functions: &Functions,
    all_known: bool,
) -> (Vec<Problem>, BTreeMap<NodeId, Meaning>) {
    let parse = declaration.parse;
    let tree = &parse.tree;
    let mut body = Body::new(declaration, functions, all_known);
    let Some(node) = tree.child(declaration.id, NodeKind::Body) else {
        // The parameters' names are judged already.
        return (body.problems, body.meanings);
    };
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
    if !declaration.may_end_below
        && let Some(brace) = tree.closing(node, TokenKind::CloseBrace)
    {
        if let Gives::Value(Some(wanted)) = declaration.signature.returns
            && !body.block.ends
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
        if let Some(name) = tree.test_name(declaration.id)
            && body.first_expect.is_none()
            && !body.may_hold_expect
        {
            let reason = "A test has at least one `expect` line, which says what must hold.";
            problems.push(Problem::new(Code::TestLines, parse.location(name), reason));
        }
    }
    (problems, body.meanings)
}

/// What a call means.
enum Called<'a> {
    Function(Named<'a>),
    /// Only other folders have a function of the name, each `private`. This is the one of the first folder by name.
    Elsewhere(Named<'a>),
    /// A function that nothing declares, or a built-in one.
    Unknown,
    /// It isn't known, so nothing is said about the call.
    Hidden,
}

/// A local or a parameter that is in scope.
struct Local<'a> {
    /// Its `Let` or its `Parameter`.
    id: NodeId,
    /// Its name, where it is declared.
    declared: &'a Token,
    gives: Gives,
}

/// A block that is open, or the body, as far as the walk has come.
struct Block<'a> {
    /// The byte offset of its `{`, or 0 for the body.
    start: usize,
    declared: Vec<&'a str>,
    /// Whether any name may be declared above in this declaration: in text that wasn't read, or in a block that may have ended too early.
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

/// Judges the parameters' names, then each node once: a new value's name as the walk enters the node, and anything else as the walk leaves it.
struct Body<'a> {
    declaration: &'a Declaration<'a>,
    parse: &'a Parse,
    functions: &'a Functions<'a>,
    /// Whether every declaration of the project is known.
    all_known: bool,
    /// What each name in scope was declared as, the latest last. That one holds.
    names: BTreeMap<&'a str, Vec<Local<'a>>>,
    problems: Vec<Problem>,
    /// As for a `CheckedDeclaration`.
    meanings: BTreeMap<NodeId, Meaning>,
    /// Each use of a name that isn't in scope, by the name and in order, until a `let` further down in its block or one around it declares the name, or the body ends.
    kept_uses: BTreeMap<&'a str, Vec<&'a Token>>,
    /// The innermost.
    block: Block<'a>,
    /// The open blocks around `block`, the innermost last.
    around: Vec<Block<'a>>,
    /// The `Unread` node that the walk is in. Nothing in one is judged, and none holds another.
    unread: Option<NodeId>,
    /// Where a test's first `expect` starts, once the walk has left it.
    first_expect: Option<&'a Token>,
    /// Whether text that wasn't read may hold an `expect`.
    may_hold_expect: bool,
}

impl<'a> Body<'a> {
    fn new(
        declaration: &'a Declaration<'a>,
        functions: &'a Functions<'a>,
        all_known: bool,
    ) -> Self {
        let mut body = Self {
            declaration,
            parse: declaration.parse,
            functions,
            all_known,
            names: BTreeMap::new(),
            problems: Vec::new(),
            meanings: BTreeMap::new(),
            kept_uses: BTreeMap::new(),
            block: Block::new(0, declaration.signature.broken),
            around: Vec::new(),
            unread: None,
            first_expect: None,
            may_hold_expect: false,
        };
        for parameter in &declaration.signature.parameters {
            if let Some(name) = parameter.name {
                body.declare(parameter.id, name, Gives::Value(parameter.kind));
            }
        }
        body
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
                let start = tree.first_token(id).byte_offset;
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
                // What hides the type is most often a problem already, so nothing is said where the local is used.
                let gives = kind.map_or(Gives::Hidden, |kind| Gives::Value(Some(kind)));
                if let Some(name) = tree.declared_name(id) {
                    self.declare(id, name, gives);
                }
                if let Some(expect) = self.first_expect {
                    let reason = "Every `let` of a test stands above its first `expect`.";
                    let location = self.parse.location(tree.first_token(id));
                    let problem = Problem::new(Code::TestLines, location, reason);
                    self.problems
                        .push(problem.seeing(self.parse.location(expect)));
                }
            }
            NodeKind::Call => {
                if let Some(name) = tree.name(id) {
                    let called = self.called(name);
                    if let Called::Function((function, ..)) = called {
                        self.meanings.insert(id, Meaning::Function(function));
                    }
                    self.problems.extend(self.check_call(id, name, &called));
                }
            }
            NodeKind::Comparison => self.problems.extend(self.compare(id)),
            NodeKind::Name => {
                if let Some(name) = tree.name(id) {
                    if let Some(local) = self.local(name) {
                        self.meanings.insert(id, Meaning::Local(local.id));
                    } else {
                        self.keep(name);
                    }
                }
            }
            NodeKind::Expect => {
                let problems = self.check_condition(id, "An `expect` takes a");
                self.problems.extend(problems);
                self.first_expect.get_or_insert(tree.first_token(id));
            }
            NodeKind::Block | NodeKind::Else => self.end_block(),
            NodeKind::If => {
                let problems = self.check_condition(id, "An `if` condition is");
                self.problems.extend(problems);
                let has_else = tree.child(id, NodeKind::Else).is_some();
                // A block that is missing may be one that returns.
                self.block.ends |= tree.lacks_block(id) || has_else && self.block.ifs_blocks_end;
            }
            NodeKind::Unread | NodeKind::Skipped => {
                // Text that may declare a name may also end the block, or hold an `expect`.
                let may_hold_statement = tree.may_hold_statement(id);
                self.block.may_declare_any |= may_hold_statement;
                self.block.ends |= may_hold_statement;
                self.may_hold_expect |= may_hold_statement || tree.holds_word(id, "expect");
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
        self.block.may_declare_any |= self.declaration.may_end_below;
        for name in ended.declared {
            if let Some(locals) = self.names.get_mut(name) {
                locals.pop();
            }
        }
    }

    /// The name is in scope from here to the end of its block. Any use of it kept since the start of that block is above its `let`.
    /// `gives` is `Value(None)` only for a parameter, which `called` then takes for one that may be a function.
    fn declare(&mut self, id: NodeId, name: &'a Token, gives: Gives) {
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
            id,
            declared: name,
            gives,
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
        let reason = "`{0}` can't change. Give the new value its own `let` with another name, or inside an `if`, `return` it there, which skips the lines below.";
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

    /// Never asks about an expression inside this one, since they nest as deep as the source allows.
    fn gives(&self, expression: NodeId) -> Gives {
        let tree = &self.parse.tree;
        match tree.kind(expression) {
            NodeKind::String => Gives::Value(Some(Type::String)),
            NodeKind::Int => Gives::Value(Some(Type::Int)),
            NodeKind::Bool => Gives::Value(Some(Type::Bool)),
            NodeKind::Name => match tree.name(expression).and_then(|name| self.local(name)) {
                Some(local) => local.gives,
                // A name that isn't in scope still stands for a value.
                None => Gives::Value(None),
            },
            NodeKind::Call => match tree.name(expression).map(|name| self.called(name)) {
                Some(Called::Function((_, function, _))) => function.signature.returns,
                Some(Called::Elsewhere(..) | Called::Unknown | Called::Hidden) | None => {
                    Gives::Hidden
                }
            },
            NodeKind::Comparison if tree.operator(expression).is_some() => {
                Gives::Value(Some(Type::Bool))
            }
            _ => Gives::Hidden,
        }
    }

    /// The type of the expression's value, or `None` when there is no value or its type isn't known.
    fn type_of(&self, expression: NodeId) -> Option<Type> {
        match self.gives(expression) {
            Gives::Value(kind) => kind,
            Gives::Nothing | Gives::Hidden => None,
        }
    }

    /// What a call to `name` means.
    fn called(&self, name: &Token) -> Called<'a> {
        let text = name.text.as_str();
        // It may mean a parameter: one that wasn't read, or one of a type `fam` doesn't know, which may be a function.
        let may_be_a_function = |local: &Local| matches!(local.gives, Gives::Value(None));
        if self.declaration.signature.broken || self.local(name).is_some_and(may_be_a_function) {
            return Called::Hidden;
        }
        let own = self.functions.get(&(text, private_in(self.parse)));
        let visible = self.functions.get(&(text, Group::Visible));
        match (own, visible) {
            (Some(_), Some(_)) => Called::Hidden,
            (Some(only), None) | (None, Some(only)) => {
                only.map_or(Called::Hidden, Called::Function)
            }
            // A built-in name needs no declaration, so what wasn't read and the other folders don't matter.
            (None, None) if BUILT_IN_FUNCTIONS.contains(&text) => Called::Unknown,
            // What wasn't read may declare the function that the call means.
            (None, None) if !self.all_known => Called::Hidden,
            (None, None) => {
                // In the order of the folders' names. The project folder's is empty, so it comes first.
                let mut folders = self.functions.range((text, Group::PrivateIn(""))..);
                match folders.next() {
                    Some((&(found, _), first)) if found == text => {
                        first.map_or(Called::Hidden, Called::Elsewhere)
                    }
                    _ => Called::Unknown,
                }
            }
        }
    }

    /// Judges a call to `name`, which means `called`, but not the names in its arguments.
    fn check_call(&self, id: NodeId, name: &Token, called: &Called) -> Vec<Problem> {
        let tree = &self.parse.tree;
        let (_, function, declared) = match *called {
            Called::Function(named) | Called::Elsewhere(named) => named,
            Called::Unknown => return vec![unknown_function(self.parse, name)],
            Called::Hidden => return Vec::new(),
        };
        let problem = |code, token, reason: &str| {
            Problem::new(code, self.parse.location(token), reason)
                .naming(&name.text)
                .seeing(function.parse.location(declared))
        };
        if matches!(called, Called::Elsewhere(..)) {
            let reason =
                "`{0}` is `private` in another top folder, so only that folder can call it.";
            return vec![problem(Code::PrivateName, name, reason)];
        }
        let (arguments, parameters) = (tree.children(id), &function.signature.parameters);
        let mut problems = Vec::new();
        if arguments.len() == parameters.len() {
            for (&argument, parameter) in arguments.iter().zip(parameters) {
                if let Some(wanted) = parameter.kind
                    && let Some(given) = self.type_of(argument)
                    && given != wanted
                {
                    let (wanted, given) = (wanted.name(), given.name());
                    let reason = format!("`{{0}}` takes `{wanted}` here, and this is `{given}`.");
                    let start = tree.first_token(argument);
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
        if matches!(function.signature.returns, Gives::Nothing) {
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

    /// Judges each condition of an `if`, or the value of an `expect`, but not the names in it. No other child of theirs has a type. `takes` starts the reason.
    fn check_condition(&self, id: NodeId, takes: &str) -> Vec<Problem> {
        let mut problems = Vec::new();
        for &child in self.parse.tree.children(id) {
            if let Some(found) = self.type_of(child)
                && found != Type::Bool
            {
                let reason = format!("{takes} `Bool`, and this is `{}`.", found.name());
                problems.push(self.wrong_type(child, reason));
            }
        }
        problems
    }

    fn check_return(&self, id: NodeId) -> Option<Problem> {
        let tree = &self.parse.tree;
        let value = tree.children(id).first().copied();
        let given = value.map(|value| self.gives(value));
        let reason = match (self.declaration.signature.returns, given) {
            (Gives::Value(Some(wanted)), None) => format!(
                "This function returns `{}`, and this `return` has no value.",
                wanted.name()
            ),
            (Gives::Value(Some(wanted)), Some(Gives::Value(Some(found)))) if found != wanted => {
                format!(
                    "This function returns `{}`, and this is `{}`.",
                    wanted.name(),
                    found.name()
                )
            }
            (Gives::Nothing, Some(Gives::Value(_))) => {
                "This function returns nothing, and this `return` has a value. \
                 A function's type goes after `->`."
                    .to_owned()
            }
            _ => return None,
        };
        Some(self.wrong_type(value.unwrap_or(id), reason))
    }

    /// The problem is at the first token of `id`.
    fn wrong_type(&self, id: NodeId, reason: String) -> Problem {
        let location = self.parse.location(self.parse.tree.first_token(id));
        Problem::new(Code::WrongType, location, reason)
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

/// The group of the `private` functions in the source's top folder, whose name is empty for a source directly in the project folder.
fn private_in(parse: &Parse) -> Group<'_> {
    Group::PrivateIn(parse.path.split_once('/').map_or("", |(folder, _)| folder))
}
