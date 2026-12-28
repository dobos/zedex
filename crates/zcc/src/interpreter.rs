//! Running intermediate code on this computer.
//!
//! This is a machine in software whose instructions are the steps. It has a
//! table with the values of all variables, and does one step after the other:
//! read the values, calculate, write the result. At the end of a block, it
//! goes on with the next one. So a function can be tried
//! before there is any code for the Z80, and its result compared with what
//! the Z80 calculates later.
//!
//! What has an address is in `memory`.
//!
//! It is only a tool for looking and testing (D217). No other stage uses it.

mod memory;

use crate::constants::{calculate_binary, calculate_unary, calculate_value};
use crate::directives::Definitions;
use crate::intermediate::{
    ADDRESS_TYPE, Calculation, Comparison, End, Function, NumberType, Step,
    StepKind, Value,
};
use crate::lexer::read_tokens;
use crate::lowering::Translation;
use crate::messages::Place;
use crate::parser::parse_expression;
use crate::tree::{Argument, BinaryOperation, ExpressionKind};
pub use memory::Memory;

/// From here on, a shift leaves nothing but the sign.
const MAXIMUM_SHIFT: i64 = 31;

/// How many steps a function can take. More probably means that it never ends.
const MAXIMUM_STEPS: usize = 10_000_000;

/// A fault is something that a function did wrong while it ran.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fault {
    /// Where it is in the source.
    pub place: Place,
    /// What went wrong.
    pub text: String,
}

/// Run a function.
///
/// # Arguments
/// * `function` - The function.
/// * `arguments` - The values of its parameters, each with its type already.
/// * `memory` - The memory. What the function stores in global variables stays
///   there.
///
/// # Returns
/// Its result, or nothing if it has none.
///
/// # Errors
/// Fails if it divides by 0, reads a variable or memory without a value, ends
/// without the result that it should have, or does not end.
pub fn run_function(
    function: &Function,
    arguments: &[i64],
    memory: &mut Memory,
) -> Result<Option<i64>, Fault> {
    let items = function.items.iter().map(|item| {
        if item.is_local {
            memory.place_item(&item.name, item.size, true)
        } else {
            memory.find_address(&item.name)
        }
    });
    let items = items.collect();
    let machine = Machine {
        function,
        values: arguments.iter().copied().map(Some).collect(),
        items,
        memory: &mut *memory,
    };
    let result = run_machine(machine);
    memory.remove_locals();
    result
}

/// Run the function of a machine.
///
/// # Arguments
/// * `machine` - The machine with the arguments.
///
/// # Returns
/// The result of the function, or nothing if it has none.
///
/// # Errors
/// Fails as `run_function`.
fn run_machine(mut machine: Machine) -> Result<Option<i64>, Fault> {
    let function = machine.function;
    machine.values.resize(function.variables.len(), None);
    let mut block = &function.blocks[0];
    let mut count = 0;
    loop {
        let place = block.place;
        for step in &block.steps {
            machine.execute_step(step)?;
        }
        count += block.steps.len() + 1;
        if count > MAXIMUM_STEPS {
            let text = format!("no end after {MAXIMUM_STEPS} steps");
            return Err(Fault { place, text });
        }
        let next = match &block.end {
            End::Return(None) if function.result.is_some() => {
                let text = format!("{} ends without a result", function.name);
                return Err(Fault { place, text });
            }
            End::Return(value) => {
                let value = value.map(|v| machine.read_value(v, place));
                return value.transpose();
            }
            End::Jump(target) => *target,
            End::Branch(comparison, yes, no) => {
                let left = machine.read_value(comparison.left, place)?;
                let right = machine.read_value(comparison.right, place)?;
                let Comparison {
                    kind, operation, ..
                } = *comparison;
                let is_true =
                    calculate_step(kind, operation, left, right, place)? != 0;
                if is_true { *yes } else { *no }
            }
            End::Switch(value, cases, others) => {
                let value = machine.read_value(*value, place)?;
                let mut cases = cases.iter();
                let found = cases.find(|(number, _)| *number == value);
                found.map_or(*others, |(_, target)| *target)
            }
        };
        block = &function.blocks[next];
    }
}

