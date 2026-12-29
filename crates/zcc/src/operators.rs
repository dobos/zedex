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
//!
//! A division always finds the quotient and the rest together, so there is one
//! function for both. For a product, the sign does not matter.
//!
//! This happens after lowering and before the generator. So the interpreter
//! still sees the operators, and the generator treats the calls like all
//! others. The functions come from `import <arithmetic.zc>`, or the program
//! has its own.

use std::collections::BTreeMap;

use crate::checker::Checker;
use crate::checker::types::KnownKind;
use crate::intermediate::{
    Calculation, Call, CallArgument, Called, Convention, Function, NumberType,
    StepKind,
};
use crate::lowering::Translation;
use crate::messages::{MessageKind, Problem};
use crate::target::{Fault, is_function_needed};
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
                let Some(signature) = checker.get_signature(&name) else {
                    continue;
                };
                let mut kinds = KINDS.iter();
                let known = kinds.find(|(other, ..)| *other == kind);
                let known = &known.expect("all types are listed").2;
                let mut directions = vec![Direction::Copy; 2];
                if operation == BinaryOperation::Divide {
                    directions.push(Direction::Out);
                }
                let result = signature.result.as_ref();
                let parameters = signature.parameters.iter().map(|parameter| {
                    let kind = parameter.known.as_ref().map(|k| &k.kind);
                    (parameter.direction, kind)
                });
                let expected = directions.into_iter().map(|d| (d, Some(known)));
                let is_right = result.is_some_and(|r| r.kind == *known)
                    && parameters.eq(expected);
                let convention = checker.find_convention(&name);
                functions.insert(name, is_right.then_some(convention));
            }
        }
        Self { functions }
    }

    /// Prepare a function for the generator.
    ///
    /// # Arguments
    /// * `function` - The function in simple steps.
    ///
    /// # Returns
    /// The same with calls instead of operators that the target does not have.
    ///
    /// # Errors
    /// Fails if the program does not have the function for one.
    pub fn prepare_function(
        &self,
        function: &Function,
    ) -> Result<Function, Fault> {
        let mut function = function.clone();
        for block in &mut function.blocks {
            for step in &mut block.steps {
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
                    function: Called::Function(name),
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
    let functions = program.functions.iter().map(|function| match function {
        Ok(function) => program.operators.prepare_function(function),
        Err(gap) => Err(Fault::Gap(gap.clone())),
    });
    functions.collect()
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
