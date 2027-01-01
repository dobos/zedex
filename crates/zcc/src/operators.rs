//! Operators without an instruction become calls.
//!
//! Which operators these are, the target knows. For the others, the program
//! has functions with fixed names (D128):
//!
//! | Step | Call |
//! |---|---|
//! | `t = a * b` | `t = call multiply_u16(a, b)` |
//! | `t = a / b` | `t, - = call divide_u16(a, b)` |
//! | `t = a % b` | `-, t = call divide_u16(a, b)` |
//! | `t = is_equal_str(a, b)` | `t = call is_equal_str(a, b)` |
//!
//! A division always finds the quotient and the rest together, so there is one
//! function for both. For a product, the sign does not matter.
//!
//! What is done with strings is never an instruction. So these steps have the
//! names of their functions already.
//!
//! The code of a callback for a string can be written by the target, but a call
//! of `store_str` can be shorter. So this one is used if it exists and
//! if the target says so.
//!
//! This happens after lowering and before the generator. So the interpreter
//! still sees the operators, and the generator treats the calls like all
//! others. The functions come from `import <arithmetic.zc>` and `import
//! <strings.zc>`, or the program has its own.

use std::collections::{BTreeMap, BTreeSet};

use crate::checker::Checker;
use crate::checker::types::{KnownKind, KnownType};
use crate::intermediate::{
    ADDRESS_TYPE, CALLBACK_WRITER, Calculation, Call, CallArgument, Called,
    Convention, Function, NumberType, STRING_GETTER, StepKind, StringOperation,
    Value,
};
use crate::lowering::Translation;
use crate::messages::{MessageKind, Problem};
use crate::target::{Fault, is_callback_function_shorter, is_function_needed};
use crate::tree::{BinaryOperation, Direction};

/// The types that can be calculated with, with their names in ZC.
const KINDS: [(NumberType, &str, KnownKind); 4] = [
    (NumberType::U8, "u8", KnownKind::U8),
    (NumberType::I8, "i8", KnownKind::I8),
    (NumberType::U16, "u16", KnownKind::U16),
    (NumberType::I16, "i16", KnownKind::I16),
];

/// Operators are the functions of a program that calculate for an operator.
#[derive(Debug, Default)]
pub struct Operators {
    /// How each one is called, or nothing if it does not have the right types.
    functions: BTreeMap<String, Option<Convention>>,
    /// Those whose assembly takes the place of the call.
    inserted: BTreeSet<String>,
}

impl Operators {
    /// Find these functions in a program.
    ///
    /// # Arguments
    /// * `checker` - The checked program.
    ///
    /// # Returns
    /// All that it has.
    pub fn find(checker: &Checker) -> Self {
        let mut functions = BTreeMap::new();
        for operation in [BinaryOperation::Multiply, BinaryOperation::Divide] {
            for (kind, ..) in KINDS {
                let (name, kind) = name_function(operation, kind);
                let mut kinds = KINDS.iter();
                let known = kinds.find(|(other, ..)| *other == kind);
                let known = &known.expect("all types are listed").2;
                let mut parameters = vec![(Direction::Copy, known.clone()); 2];
                if operation == BinaryOperation::Divide {
                    parameters.push((Direction::Out, known.clone()));
                }
                let found = find_function(checker, &name, known, &parameters);
                functions.extend(found.map(|found| (name, found)));
            }
        }
        for operation in StringOperation::ALL {
            let name = operation.get_name();
            let (result, parameters) = list_string_types(operation);
            let found = find_function(checker, name, &result, &parameters);
            functions.extend(found.map(|found| (name.to_string(), found)));
        }
        let character = Box::new(KnownType::new(KnownKind::Char));
        let parameters = [
            (Direction::Copy, KnownKind::Pointer(character)),
            (Direction::Copy, KnownKind::StringAddress),
        ];
        let name = CALLBACK_WRITER;
        let found = find_function(checker, name, &KnownKind::Void, &parameters);
        functions.extend(found.map(|found| (name.to_string(), found)));
        let names = functions.keys().filter(|name| checker.is_inserted(name));
        let inserted = names.cloned().collect();
        Self {
            functions,
            inserted,
        }
    }

    /// Find out how a function is called.
    ///
    /// # Arguments
    /// * `name` - The function, one of these.
    ///
    /// # Returns
    /// The function for a step.
    fn build_called(&self, name: &str) -> Called {
        if self.inserted.contains(name) {
            Called::Inserted(name.to_string())
        } else {
            Called::Function(name.to_string())
        }
    }

    /// Build the call that writes the code of a callback for a string.
    ///
    /// # Arguments
    /// * `address` - Where the code goes.
    /// * `string` - The address of the string.
    ///
    /// # Returns
    /// The call, or nothing if the program does not have the function. Then
    /// the target writes the code itself.
    fn build_callback_call(
        &self,
        address: Value,
        string: Value,
    ) -> Option<Call> {
        let convention = self.functions.get(CALLBACK_WRITER)?.clone()?;
        Some(Call {
            function: self.build_called(CALLBACK_WRITER),
            arguments: [address, string].map(CallArgument::Value).into(),
            argument_types: vec![ADDRESS_TYPE; 2],
            results: vec![],
            result_types: vec![],
            convention,
            trailing: vec![],
        })
    }

