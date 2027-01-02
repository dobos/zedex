//! Running intermediate code on this computer.
//!
//! This is a machine in software whose instructions are the steps. It has a
//! table with the values of all variables, and does one step after the other:
//! read the values, calculate, write the result. At the end of a block, it
//! goes on with the next one. For a call, a new machine begins with a table of
//! its own, and this one waits. So a function can be tried before there is any
//! code for the Z80, and its result compared with what the Z80 calculates
//! later.
//!
//! What has an address is in `memory`.
//!
//! It is only a tool for looking and testing (D217). No other stage uses it.

mod memory;

use std::thread;

use crate::constants::{calculate_binary, calculate_unary, calculate_value};
use crate::directives::Definitions;
use crate::intermediate::{
    ADDRESS_TYPE, CONSTANT_GETTER, Calculation, Call, CallArgument, Called,
    Comparison, End, Function, NumberType, Parameter, STRING_GETTER, Step,
    StepKind, Value, Variable,
};
use crate::lexer::read_tokens;
use crate::lowering::Translation;
use crate::messages::Place;
use crate::parser::parse_expression;
use crate::target::INITIALIZER_NAME;
use crate::tree::{Argument, BinaryOperation, ExpressionKind};
use memory::Callback;
pub use memory::Memory;

/// From here on, a shift leaves nothing but the sign.
const MAXIMUM_SHIFT: i64 = 31;

/// How many steps a call with `--run` can take. More probably means that it
/// never ends.
const MAXIMUM_STEPS: usize = 10_000_000;

/// How many calls can be inside of each other. The stack of a Spectrum would
/// be full long before.
const MAXIMUM_DEPTH: usize = 500;

/// How many bytes of stack the interpreter gets on this computer. This is much
/// more than it needs for so many calls.
const STACK_SIZE: usize = 0x200_0000;

/// A fault is something that a function did wrong while it ran.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fault {
    /// Where it is in the source.
    pub place: Place,
    /// What went wrong.
    pub text: String,
}

/// A runner has all that the functions of a program share while they run.
struct Runner<'a> {
    program: &'a Translation,
    memory: &'a mut Memory,
    /// How many steps there were so far.
    steps: usize,
    /// How many functions run at the moment. Each was called by the one before.
    depth: usize,
}

impl<'a> Runner<'a> {
    /// Find a function that can run.
    ///
    /// # Arguments
    /// * `name` - Its name.
    ///
    /// # Returns
    /// The function.
    ///
    /// # Errors
    /// Fails if it has a gap, or no code in this program.
    fn find_function(&self, name: &str) -> Result<&'a Function, String> {
        let mut functions = self.program.functions.iter();
        let found = functions.find(|function| match function {
            Ok(function) => function.name == name,
            Err(gap) => gap.name == name,
        });
        match found {
            Some(Ok(function)) => Ok(function),
            Some(Err(gap)) => Err(gap.to_string()),
            None => Err(format!("there is no function {name} with code")),
        }
    }

    /// Run a function.
    ///
    /// # Arguments
    /// * `function` - The function.
    /// * `arguments` - What it gets. The numbers have the type of their
    ///   parameter already, and the addresses are known.
    ///
    /// # Returns
    /// Its result if it has one, and then its further results.
    ///
    /// # Errors
    /// Fails if it divides by 0, reads a variable or memory without a value,
    /// ends without the result that it should have, or does not end.
    fn run_function(
        &mut self,
        function: &Function,
        arguments: &[Received],
    ) -> Result<Vec<i64>, Fault> {
        let memory = &mut *self.memory;
        let items = function.items.iter().map(|item| {
            if item.is_local {
                memory.place_item(&item.name, item.size, true)
            } else {
                memory.find_address(&item.name)
            }
        });
        let items: Vec<Result<i64, String>> = items.collect();
        let mut values = vec![None; function.variables.len()];
        let parameters = function.parameters.iter();
        let inputs = parameters.filter(|p| !matches!(p, Parameter::Output(_)));
        for (parameter, argument) in inputs.zip(arguments) {
            match (*parameter, argument) {
                (
                    Parameter::Input(variable)
                    | Parameter::ResultAddress(variable),
                    Received::Number(value),
                ) => values[variable] = Some(*value),
                (Parameter::Bytes(item), Received::Bytes(source)) => {
                    // Without a place, reading it will be reported.
                    if let Ok(target) = items[item] {
                        let size = function.items[item].size;
                        self.memory.copy_bytes(size, target, *source);
                    }
                }
                _ => {}
            }
        }
        self.depth += 1;
        let machine = Machine {
            function,
            values,
            items: items.clone(),
            runner: self,
        };
        let result = machine.run_blocks();
        self.depth -= 1;
        for (item, address) in function.items.iter().zip(items) {
            if let (true, Ok(address)) = (item.is_local, address) {
                self.memory.remove_item(address);
            }
        }
        result
    }
}

