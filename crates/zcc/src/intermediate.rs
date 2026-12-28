//! Intermediate code: a function as a list of simple steps.
//!
//! This stands between ZC and the processor. There are no expressions inside
//! of each other any more, and no registers yet. For
//! `return paper << 3 | ink;`:
//!
//! ```text
//! u8 mix(u8 ink, u8 paper)
//!   variables: u8 t1, u8 t2
//! start:
//!   t1 = paper << 3                         line 3
//!   t2 = t1 | ink
//!   return t2
//! ```
//!
//! - A step has at most one operation. What it reads are variables and
//!   constants, and it writes one variable.
//! - A *temporary* variable, such as `t1`, is one that the source does not
//!   have. On each way through the function, it is written before it is read.
//! - Steps are in *blocks*. A block runs from its first step to its end, and
//!   only the end says where the function goes on. Nothing jumps into the
//!   middle of a block or out of it.
//! - Only four types are left. `char` and `bool` are `u8` here.
//!
//! Such steps are known as *three-address code*, textbook knowledge. GCC does
//! the same and calls it GIMPLE.

use std::fmt::{self, Display, Formatter};

use crate::messages::Place;
use crate::tree::{BinaryOperation, UnaryOperation};

/// In which column the line of the source stands.
const LINE_COLUMN: usize = 40;

/// A number type says how many bits a value has, and whether it has a sign.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NumberType {
    /// 0 to 255.
    U8,
    /// -128 to 127.
    I8,
    /// 0 to 65535.
    U16,
    /// -32768 to 32767.
    I16,
}

impl NumberType {
    /// Convert a value to this type.
    ///
    /// # Arguments
    /// * `value` - Any number.
    ///
    /// # Returns
    /// Its lower bits, with the sign that they have in this type.
    pub fn convert_value(self, value: i64) -> i64 {
        match self {
            Self::U8 => i64::from(value as u8),
            Self::I8 => i64::from(value as i8),
            Self::U16 => i64::from(value as u16),
            Self::I16 => i64::from(value as i16),
        }
    }
}

/// A function in simple steps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Function {
    /// Its name.
    pub name: String,
    /// The type of its result, or nothing for `void`.
    pub result: Option<NumberType>,
    /// All its variables, the parameters first.
    pub variables: Vec<Variable>,
    /// How many of them are parameters.
    pub parameters: usize,
    /// Its blocks. It begins with the first one.
    pub blocks: Vec<Block>,
}

/// A variable has a value that steps can read and write.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Variable {
    /// Its name. No other one of the function has it.
    pub name: String,
    /// Its type.
    pub kind: NumberType,
    /// Whether the source does not have it.
    pub is_temporary: bool,
}

/// A block is a list of steps that always run together.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    /// Its name. No other one of the function has it.
    pub name: String,
    /// What it does.
    pub steps: Vec<Step>,
    /// How it goes on.
    pub end: End,
    /// Where the statement is that ends it.
    pub place: Place,
}

/// An end says where a function goes on behind a block.
///
/// Other blocks are named by their place on the list of the function.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum End {
    /// Back to the caller, with the result if there is one.
    Return(Option<Value>),
    /// To another block.
    Jump(usize),
    /// To one of two blocks.
    Branch(Comparison, usize, usize),
    /// To the block for a value, or to the last one for all others.
    Switch(Value, Vec<(i64, usize)>, usize),
}

/// A comparison decides about the way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Comparison {
    /// The type of both sides.
    pub kind: NumberType,
    /// How they are compared, such as `<`.
    pub operation: BinaryOperation,
    /// The first side.
    pub left: Value,
    /// The second side.
    pub right: Value,
}

impl End {
    /// List the blocks that can come next.
    ///
    /// # Returns
    /// Their places. One can be there several times.
    pub fn list_targets(&self) -> Vec<usize> {
        let mut end = self.clone();
        let mut targets = Vec::new();
        end.update_targets(|target| {
            targets.push(target);
            target
        });
        targets
    }

    /// Update the places of the blocks that can come next.
    ///
    /// # Arguments
    /// * `find_place` - Finds the new place for an old one.
    pub fn update_targets(
        &mut self,
        mut find_place: impl FnMut(usize) -> usize,
    ) {
        match self {
            Self::Return(_) => {}
            Self::Jump(target) => *target = find_place(*target),
            Self::Branch(_, yes, no) => {
                *yes = find_place(*yes);
                *no = find_place(*no);
            }
            Self::Switch(_, cases, others) => {
                for (_, target) in cases {
                    *target = find_place(*target);
                }
                *others = find_place(*others);
            }
        }
    }
}

