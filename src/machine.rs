use crate::problems::Position;

/// Holds only what the machine can run, borrows nothing from the sources and never changes.
pub(crate) struct Program {
    pub(crate) tests: Vec<Test>,
}

pub(crate) struct Test {
    pub(crate) name: String,
    /// The place of its name.
    pub(crate) position: Position,
    pub(crate) code: Code,
}

pub(crate) struct Code {
    /// The path of its source.
    pub(crate) path: String,
    /// Each beside its place in the source. One that takes values stands below those that give them.
    pub(crate) instructions: Vec<(Instruction, Position)>,
}

pub(crate) enum Instruction {
    /// Gives the value.
    Bool(bool),
    /// Gives the value.
    String(String),
    /// Takes a value, which is `true` when the `expect` holds.
    Expect,
    /// Takes the two sides of a comparison, the right one first.
    ExpectCompared(Operator),
}

#[derive(Clone, Copy)]
pub(crate) enum Operator {
    Equal,
    NotEqual,
}

#[derive(PartialEq)]
pub(crate) enum Value<'a> {
    Bool(bool),
    String(&'a str),
}

/// The `expect` that doesn't hold, and why.
pub(crate) struct Failure<'a> {
    pub(crate) path: &'a str,
    pub(crate) position: Position,
    pub(crate) cause: Cause<'a>,
}

pub(crate) enum Cause<'a> {
    /// The `expect` compares nothing, and its value is `false`.
    False,
    Compared {
        operator: Operator,
        left: Value<'a>,
        right: Value<'a>,
    },
}

/// The first `expect` that doesn't hold ends the test. `None` when each holds.
pub(crate) fn run(test: &Test) -> Option<Failure<'_>> {
    let code = &test.code;
    let mut values = Vec::new();
    for (instruction, position) in &code.instructions {
        let cause = match instruction {
            Instruction::Bool(value) => {
                values.push(Value::Bool(*value));
                None
            }
            Instruction::String(value) => {
                values.push(Value::String(value));
                None
            }
            Instruction::Expect => (take(&mut values) != Value::Bool(true)).then_some(Cause::False),
            Instruction::ExpectCompared(operator) => {
                let right = take(&mut values);
                let left = take(&mut values);
                let holds = match operator {
                    Operator::Equal => left == right,
                    Operator::NotEqual => left != right,
                };
                (!holds).then_some(Cause::Compared {
                    operator: *operator,
                    left,
                    right,
                })
            }
        };
        if let Some(cause) = cause {
            return Some(Failure {
                path: &code.path,
                position: *position,
                cause,
            });
        }
    }
    None
}

/// Takes the last value.
#[expect(
    clippy::expect_used,
    reason = "the compiler puts an instruction below those that give its values"
)]
fn take<'a>(values: &mut Vec<Value<'a>>) -> Value<'a> {
    values
        .pop()
        .expect("the compiler puts an instruction below those that give its values")
}