/// Something received is what a function gets when it is called.
enum Received {
    /// A number or an address.
    Number(i64),
    /// The bytes at this address.
    Bytes(i64),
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
/// The result of the function if it has one, and then its further results.
///
/// # Errors
/// Fails if this is no call, if the function does not exist, has a gap or gets
/// wrong arguments, or if something goes wrong while it runs.
pub fn run_call(
    text: &str,
    program: &Translation,
    definitions: &Definitions,
    memory: &mut Memory,
) -> Result<Vec<i64>, String> {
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
    let mut runner = Runner {
        program,
        memory,
        steps: 0,
        depth: 0,
    };
    let function = runner.find_function(name)?;
    let parameters = &function.parameters;
    if let Some(Parameter::ResultAddress(_)) = parameters.first() {
        return Err(format!(
            "{name} returns a struct or a string, which has no number"
        ));
    }
    if arguments.len() != parameters.len() {
        let (expected, count) = (parameters.len(), arguments.len());
        let unit = if expected == 1 { "" } else { "s" };
        return Err(format!(
            "{name} needs {expected} argument{unit}, not {count}"
        ));
    }
    let mut values = Vec::new();
    for (argument, parameter) in arguments.iter().zip(parameters) {
        let variable = match (argument, *parameter) {
            (Argument::IgnoredResult, Parameter::Output(_)) => continue,
            (_, Parameter::Output(variable)) => {
                let result = &function.variables[variable].name;
                return Err(format!("{result} is a result, so write out"));
            }
            (Argument::Value(_), Parameter::Input(variable)) => variable,
            _ => return Err("only numbers are possible here".to_string()),
        };
        let Argument::Value(argument) = argument else {
            continue;
        };
        let find_value = |name: &str| definitions.get(name).copied();
        let value = calculate_value(argument, &find_value)
            .map_err(|problem| problem.text)?;
        let Variable { name, kind, .. } = &function.variables[variable];
        if kind.convert_value(value) != value {
            return Err(format!("{value} does not fit into {kind} {name}"));
        }
        values.push(Received::Number(value));
    }
    // A call in the program is one here, too, so the stack has to be large.
    let result = thread::scope(|scope| {
        let builder = thread::Builder::new().stack_size(STACK_SIZE);
        let run = || runner.run_function(function, &values);
        let running = builder.spawn_scoped(scope, run);
        let running = running.map_err(|error| error.to_string())?;
        let ended = running.join();
        ended.map_err(|_| "the interpreter has a mistake".to_string())
    });
    result?
        .map_err(|fault| format!("line {}: {}", fault.place.line, fault.text))
}

/// A machine runs one function.
struct Machine<'a, 'b> {
    function: &'a Function,
    /// The value of each variable, if it has one.
    values: Vec<Option<i64>>,
    /// The address of each item, or why it has none.
    items: Vec<Result<i64, String>>,
    runner: &'a mut Runner<'b>,
}

impl Machine<'_, '_> {
    /// Run the blocks of the function.
    ///
    /// # Returns
    /// Its results.
    ///
    /// # Errors
    /// Fails as `Runner::run_function`.
    fn run_blocks(mut self) -> Result<Vec<i64>, Fault> {
        let function = self.function;
        let expected = function.list_result_types().len();
        let mut block = &function.blocks[0];
        loop {
            let place = block.place;
            for step in &block.steps {
                self.execute_step(step)?;
            }
            self.runner.steps += block.steps.len() + 1;
            if self.runner.steps > MAXIMUM_STEPS {
                let text = format!("no end after {MAXIMUM_STEPS} steps");
                return Err(Fault { place, text });
            }
            let next = match &block.end {
                End::Return(values) if values.len() == expected => {
                    let values = values.iter();
                    return values
                        .map(|v| self.read_value(*v, place))
                        .collect();
                }
                End::Return(_) => {
                    let text =
                        format!("{} ends without a result", function.name);
                    return Err(Fault { place, text });
                }
                End::Nowhere => {
                    let text = "a [noreturn] function came back".to_string();
                    return Err(Fault { place, text });
                }
                End::Jump(target) => *target,
                End::Branch(comparison, yes, no) => {
                    let left = self.read_value(comparison.left, place)?;
                    let right = self.read_value(comparison.right, place)?;
                    let Comparison {
                        kind, operation, ..
                    } = *comparison;
                    let is_true =
                        calculate_step(kind, operation, left, right, place)?
                            != 0;
                    if is_true { *yes } else { *no }
                }
                End::Switch(value, cases, others) => {
                    let value = self.read_value(*value, place)?;
                    let mut cases = cases.iter();
                    let found = cases.find(|(number, _)| *number == value);
                    found.map_or(*others, |(_, target)| *target)
                }
            };
            block = &function.blocks[next];
        }
    }