/// A step writes one variable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    /// The place of the variable on the list of the function.
    pub target: usize,
    /// What it gets.
    pub kind: StepKind,
    /// Where this is in the source.
    pub place: Place,
}

/// A step kind says how the value of a step comes about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepKind {
    /// The same value.
    Copy(Value),
    /// The value in the type of the target, longer or shorter than before.
    Convert(Value),
    /// `-x` or `~x`.
    Unary(UnaryOperation, Value),
    /// An operation with two values, calculated with this type. For a
    /// comparison, it is the type of what is compared, and the target is 0 or
    /// 1. There is no `&&` and no `||`.
    Binary(NumberType, BinaryOperation, Value, Value),
}

/// A value is what a step can read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Value {
    /// A number.
    Constant(i64),
    /// A variable, by its place on the list of the function.
    Variable(usize),
}

impl Function {
    /// Describe a value.
    ///
    /// # Arguments
    /// * `value` - The value.
    ///
    /// # Returns
    /// The number, or the name of the variable.
    fn describe_value(&self, value: Value) -> String {
        match value {
            Value::Constant(number) => number.to_string(),
            Value::Variable(index) => self.variables[index].name.clone(),
        }
    }

    /// Describe a step.
    ///
    /// # Arguments
    /// * `step` - The step.
    ///
    /// # Returns
    /// Its text, such as `t1 = a + 5`.
    fn describe_step(&self, step: &Step) -> String {
        let target = &self.variables[step.target];
        let value = match step.kind {
            StepKind::Copy(value) => self.describe_value(value),
            StepKind::Convert(value) => {
                format!("({}){}", target.kind, self.describe_value(value))
            }
            StepKind::Unary(operation, value) => {
                format!("{operation}{}", self.describe_value(value))
            }
            StepKind::Binary(_, operation, left, right) => {
                let left = self.describe_value(left);
                format!("{left} {operation} {}", self.describe_value(right))
            }
        };
        format!("{} = {value}", target.name)
    }

    /// Describe the end of a block.
    ///
    /// # Arguments
    /// * `end` - The end.
    ///
    /// # Returns
    /// Its text. A `switch` has several lines.
    fn describe_end(&self, end: &End) -> Vec<String> {
        let get_name = |block: &usize| &self.blocks[*block].name;
        vec![match end {
            End::Return(Some(value)) => {
                format!("return {}", self.describe_value(*value))
            }
            End::Return(None) => "return".to_string(),
            End::Jump(target) => format!("go to {}", get_name(target)),
            End::Branch(comparison, yes, no) => {
                let left = self.describe_value(comparison.left);
                let right = self.describe_value(comparison.right);
                let sign = comparison.operation;
                let (yes, no) = (get_name(yes), get_name(no));
                format!("if {left} {sign} {right} go to {yes}, else {no}")
            }
            End::Switch(value, cases, others) => {
                let mut lines =
                    vec![format!("switch {}", self.describe_value(*value))];
                for (number, target) in cases {
                    let name = get_name(target);
                    lines.push(format!("  {number}: go to {name}"));
                }
                lines.push(format!("  else go to {}", get_name(others)));
                return lines;
            }
        }]
    }
}

/// Build a list of variables with their types.
///
/// # Arguments
/// * `variables` - The variables.
///
/// # Returns
/// The list, `u8 a, u16 b`.
fn build_list(variables: &[Variable]) -> String {
    let texts = variables.iter();
    let texts = texts.map(|found| format!("{} {}", found.kind, found.name));
    texts.collect::<Vec<_>>().join(", ")
}

impl Display for Function {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        let result = self.result.map(|kind| kind.to_string());
        let result = result.unwrap_or_else(|| "void".to_string());
        let (parameters, others) = self.variables.split_at(self.parameters);
        let parameters = build_list(parameters);
        writeln!(formatter, "{result} {}({parameters})", self.name)?;
        if !others.is_empty() {
            writeln!(formatter, "  variables: {}", build_list(others))?;
        }
        for block in &self.blocks {
            writeln!(formatter, "{}:", block.name)?;
            let steps = block.steps.iter();
            let steps = steps.map(|s| (self.describe_step(s), s.place.line));
            let end = self.describe_end(&block.end).into_iter();
            let end = end.map(|text| (text, block.place.line));
            let mut last = 0;
            for (text, line) in steps.chain(end) {
                // The line only stands where a new one begins.
                if line == last {
                    writeln!(formatter, "  {text}")?;
                } else {
                    writeln!(formatter, "  {text:<LINE_COLUMN$}line {line}")?;
                }
                last = line;
            }
        }
        Ok(())
    }
}

impl Display for NumberType {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::U8 => "u8",
            Self::I8 => "i8",
            Self::U16 => "u16",
            Self::I16 => "i16",
        })
    }
}