/// Run a function as `--run` asks for it.
///
/// # Arguments
/// * `text` - A call, such as `mix(1, 6)`.
/// * `program` - All functions, or what is missing for them.
/// * `definitions` - The names that the arguments can use.
/// * `memory` - The memory of the program. Several calls can use it one after
///   the other.
///
/// # Returns
/// The result of the function, if it has one.
///
/// # Errors
/// Fails if this is no call, if the function does not exist, has a gap or gets
/// wrong arguments, or if something goes wrong while it runs.
pub fn run_call(
    text: &str,
    program: &Translation,
    definitions: &Definitions,
    memory: &mut Memory,
) -> Result<Option<i64>, String> {
    let (tokens, problems) = read_tokens(text.as_bytes());
    if let Some(problem) = problems.first() {
        return Err(problem.text.clone());
    }
    let call = parse_expression(&tokens).map_err(|problem| problem.text)?;
    let no_call = || "this is no call, as in f(1, 2)".to_string();
    let ExpressionKind::Call(called, arguments) = &call.kind else {
        return Err(no_call());
    };
    let ExpressionKind::Name(name) = &called.kind else {
        return Err(no_call());
    };
    let mut found =
        program.functions.iter().filter(|function| match function {
            Ok(function) => function.name == *name,
            Err(gap) => gap.name == *name,
        });
    let function = match found.next() {
        Some(Ok(function)) => function,
        Some(Err(gap)) => return Err(gap.to_string()),
        None => return Err(format!("there is no function {name} with code")),
    };
    let parameters = &function.variables[..function.parameters];
    if arguments.len() != parameters.len() {
        let (expected, count) = (parameters.len(), arguments.len());
        let unit = if expected == 1 { "" } else { "s" };
        return Err(format!(
            "{name} needs {expected} argument{unit}, not {count}"
        ));
    }
    let mut values = Vec::new();
    for (argument, parameter) in arguments.iter().zip(parameters) {
        let Argument::Value(argument) = argument else {
            return Err("only numbers are possible here".to_string());
        };
        let find_value = |name: &str| definitions.get(name).copied();
        let value = calculate_value(argument, &find_value)
            .map_err(|problem| problem.text)?;
        if parameter.kind.convert_value(value) != value {
            let (name, kind) = (&parameter.name, parameter.kind);
            return Err(format!("{value} does not fit into {kind} {name}"));
        }
        values.push(value);
    }
    run_function(function, &values, memory)
        .map_err(|fault| format!("line {}: {}", fault.place.line, fault.text))
}

/// A machine runs one function.
struct Machine<'a> {
    function: &'a Function,
    /// The value of each variable, if it has one.
    values: Vec<Option<i64>>,
    /// The address of each item, or why it has none.
    items: Vec<Result<i64, String>>,
    memory: &'a mut Memory,
}

impl Machine<'_> {
    /// Execute a step.
    ///
    /// # Arguments
    /// * `step` - The step.
    ///
    /// # Errors
    /// Fails if it has no result.
    fn execute_step(&mut self, step: &Step) -> Result<(), Fault> {
        let place = step.place;
        let (target, calculation) = match step.kind {
            StepKind::Calculate(target, calculation) => (target, calculation),
            StepKind::Store(kind, address, value) => {
                let address = self.read_value(address, place)?;
                let value = self.read_value(value, place)?;
                self.memory.store(kind, address, value);
                return Ok(());
            }
            StepKind::Copy(size, target, source) => {
                let target = self.read_value(target, place)?;
                let source = self.read_value(source, place)?;
                self.memory.copy_bytes(size, target, source);
                return Ok(());
            }
            StepKind::Clear(size, address) => {
                let address = self.read_value(address, place)?;
                self.memory.write_zeros(size, address);
                return Ok(());
            }
        };
        let kind = self.function.variables[target].kind;
        let result = match calculation {
            Calculation::Load(address) => {
                let address = self.read_value(address, place)?;
                let value = self.memory.load(kind, address);
                value.map_err(|text| Fault { place, text })?
            }
            Calculation::Copy(value) | Calculation::Convert(value) => {
                self.read_value(value, place)?
            }
            Calculation::Unary(operation, value) => {
                let value = self.read_value(value, place)?;
                let result = calculate_unary(operation, value);
                result.ok_or_else(|| Fault {
                    place,
                    text: format!("{operation} has no result here"),
                })?
            }
            Calculation::Binary(shared, operation, left, right) => {
                let left = self.read_value(left, place)?;
                let right = self.read_value(right, place)?;
                calculate_step(shared, operation, left, right, place)?
            }
        };
        self.values[target] = Some(kind.convert_value(result));
        Ok(())
    }

    /// Read a value.
    ///
    /// # Arguments
    /// * `value` - A number or a variable.
    /// * `place` - Where it is needed.
    ///
    /// # Returns
    /// The number.
    ///
    /// # Errors
    /// Fails if the variable was never written, or an item has no address.
    fn read_value(&self, value: Value, place: Place) -> Result<i64, Fault> {
        match value {
            Value::Constant(number) => Ok(number),
            Value::Variable(index) => self.values[index].ok_or_else(|| Fault {
                place,
                text: format!(
                    "{} has no value yet",
                    self.function.variables[index].name
                ),
            }),
            Value::Address(item, distance) => {
                let address = self.items[item].clone();
                let address = address.map_err(|text| Fault { place, text })?;
                Ok(ADDRESS_TYPE.convert_value(address + distance))
            }
        }
    }
}

/// Calculate an operation with two values.
///
/// # Arguments
/// * `kind` - The type with which it is calculated.
/// * `operation` - The operation.
/// * `left` - The first value.
/// * `right` - The second value.
/// * `place` - Where it is.
///
/// # Returns
/// The result, with the bits that the type has.
///
/// # Errors
/// Fails for a division by 0.
fn calculate_step(
    kind: NumberType,
    operation: BinaryOperation,
    left: i64,
    right: i64,
    place: Place,
) -> Result<i64, Fault> {
    let right = match operation {
        BinaryOperation::ShiftLeft | BinaryOperation::ShiftRight => {
            NumberType::U16.convert_value(right).min(MAXIMUM_SHIFT)
        }
        _ => right,
    };
    match calculate_binary(operation, left, right, place) {
        Ok(result) => Ok(kind.convert_value(result)),
        Err(problem) => Err(Fault {
            place,
            text: problem.text,
        }),
    }
}

#[cfg(test)]
#[path = "../tests/unit/test_interpreter.rs"]
mod tests;
