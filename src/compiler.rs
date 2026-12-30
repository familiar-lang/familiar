use crate::checker::CheckedDeclaration;
use crate::machine::{Code, Instruction, Operator, Program, Test};
use crate::problems::Location;
use crate::syntax::{NodeId, NodeKind, Tree, Visit, string_value};

/// The first form that the machine can't run yet.
pub(crate) struct Unsupported {
    /// `fam`'s words for it, as in "a number".
    pub(crate) form: &'static str,
    pub(crate) at: Location,
    /// The place of the name of the root that reaches it.
    pub(crate) root: Location,
}

/// Each of `roots` is the place of a test in `declarations`. The project they are from has no problem but format problems.
#[expect(
    clippy::expect_used,
    reason = "the caller gives places of tests, and each test of such a project has a name"
)]
pub(crate) fn compile(
    declarations: &[CheckedDeclaration],
    roots: &[usize],
) -> Result<Program, Unsupported> {
    let mut tests = Vec::new();
    for &root in roots {
        let declaration = declarations
            .get(root)
            .expect("a root is a place in `declarations`");
        let parse = declaration.parse;
        let tree = &parse.tree;
        let (name, name_token) = declaration
            .test_name
            .as_ref()
            .zip(tree.test_name(declaration.id))
            .expect("a root is a test with a name");
        let mut instructions = Vec::new();
        for visit in tree.visits(declaration.id) {
            // A node's instruction goes below those of the values in it.
            let Visit::Leave(id) = visit else { continue };
            let position = parse.position(tree.first_token(id));
            match instruction(tree, id) {
                Ok(Some(instruction)) => instructions.push((instruction, position)),
                Ok(None) => {}
                Err(form) => {
                    return Err(Unsupported {
                        form,
                        at: Location::of(&parse.path, position),
                        root: parse.location(name_token),
                    });
                }
            }
        }
        tests.push(Test {
            name: name.clone(),
            position: parse.position(name_token),
            code: Code {
                path: parse.path.clone(),
                instructions,
            },
        });
    }
    Ok(Program { tests })
}

/// What a node gives, without what the nodes in it give. The error is the words for a form that the machine can't run yet.
fn instruction(tree: &Tree, id: NodeId) -> Result<Option<Instruction>, &'static str> {
    let instruction = match tree.kind(id) {
        NodeKind::Comparison if operator(tree, id).is_none() => return Err("this comparison"),
        // The `expect` around a comparison compares.
        NodeKind::Test | NodeKind::Body | NodeKind::Comparison => return Ok(None),
        NodeKind::Bool => Instruction::Bool(tree.first_token(id).text == "true"),
        NodeKind::String => Instruction::String(string(&tree.first_token(id).text)?),
        NodeKind::Expect => {
            let comparison = tree.child(id, NodeKind::Comparison);
            match comparison.and_then(|id| operator(tree, id)) {
                Some(operator) => Instruction::ExpectCompared(operator),
                None => Instruction::Expect,
            }
        }
        NodeKind::Int => return Err("a number"),
        _ => return Err("this"),
    };
    Ok(Some(instruction))
}

/// `None` for an ordering.
fn operator(tree: &Tree, comparison: NodeId) -> Option<Operator> {
    match tree.operator(comparison)?.text.as_str() {
        "==" => Some(Operator::Equal),
        "!=" => Some(Operator::NotEqual),
        _ => None,
    }
}

/// What a string says. `text` is its token's. The error is as for `instruction`.
fn string(text: &str) -> Result<String, &'static str> {
    let value = string_value(text);
    let unknown_escape = value.as_ref().err().and_then(|unknown| unknown.first());
    let above_unknown = unknown_escape.and_then(|&offset| text.get(..offset));
    if above_unknown.unwrap_or(text).contains('{') {
        return Err("a string with a `{` in it");
    }
    value.map_err(|_| r#"a string with an escape other than `\"` or `\\`"#)
}
