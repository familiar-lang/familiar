use std::mem::replace;
use std::rc::Rc;
use std::slice::Iter;

use crate::problems::Position;

/// The most calls that may be open at once in a test, so that a function that calls itself without end is a fault.
const CALL_LIMIT: usize = 10_000;

/// The most values that may stand on the stack when a call starts, its arguments included. `CALL_LIMIT` alone doesn't bound memory, since one function can hold as many values as its source is long.
const VALUE_LIMIT: usize = 1_000_000;

/// Holds only what the machine can run.
pub(crate) struct Program {
    pub(crate) tests: Vec<Test>,
    /// The code of each ends in a `Return`.
    pub(crate) functions: Vec<Code>,
}

pub(crate) struct Test {
    pub(crate) name: String,
    /// The place of its name.
    pub(crate) position: Position,
    pub(crate) code: Code,
}

pub(crate) struct Code {
    pub(crate) path: Rc<str>,
    /// One that takes values stands below those that give them.
    pub(crate) instructions: Vec<(Instruction, Position)>,
}

/// A `Bool` and a `String` give their value. One that gives a value puts it on the stack, and one that takes a value takes it off.
pub(crate) enum Instruction {
    Bool(bool),
    String(String),
    /// Gives a parameter or a local, by its place among the values of its call or test, the parameters first.
    Load(usize),
    /// Takes the two sides, the left one given first, and gives a `Bool`.
    Compare(Operator),
    /// Runs a function. The last values given are its arguments.
    Call {
        /// Its place in `Program::functions`.
        function: usize,
        arguments: usize,
    },
    /// Ends the call. The last value given takes the place of all the call's values, the arguments included.
    Return,
    /// Takes the last value given.
    Expect,
    /// Takes the two sides of a comparison, the left one given first.
    ExpectCompared(Operator),
}

#[derive(Clone, Copy)]
pub(crate) enum Operator {
    Equal,
    NotEqual,
}

impl Operator {
    fn holds(self, left: &Value, right: &Value) -> bool {
        match self {
            Operator::Equal => left == right,
            Operator::NotEqual => left != right,
        }
    }
}

#[derive(Clone, PartialEq)]
pub(crate) enum Value<'a> {
    Bool(bool),
    String(&'a str),
}

/// The `expect` that doesn't hold or the call that is a fault, and why.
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
    /// Its reason is a sentence that doesn't say that it is a fault.
    Fault(String),
}

/// A call that is open, or the test.
struct Frame<'a> {
    path: &'a str,
    /// Those still to run.
    instructions: Iter<'a, (Instruction, Position)>,
    /// Where its values start on the stack.
    start: usize,
}

impl<'a> Frame<'a> {
    fn new(code: &'a Code, start: usize) -> Self {
        Self {
            path: &code.path,
            instructions: code.instructions.iter(),
            start,
        }
    }
}

/// `test` is one of `program`'s. `None` when it passes.
#[expect(
    clippy::expect_used,
    reason = "the compiler gives each name and each call the place of what it means, and only a function a `Return`"
)]
pub(crate) fn run<'a>(program: &'a Program, test: &'a Test) -> Option<Failure<'a>> {
    let mut values = Vec::new();
    let mut frame = Frame::new(&test.code, 0);
    // The frames around `frame`, the innermost last. The first is the test's, so there are as many as there are open calls.
    let mut around = Vec::new();
    while let Some((instruction, position)) = frame.instructions.next() {
        let failure = |cause| {
            Some(Failure {
                path: frame.path,
                position: *position,
                cause,
            })
        };
        match instruction {
            Instruction::Bool(value) => values.push(Value::Bool(*value)),
            Instruction::String(value) => values.push(Value::String(value)),
            Instruction::Load(place) => {
                let value = values.iter().skip(frame.start).nth(*place).cloned();
                values.push(value.expect("a name stands below what gives its value"));
            }
            Instruction::Compare(operator) => {
                let right = pop(&mut values);
                let left = pop(&mut values);
                values.push(Value::Bool(operator.holds(&left, &right)));
            }
            Instruction::Call {
                function,
                arguments,
            } => {
                if around.len() >= CALL_LIMIT {
                    let limit = with_commas(CALL_LIMIT);
                    let reason = format!(
                        "Calls are nested more than {limit} deep, as when a function calls itself without end."
                    );
                    return failure(Cause::Fault(reason));
                }
                if values.len() > VALUE_LIMIT {
                    let limit = with_commas(VALUE_LIMIT);
                    let reason = format!(
                        "Nested calls hold more than {limit} values, as when a function calls itself without end."
                    );
                    return failure(Cause::Fault(reason));
                }
                let code = program.functions.get(*function);
                let code = code.expect("a call has the place of its function");
                let start = values.len().checked_sub(*arguments);
                let start = start.expect("a call stands below its arguments");
                around.push(replace(&mut frame, Frame::new(code, start)));
            }
            Instruction::Return => {
                let value = pop(&mut values);
                values.truncate(frame.start);
                values.push(value);
                frame = around.pop().expect("only a function has a `Return`");
            }
            Instruction::Expect => {
                if pop(&mut values) != Value::Bool(true) {
                    return failure(Cause::False);
                }
            }
            Instruction::ExpectCompared(operator) => {
                let right = pop(&mut values);
                let left = pop(&mut values);
                if !operator.holds(&left, &right) {
                    return failure(Cause::Compared {
                        operator: *operator,
                        left,
                        right,
                    });
                }
            }
        }
    }
    None
}

/// As a sentence writes it, such as 10,000.
fn with_commas(number: usize) -> String {
    if number < 1_000 {
        return number.to_string();
    }
    format!("{},{:03}", with_commas(number / 1_000), number % 1_000)
}

#[expect(
    clippy::expect_used,
    reason = "the compiler puts an instruction below those that give its values"
)]
fn pop<'a>(values: &mut Vec<Value<'a>>) -> Value<'a> {
    values
        .pop()
        .expect("the compiler puts an instruction below those that give its values")
}