    /// Build the call for a step with a string.
    ///
    /// # Arguments
    /// * `operation` - What it does.
    /// * `values` - Its values.
    /// * `results` - The variables for its results.
    ///
    /// # Returns
    /// The call.
    ///
    /// # Errors
    /// Fails with a message if the program does not have the function.
    fn build_string_call(
        &self,
        operation: StringOperation,
        values: &[Value],
        results: &[Option<usize>],
    ) -> Result<Call, String> {
        let name = operation.get_name();
        let known = self.functions.get(name);
        let Some(Some(convention)) = known else {
            let action = match operation {
                StringOperation::Compare => "comparing strings",
                StringOperation::Reserve | StringOperation::Release => {
                    "#pragma strbuffer(library)"
                }
                _ => "writing a string",
            };
            let file = match operation {
                StringOperation::Reserve | StringOperation::Release => {
                    "strbuffer.zc"
                }
                _ => "strings.zc",
            };
            return Err(if known.is_some() {
                format!(
                    "{action} needs the function {name} with other types: {}",
                    describe_string_function(operation)
                )
            } else {
                format!(
                    "{action} needs the function {name}; import <{file}>; \
                     has it, with the option -L library"
                )
            });
        };
        let arguments = values.iter().copied().map(CallArgument::Value);
        Ok(Call {
            function: self.build_called(name),
            arguments: arguments.collect(),
            argument_types: operation.list_value_types().to_vec(),
            results: results.to_vec(),
            result_types: operation.list_result_types().to_vec(),
            convention: convention.clone(),
            trailing: vec![],
        })
    }

    /// Prepare a function for the generator.
    ///
    /// # Arguments
    /// * `function` - The function in simple steps.
    /// * `has_many_callbacks` - Whether the program writes so many callbacks
    ///   for strings that a function for it is shorter.
    ///
    /// # Returns
    /// The same with calls instead of operators that the target does not have.
    ///
    /// # Errors
    /// Fails if the program does not have the function for one.
    pub fn prepare_function(
        &self,
        function: &Function,
        has_many_callbacks: bool,
    ) -> Result<Function, Fault> {
        let mut function = function.clone();
        for block in &mut function.blocks {
            for step in &mut block.steps {
                if let StepKind::String(operation, values, results) = &step.kind
                {
                    let call =
                        self.build_string_call(*operation, values, results);
                    let call = call.map_err(|text| {
                        let kind = MessageKind::MissingOperator;
                        let problem = Problem::new(step.place, kind, text);
                        Fault::Mistake(function.location.source, problem)
                    });
                    step.kind = StepKind::Call(call?);
                    continue;
                }
                if let StepKind::Callback(name, address, string) = &step.kind
                    && has_many_callbacks
                    && name == STRING_GETTER
                    && let Some(call) =
                        self.build_callback_call(*address, *string)
                {
                    step.kind = StepKind::Call(call);
                    continue;
                }
                let StepKind::Calculate(
                    target,
                    Calculation::Binary(kind, operation, left, right),
                ) = step.kind
                else {
                    continue;
                };
                if !is_function_needed(operation, left, right) {
                    continue;
                }
                let (name, kind) = name_function(operation, kind);
                let known = self.functions.get(&name);
                let Some(Some(convention)) = known else {
                    let text = describe_missing(
                        operation,
                        kind,
                        &name,
                        known.is_some(),
                    );
                    let kind = MessageKind::MissingOperator;
                    let problem = Problem::new(step.place, kind, text);
                    let source = function.location.source;
                    return Err(Fault::Mistake(source, problem));
                };
                let results = match operation {
                    BinaryOperation::Multiply => vec![Some(target)],
                    BinaryOperation::Divide => vec![Some(target), None],
                    _ => vec![None, Some(target)],
                };
                step.kind = StepKind::Call(Call {
                    function: self.build_called(&name),
                    arguments: [left, right].map(CallArgument::Value).into(),
                    argument_types: vec![kind; 2],
                    result_types: vec![kind; results.len()],
                    results,
                    convention: convention.clone(),
                    trailing: vec![],
                });
            }
        }
        Ok(function)
    }
}

/// Prepare all functions of a program for the generator.
///
/// # Arguments
/// * `program` - The program.
///
/// # Returns
/// Each function, or what is wrong with it.
pub fn prepare_functions(
    program: &Translation,
) -> Vec<Result<Function, Fault>> {
    let blocks = program.functions.iter().flatten().flat_map(|f| &f.blocks);
    let steps = blocks.flat_map(|block| &block.steps);
    let callbacks = steps.filter(|step| {
        matches!(&step.kind, StepKind::Callback(name, ..)
            if name == STRING_GETTER)
    });
    let has_many = is_callback_function_shorter(callbacks.count());
    let functions = program.functions.iter().map(|function| match function {
        Ok(function) => program.operators.prepare_function(function, has_many),
        Err(gap) => Err(Fault::Gap(gap.clone())),
    });
    functions.collect()
}

