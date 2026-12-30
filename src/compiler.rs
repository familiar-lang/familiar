use std::collections::BTreeMap;

use crate::checker::{CheckedDeclaration, Meaning};
use crate::machine::{Code, Instruction, Operator, Program, Test};
use crate::problems::Location;
use crate::syntax::{NodeId, NodeKind, Tree, Visit, string_value};

#[cfg(test)]
mod tests;

/// The first form that the machine can't run yet.
pub(crate) struct Unsupported {
    /// `fam`'s words for it, as in "a number".
    pub(crate) form: &'static str,
    pub(crate) at: Location,
    /// The place of the name of the root that reaches it.
    pub(crate) root: Location,
}

/// The functions that the roots so far are or reach.
#[derive(Default)]
struct Reached {
    /// The index of each in `declarations`, in the order of `Program::functions`.
    functions: Vec<usize>,
    /// The place of each in `functions`, by its index in `declarations`.
    places: BTreeMap<usize, usize>,
}

impl Reached {
    /// The function's place in `Program::functions`, which is a new one when nothing reached it before. `function` is its index in `declarations`.
    fn place(&mut self, function: usize) -> usize {
        *self.places.entry(function).or_insert_with(|| {
            let place = self.functions.len();
            self.functions.push(function);
            place
        })
    }
}

/// Each of `roots` is the index of a test or a function in `declarations`. The project they are from has no problem but format problems.
/// All that a root reaches is compiled before the next root, so the error has the first root that reaches the form.
#[expect(
    clippy::expect_used,
    reason = "each root and each function that a call runs is an index in `declarations`, and each root of such a project has a name"
)]
pub(crate) fn compile(
    declarations: &[CheckedDeclaration],
    roots: &[usize],
) -> Result<Program, Unsupported> {
    let declaration = |index: usize| {
        declarations
            .get(index)
            .expect("a root or a function is an index in `declarations`")
    };
    let mut tests = Vec::new();
    let mut functions = Vec::new();
    let mut reached = Reached::default();
    for &index in roots {
        let root = declaration(index);
        let (parse, tree) = (root.parse, &root.parse.tree);
        let name = tree
            .test_name(root.id)
            .or_else(|| tree.declared_name(root.id))
            .expect("a root has a name");
        let unsupported = |(form, at)| Unsupported {
            form,
            at,
            root: parse.location(name),
        };
        if let Some(test_name) = &root.test_name {
            tests.push(Test {
                name: test_name.clone(),
                position: parse.position(name),
                code: code(root, &mut reached).map_err(unsupported)?,
            });
        } else {
            reached.place(index);
        }
        while let Some(&function) = reached.functions.get(functions.len()) {
            functions.push(code(declaration(function), &mut reached).map_err(unsupported)?);
        }
    }
    Ok(Program { tests, functions })
}

/// The code of a test or a function, which ends at the first `return`. The error is the words for the first form that the machine can't run yet, and its place.
#[expect(
    clippy::expect_used,
    reason = "in a project with no problem but format problems, each name and each call has a meaning, and each `let` stands above the uses of its name"
)]
fn code(
    declaration: &CheckedDeclaration,
    reached: &mut Reached,
) -> Result<Code, (&'static str, Location)> {
    let parse = declaration.parse;
    let tree = &parse.tree;
    let mut instructions = Vec::new();
    // The place of each parameter and each local among the values of a call.
    let mut places = BTreeMap::new();
    for visit in tree.visits(declaration.id) {
        let (id, starts) = match visit {
            Visit::Enter(id) => (id, true),
            Visit::Leave(id) => (id, false),
        };
        let token = tree.first_token(id);
        let instruction = match tree.kind(id) {
            // Refused where it starts, since a `return` in it would end the walk.
            NodeKind::If => Err("an `if`"),
            // A node's instruction goes below those of the values in it.
            _ if starts => continue,
            NodeKind::Test | NodeKind::Parameters | NodeKind::ReturnType => continue,
            NodeKind::Body if tree.kind(declaration.id) == NodeKind::Test => continue,
            // Its value is on the stack already.
            NodeKind::Parameter | NodeKind::Let => {
                places.insert(id, places.len());
                continue;
            }
            NodeKind::Bool => Ok(Instruction::Bool(token.text == "true")),
            NodeKind::String => string(&token.text).map(Instruction::String),
            NodeKind::Int => Err("a number"),
            NodeKind::Name | NodeKind::Call => {
                let meaning = declaration.meanings.get(&id);
                match meaning.expect("each name and each call has a meaning") {
                    Meaning::Local(local) => {
                        let place = places.get(local);
                        let place = place.expect("a `let` stands above the uses of its name");
                        Ok(Instruction::Load(*place))
                    }
                    Meaning::Function(function) => Ok(Instruction::Call {
                        function: reached.place(*function),
                        arguments: tree.children(id).len(),
                    }),
                }
            }
            NodeKind::Comparison => operator(tree, id)
                .map(Instruction::Compare)
                .ok_or("this comparison"),
            NodeKind::Expect => {
                if let Some(&(Instruction::Compare(operator), _)) = instructions.last() {
                    instructions.pop();
                    Ok(Instruction::ExpectCompared(operator))
                } else {
                    Ok(Instruction::Expect)
                }
            }
            NodeKind::Return if !tree.children(id).is_empty() => Ok(Instruction::Return),
            // Also a function that returns nothing: at its `return`, or at its body when that has none.
            _ => Err("this"),
        };
        let instruction = instruction.map_err(|form| (form, parse.location(token)))?;
        instructions.push((instruction, parse.position(token)));
        if tree.kind(id) == NodeKind::Return {
            break;
        }
    }
    Ok(Code {
        path: parse.path.clone(),
        instructions,
    })
}

/// `None` for an ordering.
fn operator(tree: &Tree, comparison: NodeId) -> Option<Operator> {
    match tree.operator(comparison)?.text.as_str() {
        "==" => Some(Operator::Equal),
        "!=" => Some(Operator::NotEqual),
        _ => None,
    }
}

/// What a string says. `text` is its token's. The error is the words for a string that the machine can't run yet.
fn string(text: &str) -> Result<String, &'static str> {
    let value = string_value(text);
    let unknown_escape = value.as_ref().err().and_then(|unknown| unknown.first());
    let above_unknown = unknown_escape.and_then(|&offset| text.get(..offset));
    if above_unknown.unwrap_or(text).contains('{') {
        return Err("a string with a `{` in it");
    }
    value.map_err(|_| r#"a string with an escape other than `\"` or `\\`"#)
}
