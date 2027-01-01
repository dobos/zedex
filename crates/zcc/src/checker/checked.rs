//! Statements whose expressions have their types.
//!
//! This is what the checker hands to the next stage. The tree of the parser
//! says what was written, this one what it means:
//!
//! | Source | Here |
//! |---|---|
//! | `while`, `do`, `for` | one kind of loop: condition, body and steps |
//! | `for (u8 i = 0; ...)` | a block with the variable and the loop |
//! | `case SIZE + 1:` | the number |
//! | `const u8 SIZE = 4;` | nothing, `SIZE` is 4 wherever it stands |
//! | `i` in two blocks | two variables, each with a number of its own |
//!
//! A statement with a mistake in it is left out. There was a message then, and
//! no later stage sees such a program.

use super::scopes::Local;
use super::typed::Typed;
use super::types::{KnownKind, KnownType};
use crate::intermediate::{Convention, Location, Placement};
use crate::messages::Place;

/// A checked function is all that the next stage has to know about one.
pub(crate) struct CheckedFunction<'a> {
    /// Its name.
    pub name: &'a str,
    /// Where it is.
    pub location: Location,
    /// Where its strings and other constants without a name go.
    pub constants: Option<Placement>,
    /// How many of the locals are parameters. They are the first ones.
    pub parameters: usize,
    /// The type of its result.
    pub result: &'a KnownKind,
    /// Whether it has nothing but its `asm` blocks.
    pub is_naked: bool,
    /// Whether it is `inline`.
    pub is_inline: bool,
    /// Whether the hardware calls it.
    pub is_interrupt: bool,
    /// What its attributes say about its calls.
    pub convention: Convention,
    /// The registers that all `asm` blocks without a list change, if they are
    /// listed.
    pub changes: Option<Vec<String>>,
    /// All parameters and variables.
    pub locals: &'a [Local],
    /// What it does.
    pub statements: &'a [CheckedStatement],
}

/// A checked statement is one whose meaning is known.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CheckedStatement {
    /// What it is.
    pub kind: CheckedKind,
    /// Where it begins.
    pub place: Place,
}

/// A checked kind says what a statement does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CheckedKind {
    /// Statements that run one after the other.
    Block(Vec<CheckedStatement>),
    /// New variables. Constant numbers are not among them.
    Variables(Vec<NewVariable>),
    /// An assignment, a step or a call.
    Action(Typed),
    /// The end of the function, with its result if it has one.
    Return(Option<Typed>),
    /// What runs if no condition before was true, and at the end what runs if
    /// none is.
    If(Vec<CheckedBranch>, Option<Box<CheckedStatement>>),
    /// A loop of any kind.
    Loop(CheckedLoop),
    /// The value and the cases for it.
    Switch(Typed, Vec<CheckedCase>),
    /// The end of the loop or `switch` around it.
    Break,
    /// The next round of the loop around it.
    Continue,
    /// A jump to the case with this value, or to `default` without one.
    Goto(Option<i64>),
    /// An `asm` block.
    Assembly(CheckedAssembly),
}

impl CheckedKind {
    /// List what a statement consists of.
    ///
    /// # Returns
    /// The statements and the expressions directly in it.
    pub fn list_parts(&self) -> (Vec<&CheckedStatement>, Vec<&Typed>) {
        match self {
            Self::Block(statements) => (statements.iter().collect(), vec![]),
            Self::Variables(variables) => {
                let values = variables.iter();
                (vec![], values.filter_map(|v| v.value.as_ref()).collect())
            }
            Self::Action(value) => (vec![], vec![value]),
            Self::Return(value) => (vec![], value.iter().collect()),
            Self::If(branches, otherwise) => {
                let bodies = branches.iter().map(|branch| &branch.body);
                let values = branches.iter().map(|branch| &branch.condition);
                (
                    bodies.chain(otherwise.as_deref()).collect(),
                    values.collect(),
                )
            }
            Self::Loop(parts) => {
                let body = std::iter::once(&*parts.body);
                (
                    body.chain(&parts.steps).collect(),
                    parts.condition.iter().collect(),
                )
            }
            Self::Switch(value, cases) => {
                let statements = cases.iter().flat_map(|c| &c.statements);
                (statements.collect(), vec![value])
            }
            Self::Break
            | Self::Continue
            | Self::Goto(_)
            | Self::Assembly(..) => (vec![], vec![]),
        }
    }
}

/// A checked variable is one outside of functions that has a place in memory.
pub(crate) struct CheckedVariable<'a> {
    /// Its name.
    pub name: &'a str,
    /// Where it is.
    pub location: Location,
    /// Where the strings in its start value go.
    pub constants: Option<Placement>,
    /// Its type.
    pub known: &'a KnownType,
    /// Whether it is not from this program.
    pub is_external: bool,
    /// Its start value, if it has one.
    pub value: Option<&'a Typed>,
}

/// A new variable is one that begins to exist.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NewVariable {
    /// Its place among the locals of the function.
    pub local: usize,
    /// Whether it is kept when the function has ended. Then its value is
    /// stored with the program and set only once.
    pub is_static: bool,
    /// Its place in memory, if it is static and the source says it.
    pub placement: Option<Placement>,
    /// Its start value, if it has one.
    pub value: Option<Typed>,
}

/// A checked assembly is an `asm` block whose names have a meaning.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CheckedAssembly {
    /// The registers that it changes, if they are listed.
    pub changes: Option<Vec<String>>,
    /// The text, in pieces.
    pub parts: Vec<CheckedPart>,
    /// The line of the source in which the text begins.
    pub line: usize,
}

/// A checked part is a piece of an `asm` block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CheckedPart {
    /// Text for the target. Constant numbers are a part of it.
    Text(String),
    /// A local variable, by its place among the locals of the function. If it
    /// is static, this is its address, and otherwise its distance in the frame
    /// with a sign.
    Local(usize),
    /// The address of something with a name outside of functions.
    Name(String),
}

/// A checked branch is a condition with what it decides about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CheckedBranch {
    /// When it runs.
    pub condition: Typed,
    /// What runs.
    pub body: CheckedStatement,
}

/// A checked loop is repeated as long as its condition is true.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CheckedLoop {
    /// The condition. Without one, it never ends by itself.
    pub condition: Option<Typed>,
    /// Whether the first round needs no condition, as with `do`.
    pub is_body_first: bool,
    /// What is repeated.
    pub body: Box<CheckedStatement>,
    /// What runs behind the body, also after `continue`.
    pub steps: Vec<CheckedStatement>,
}

/// A checked case is one part of a `switch`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CheckedCase {
    /// The values for which it runs. `default` has none.
    pub values: Vec<i64>,
    /// What runs. Without a jump at its end, the next case follows.
    pub statements: Vec<CheckedStatement>,
}

#[cfg(test)]
#[path = "../../tests/unit/checker/test_checked.rs"]
mod tests;