    /// Execute a call.
    ///
    /// # Arguments
    /// * `call` - The call.
    /// * `place` - Where it is.
    ///
    /// # Errors
    /// Fails if the function cannot run, or if something goes wrong in it.
    fn execute_call(&mut self, call: &Call, place: Place) -> Result<(), Fault> {
        let mut arguments = Vec::new();
        let name = match &call.function {
            Called::Function(name) | Called::Inserted(name) => Ok(name.clone()),
            Called::Pointer(address) => {
                let address = self.read_value(*address, place)?;
                let memory = &self.runner.memory;
                match memory.find_callback(address).cloned() {
                    Some(Callback { name, value })
                        if [STRING_GETTER, CONSTANT_GETTER]
                            .contains(&&*name) =>
                    {
                        return self.ask_callback(call, value, place);
                    }
                    Some(Callback { name, value }) => {
                        arguments.push(Received::Number(value));
                        Ok(name)
                    }
                    None => memory.find_function(address),
                }
            }
        };
        let function = name.and_then(|name| self.runner.find_function(&name));
        // The one of the compiler has no code here.
        if function.is_err()
            && let Called::Inserted(name) = &call.function
            && name == INITIALIZER_NAME
        {
            let program = self.runner.program;
            let stored = self.runner.memory.store_start_values(program);
            return stored.map_err(|text| Fault { place, text });
        }
        let function = function.map_err(|text| Fault { place, text })?;
        if self.runner.depth >= MAXIMUM_DEPTH {
            let text =
                format!("more than {MAXIMUM_DEPTH} calls inside of each other");
            return Err(Fault { place, text });
        }
        for argument in &call.arguments {
            arguments.push(match argument {
                CallArgument::Value(value) => {
                    Received::Number(self.read_value(*value, place)?)
                }
                CallArgument::Bytes(_, address) => {
                    Received::Bytes(self.read_value(*address, place)?)
                }
            });
        }
        let results = self.runner.run_function(function, &arguments)?;
        for (variable, result) in call.results.iter().zip(results) {
            if let Some(variable) = variable {
                self.values[*variable] = Some(result);
            }
        }
        Ok(())
    }

    /// Ask the callback for a whole string. The library of the program has
    /// nothing to do with it here.
    ///
    /// # Arguments
    /// * `call` - The call, with the number of the piece.
    /// * `string` - The address of the string, which is the only piece.
    /// * `place` - Where the call is.
    ///
    /// # Errors
    /// Fails if the number has no value.
    fn ask_callback(
        &mut self,
        call: &Call,
        string: i64,
        place: Place,
    ) -> Result<(), Fault> {
        let mut number = 0;
        if let Some(CallArgument::Value(value)) = call.arguments.first() {
            number = self.read_value(*value, place)?;
        }
        let results = [i64::from(number == 0), string];
        for (variable, result) in call.results.iter().zip(results) {
            if let Some(variable) = variable {
                self.values[*variable] = Some(result);
            }
        }
        Ok(())
    }

    /// Execute a step.
    ///
    /// # Arguments
    /// * `step` - The step.
    ///
    /// # Errors
    /// Fails if it has no result.
    fn execute_step(&mut self, step: &Step) -> Result<(), Fault> {
        let place = step.place;
        let (target, calculation) = match &step.kind {
            StepKind::Calculate(target, calculation) => (*target, *calculation),
            StepKind::Store(kind, address, value) => {
                let address = self.read_value(*address, place)?;
                let value = self.read_value(*value, place)?;
                self.runner.memory.store(*kind, address, value);
                return Ok(());
            }
            StepKind::Copy(size, target, source) => {
                let target = self.read_value(*target, place)?;
                let source = self.read_value(*source, place)?;
                self.runner.memory.copy_bytes(*size, target, source);
                return Ok(());
            }
            StepKind::CopyString(size, left, target, source) => {
                let left = self.read_value(*left, place)?;
                let target = self.read_value(*target, place)?;
                let source = self.read_value(*source, place)?;
                let used = size - left + 1;
                self.runner.memory.copy_bytes(used, target, source);
                return Ok(());
            }
            StepKind::Clear(size, address) => {
                let address = self.read_value(*address, place)?;
                self.runner.memory.write_zeros(*size, address);
                return Ok(());
            }
            StepKind::String(operation, values, results) => {
                let values = values.iter().map(|v| self.read_value(*v, place));
                let values = values.collect::<Result<Vec<_>, _>>()?;
                let memory = &mut self.runner.memory;
                let found = memory.execute_string(*operation, &values);
                let found = found.map_err(|text| Fault { place, text })?;
                for (result, value) in results.iter().zip(found) {
                    if let Some(result) = result {
                        self.values[*result] = Some(value);
                    }
                }
                return Ok(());
            }
            StepKind::Callback(name, address, value) => {
                let address = self.read_value(*address, place)?;
                let value = self.read_value(*value, place)?;
                self.runner.memory.add_callback(address, name, value);
                return Ok(());
            }
            StepKind::Call(call) => return self.execute_call(call, place),
            StepKind::Assembly(..) => {
                let text = "asm only runs on the Z80".to_string();
                return Err(Fault { place, text });
            }
        };
        let kind = self.function.variables[target].kind;
        let result = match calculation {
            Calculation::Load(address) => {
                let address = self.read_value(address, place)?;
                let value = self.runner.memory.load(kind, address);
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