/// Find a function of the program that calculates for an operator.
///
/// # Arguments
/// * `checker` - The checked program.
/// * `name` - The function.
/// * `result` - The type that its result must have.
/// * `parameters` - The same for its parameters.
///
/// # Returns
/// How it is called, or nothing in it if it has other types. Nothing at all if
/// there is no such function.
fn find_function(
    checker: &Checker,
    name: &str,
    result: &KnownKind,
    parameters: &[(Direction, KnownKind)],
) -> Option<Option<Convention>> {
    let signature = checker.get_signature(name)?;
    let found = signature.parameters.iter().map(|parameter| {
        let kind = parameter.known.as_ref().map(|known| &known.kind);
        (parameter.direction, kind)
    });
    let expected = parameters.iter().map(|(d, kind)| (*d, Some(kind)));
    let is_right = signature.result.as_ref().is_some_and(|r| r.kind == *result)
        && found.eq(expected);
    Some(is_right.then(|| checker.find_convention(name)))
}

/// List the types of the function for a step with a string.
///
/// # Arguments
/// * `operation` - What the step does.
///
/// # Returns
/// The type of the result, and those of the parameters.
fn list_string_types(
    operation: StringOperation,
) -> (KnownKind, Vec<(Direction, KnownKind)>) {
    let text = (Direction::Copy, KnownKind::StringAddress);
    if operation == StringOperation::Compare {
        return (KnownKind::Bool, vec![text; 2]);
    }
    let character = Box::new(KnownType::new(KnownKind::Char));
    let address = KnownKind::Pointer(character);
    match operation {
        StringOperation::Reserve => {
            return (address, vec![(Direction::Copy, KnownKind::U8)]);
        }
        StringOperation::Release => {
            return (KnownKind::Void, vec![(Direction::Copy, address)]);
        }
        _ => {}
    }
    let mut parameters = vec![
        (Direction::Copy, address.clone()),
        (Direction::Copy, KnownKind::U8),
    ];
    match operation {
        StringOperation::Append | StringOperation::AppendOrStars => {
            parameters.push(text);
        }
        StringOperation::AppendCharacter => {
            parameters.push((Direction::Copy, KnownKind::Char));
        }
        StringOperation::AlignRight => {
            parameters.push((Direction::Copy, KnownKind::U8));
        }
        _ => {}
    }
    parameters.push((Direction::Out, KnownKind::U8));
    (address, parameters)
}

/// Describe the function for a step with a string.
///
/// # Arguments
/// * `operation` - What the step does.
///
/// # Returns
/// Its head, without the names of the parameters.
fn describe_string_function(operation: StringOperation) -> String {
    let (result, parameters) = list_string_types(operation);
    let parameters = parameters.into_iter().map(|(direction, kind)| {
        let word = match direction {
            Direction::Out => "out ",
            _ => "",
        };
        format!("{word}{}", KnownType::new(kind))
    });
    let parameters = parameters.collect::<Vec<_>>().join(", ");
    let result = KnownType::new(result);
    format!("{result} {}({parameters})", operation.get_name())
}

/// Name the function for an operator.
///
/// # Arguments
/// * `operation` - `*`, `/` or `%`.
/// * `kind` - The type that it is calculated with.
///
/// # Returns
/// The name, and the type of all its values.
fn name_function(
    operation: BinaryOperation,
    kind: NumberType,
) -> (String, NumberType) {
    let is_product = operation == BinaryOperation::Multiply;
    let kind = match kind {
        NumberType::I8 if is_product => NumberType::U8,
        NumberType::I16 if is_product => NumberType::U16,
        _ => kind,
    };
    let word = if is_product { "multiply" } else { "divide" };
    (format!("{word}_{}", name_kind(kind)), kind)
}

/// Name a type.
///
/// # Arguments
/// * `kind` - The type.
///
/// # Returns
/// Its name in ZC.
fn name_kind(kind: NumberType) -> &'static str {
    let mut kinds = KINDS.iter();
    let found = kinds.find(|(other, ..)| *other == kind);
    found.expect("all types are listed").1
}

/// Describe that the function for an operator is missing.
///
/// # Arguments
/// * `operation` - The operator.
/// * `kind` - The type of its values.
/// * `name` - The function.
/// * `is_wrong` - Whether there is one with other types.
///
/// # Returns
/// The text.
fn describe_missing(
    operation: BinaryOperation,
    kind: NumberType,
    name: &str,
    is_wrong: bool,
) -> String {
    let kind = name_kind(kind);
    if !is_wrong {
        return format!(
            "{operation} needs the function {name}; import <arithmetic.zc>; \
             has it, with the option -L library"
        );
    }
    let rest = if operation == BinaryOperation::Multiply {
        String::new()
    } else {
        format!(", out {kind}")
    };
    format!(
        "{operation} needs the function {name} with other types: \
         {kind} {name}({kind}, {kind}{rest})"
    )
}

#[cfg(test)]
#[path = "../tests/unit/test_operators.rs"]
mod tests;
