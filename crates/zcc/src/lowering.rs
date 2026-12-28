//! Lowering: the checked statements become intermediate code.
//!
//! An expression is a tree, and steps are a list. The way from one to the
//! other is short: *first the left side, then the right side, then one step
//! for the operation*. Each side does the same with its own parts. For
//! `a * b + c`:
//!
//! ```text
//! +            left side:   t1 = a * b
//! ├─ *         right side:  c, no step is needed
//! │  ├─ a      operation:   t2 = t1 + c
//! │  └─ b
//! └─ c
//! ```
//!
//! So everything is calculated from left to right (D147), with one trap: in
//! `i + i++`, the left side needs no step, it is just `i`. But when the
//! operation runs, `i` has changed. If the right side changes a variable that
//! the left side is, the old value is copied first:
//!
//! ```text
//! t1 = i       the copy
//! t2 = i       the value of i++ is the old one, too
//! i = i + 1
//! t3 = t1 + t2
//! ```
//!
//! If somebody waits for the value already, it goes there directly: `x = a + b`
//! is one step, without a temporary variable.
//!
//! `conditions` has what makes blocks: conditions, loops and `switch`.
//!
//! What cannot be translated yet is a *gap*. It is reported and not guessed.

mod blocks;
mod conditions;

use std::collections::BTreeMap;
use std::fmt::{self, Display, Formatter};

use crate::checker::Checker;
use crate::checker::checked::{
    CheckedFunction, CheckedKind, CheckedStatement, NewVariable,
};
use crate::checker::typed::{Typed, TypedKind};
use crate::checker::types::KnownKind;
use crate::intermediate::{
    End, Function, NumberType, Step, StepKind, Value, Variable,
};
use crate::messages::Place;
use crate::tree::{BinaryOperation, StepOperation, UnaryOperation};
use blocks::Blocks;
use conditions::Target;

/// What is missing for everything that has an address.
const ADDRESSES: &str = "global variables, pointers, arrays and structs";

/// What is missing for calls.
const CALLS: &str = "calls and asm";

/// A gap is something that lowering cannot do yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gap {
    /// The function with it.
    pub name: String,
    /// What it is.
    pub text: &'static str,
    /// Where it is.
    pub place: Place,
}

impl Display for Gap {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        let line = self.place.line;
        write!(
            formatter,
            "{}, line {line}: {} cannot be translated yet",
            self.name, self.text
        )
    }
}

/// Translate all functions of a program.
///
/// # Arguments
/// * `checker` - The checked program. It has no mistakes.
///
/// # Returns
/// Each function with a body in the order of the source, or its first gap.
pub fn translate_program(checker: &Checker) -> Vec<Result<Function, Gap>> {
    let functions = checker.list_functions().into_iter();
    functions
        .map(|function| Translator::translate_function(checker, &function))
        .collect()
}

/// A translator writes the steps of one function.
struct Translator<'a> {
    checker: &'a Checker<'a>,
    source: &'a CheckedFunction<'a>,
    /// All variables so far.
    variables: Vec<Variable>,
    /// The variable for each local of the source.
    locals: BTreeMap<usize, usize>,
    /// How many names for temporary variables were tried.
    temporaries: usize,
    /// All blocks, also those that are not written yet.
    blocks: Blocks,
    /// The loops and `switch` statements around the current statement. The
    /// last one is inside.
    targets: Vec<Target>,
    /// Where the current statement is.
    place: Place,
}

impl<'a> Translator<'a> {
    /// Translate a function.
    ///
    /// # Arguments
    /// * `checker` - The checked program.
    /// * `source` - The function.
    ///
    /// # Returns
    /// Its steps.
    ///
    /// # Errors
    /// Fails at the first gap.
    fn translate_function(
        checker: &'a Checker<'a>,
        source: &'a CheckedFunction<'a>,
    ) -> Result<Function, Gap> {
        let mut translator = Self {
            checker,
            source,
            variables: vec![],
            locals: BTreeMap::new(),
            temporaries: 0,
            blocks: Blocks::new(),
            targets: vec![],
            place: source.place,
        };
        for local in 0..source.parameters {
            if source.locals[local].word == "out" {
                return Err(translator.build_gap(CALLS));
            }
            translator.find_variable(local)?;
        }
        let result = match source.result {
            KnownKind::Void => None,
            kind => Some(translator.find_type(kind)?),
        };
        translator.translate_statements(source.statements)?;
        // Without a return, a void function ends with its last statement.
        translator.end_block(End::Return(None));
        let blocks = translator.blocks.finish();
        Ok(Function {
            name: source.name.to_string(),
            result,
            variables: translator.variables,
            parameters: source.parameters,
            blocks,
        })
    }

    /// Translate statements.
    ///
    /// # Arguments
    /// * `statements` - The statements.
    ///
    /// # Errors
    /// Fails at the first gap.
    fn translate_statements(
        &mut self,
        statements: &[CheckedStatement],
    ) -> Result<(), Gap> {
        for statement in statements {
            // Behind a return or break, nothing can jump into the rest.
            if !self.blocks.is_open() {
                break;
            }
            self.place = statement.place;
            self.translate_statement(&statement.kind)?;
        }
        Ok(())
    }

    /// Translate a statement.
    ///
    /// # Arguments
    /// * `kind` - What it does.
    ///
    /// # Errors
    /// Fails at a gap.
    fn translate_statement(&mut self, kind: &CheckedKind) -> Result<(), Gap> {
        match kind {
            CheckedKind::Block(statements) => {
                self.translate_statements(statements)
            }
            CheckedKind::Variables(variables) => {
                self.translate_variables(variables)
            }
            CheckedKind::Action(action) => self.translate_action(action),
            CheckedKind::Return(value) => {
                let value = value.as_ref();
                let value = value.map(|value| self.translate_value(value));
                self.end_block(End::Return(value.transpose()?));
                Ok(())
            }
            CheckedKind::If(branches, otherwise) => {
                self.translate_branches(branches, otherwise.as_deref())
            }
            CheckedKind::Loop(parts) => self.translate_loop(parts),
            CheckedKind::Switch(value, cases) => {
                self.translate_switch(value, cases)
            }
            CheckedKind::Break => {
                self.leave_target(|target| Some(target.breaks));
                Ok(())
            }
            CheckedKind::Continue => {
                self.leave_target(|target| target.continues);
                Ok(())
            }
            CheckedKind::Goto(value) => {
                self.leave_target(|target| target.find_case(*value));
                Ok(())
            }
            CheckedKind::Assembly(..) => Err(self.build_gap(CALLS)),
        }
    }

    /// Translate a declaration. Only a start value needs a step.
    ///
    /// # Arguments
    /// * `variables` - The new variables.
    ///
    /// # Errors
    /// Fails at a gap.
    fn translate_variables(
        &mut self,
        variables: &[NewVariable],
    ) -> Result<(), Gap> {
        for new in variables {
            if new.is_static {
                return Err(self.build_gap(ADDRESSES));
            }
            let variable = self.find_variable(new.local)?;
            if let Some(value) = &new.value {
                self.translate_to(value, Some(variable))?;
            }
        }
        Ok(())
    }

    /// Translate an action, whose own value nobody needs.
    ///
    /// # Arguments
    /// * `action` - An assignment, a step or a call.
    ///
    /// # Errors
    /// Fails at a gap.
    fn translate_action(&mut self, action: &Typed) -> Result<(), Gap> {
        if let TypedKind::Step(operation, target) = &action.kind {
            // Without a value, x++ needs no copy of the old one.
            let target = self.find_target(target)?;
            self.add_change(*operation, target);
        } else {
            self.translate_value(action)?;
        }
        Ok(())
    }

    /// Translate an expression to steps that calculate it.
    ///
    /// # Arguments
    /// * `value` - The expression.
    ///
    /// # Returns
    /// Where its value is then. A variable of the source can still change.
    ///
    /// # Errors
    /// Fails at a gap.
    fn translate_value(&mut self, value: &Typed) -> Result<Value, Gap> {
        self.translate_to(value, None)
    }

    /// Translate an expression, and say where its value shall be.
    ///
    /// # Arguments
    /// * `value` - The expression.
    /// * `target` - The variable that gets the value. It is written last.
    ///   Without one, the value stays where it is, or gets a new variable.
    ///
    /// # Returns
    /// Where its value is then.
    ///
    /// # Errors
    /// Fails at a gap.
    fn translate_to(
        &mut self,
        value: &Typed,
        target: Option<usize>,
    ) -> Result<Value, Gap> {
        let kind = &value.known.kind;
        let step = match &value.kind {
            TypedKind::Constant(number) => {
                let number = self.find_type(kind)?.convert_value(*number);
                return Ok(self.place_value(Value::Constant(number), target));
            }
            TypedKind::Name(..) => {
                let variable = self.find_target(value)?;
                return Ok(self.place_value(Value::Variable(variable), target));
            }
            TypedKind::Assign(operation, changed, new) => {
                let found =
                    self.translate_assignment(*operation, changed, new)?;
                return Ok(self.place_value(found, target));
            }
            TypedKind::Step(operation, changed) => {
                let changed = self.find_target(changed)?;
                let found = self.translate_change(*operation, changed);
                return Ok(self.place_value(found, target));
            }
            TypedKind::Convert(inner) => {
                let old = self.find_type(&inner.known.kind)?;
                let new = self.find_type(kind)?;
                let is_condition = *kind == KnownKind::Bool
                    && inner.known.kind != KnownKind::Bool;
                if old == new && !is_condition {
                    // No bit changes, so this is no step.
                    return self.translate_to(inner, target);
                }
                let inner = self.translate_value(inner)?;
                if is_condition {
                    // (bool)x is x != 0.
                    let zero = Value::Constant(0);
                    StepKind::Binary(
                        old,
                        BinaryOperation::NotEqual,
                        inner,
                        zero,
                    )
                } else if let Value::Constant(number) = inner {
                    let number = Value::Constant(new.convert_value(number));
                    return Ok(self.place_value(number, target));
                } else {
                    StepKind::Convert(inner)
                }
            }
            TypedKind::Unary(UnaryOperation::Not, inner) => {
                let old = self.find_type(&inner.known.kind)?;
                let inner = self.translate_value(inner)?;
                let zero = Value::Constant(0);
                StepKind::Binary(old, BinaryOperation::Equal, inner, zero)
            }
            TypedKind::Unary(
                operation @ (UnaryOperation::Negate | UnaryOperation::Invert),
                inner,
            ) => StepKind::Unary(*operation, self.translate_value(inner)?),
            TypedKind::Binary(
                BinaryOperation::LogicalAnd | BinaryOperation::LogicalOr,
                ..,
            ) => return self.translate_logical(value, target),
            TypedKind::Conditional(condition, yes, no) => {
                let kind = self.find_type(kind)?;
                return self.translate_choice(condition, yes, no, kind, target);
            }
            TypedKind::Binary(operation, left, right) => {
                let (shared, first, second) =
                    self.translate_sides(left, right)?;
                StepKind::Binary(shared, *operation, first, second)
            }
            TypedKind::Call(..) | TypedKind::IgnoredResult => {
                return Err(self.build_gap(CALLS));
            }
            TypedKind::Unary(..)
            | TypedKind::Fraction(_)
            | TypedKind::Text(_)
            | TypedKind::List(_)
            | TypedKind::Element(..)
            | TypedKind::Field(..) => return Err(self.build_gap(ADDRESSES)),
        };
        let result = match target {
            Some(target) => target,
            None => {
                let kind = self.find_type(kind)?;
                self.add_temporary(kind)
            }
        };
        self.add_step(result, step);
        Ok(Value::Variable(result))
    }

    /// Translate both sides of an operation.
    ///
    /// # Arguments
    /// * `left` - The first side.
    /// * `right` - The second side. If it changes the first one, that is saved.
    ///
    /// # Returns
    /// The type of both, and where their values are.
    ///
    /// # Errors
    /// Fails at a gap.
    fn translate_sides(
        &mut self,
        left: &Typed,
        right: &Typed,
    ) -> Result<(NumberType, Value, Value), Gap> {
        let kind = self.find_type(&left.known.kind)?;
        let first = self.translate_value(left)?;
        let first = self.save_value(first, right);
        let second = self.translate_value(right)?;
        Ok((kind, first, second))
    }

    /// Translate an assignment.
    ///
    /// # Arguments
    /// * `operation` - The one of `+=` and the like, or nothing for `=`.
    /// * `changed` - What stands in front of the sign.
    /// * `new` - What stands behind it.
    ///
    /// # Returns
    /// The variable, since this is also the value of the assignment.
    ///
    /// # Errors
    /// Fails at a gap.
    fn translate_assignment(
        &mut self,
        operation: Option<BinaryOperation>,
        changed: &Typed,
        new: &Typed,
    ) -> Result<Value, Gap> {
        let target = self.find_target(changed)?;
        let Some(operation) = operation else {
            return self.translate_to(new, Some(target));
        };
        // x += y is x = x + y, and the old x is read before y.
        let old = self.save_value(Value::Variable(target), new);
        let new = self.translate_value(new)?;
        let kind = self.variables[target].kind;
        self.add_step(target, StepKind::Binary(kind, operation, old, new));
        Ok(Value::Variable(target))
    }

    /// Translate `x++` and the like, when the value is needed.
    ///
    /// # Arguments
    /// * `operation` - Which of them it is.
    /// * `target` - The variable.
    ///
    /// # Returns
    /// The new value, or for `x++` and `x--` a copy of the old one.
    fn translate_change(
        &mut self,
        operation: StepOperation,
        target: usize,
    ) -> Value {
        let mut value = Value::Variable(target);
        if matches!(
            operation,
            StepOperation::IncrementAfter | StepOperation::DecrementAfter
        ) {
            value = self.add_copy(target);
        }
        self.add_change(operation, target);
        value
    }

    /// Add the step that changes a variable by 1.
    ///
    /// # Arguments
    /// * `operation` - Up or down.
    /// * `target` - The variable.
    fn add_change(&mut self, operation: StepOperation, target: usize) {
        let sign =
            match operation {
                StepOperation::IncrementBefore
                | StepOperation::IncrementAfter => BinaryOperation::Add,
                StepOperation::DecrementBefore
                | StepOperation::DecrementAfter => BinaryOperation::Subtract,
            };
        let kind = self.variables[target].kind;
        let old = Value::Variable(target);
        let step = StepKind::Binary(kind, sign, old, Value::Constant(1));
        self.add_step(target, step);
    }

    /// Bring a value to where it shall be.
    ///
    /// # Arguments
    /// * `value` - The value.
    /// * `target` - The variable that gets it, if there is one.
    ///
    /// # Returns
    /// Where the value is then.
    fn place_value(&mut self, value: Value, target: Option<usize>) -> Value {
        let Some(target) = target else {
            return value;
        };
        if value != Value::Variable(target) {
            self.add_step(target, StepKind::Copy(value));
        }
        Value::Variable(target)
    }

    /// Save a value if the next expression changes it.
    ///
    /// # Arguments
    /// * `value` - The value, which is needed later.
    /// * `next` - What is calculated first.
    ///
    /// # Returns
    /// The value, or a copy of it.
    fn save_value(&mut self, value: Value, next: &Typed) -> Value {
        match value {
            Value::Variable(index)
                if !self.variables[index].is_temporary
                    && self.has_change(next, index) =>
            {
                self.add_copy(index)
            }
            _ => value,
        }
    }

    /// Check whether an expression changes a variable.
    ///
    /// # Arguments
    /// * `value` - The expression.
    /// * `variable` - The variable.
    ///
    /// # Returns
    /// True if a part of it does.
    fn has_change(&self, value: &Typed, variable: usize) -> bool {
        let is_target = |target: &Typed| match target.kind {
            TypedKind::Name(_, Some(local)) => {
                self.locals.get(&local) == Some(&variable)
            }
            _ => false,
        };
        let has_part = |part: &Typed| self.has_change(part, variable);
        match &value.kind {
            TypedKind::Constant(_)
            | TypedKind::Fraction(_)
            | TypedKind::Text(_)
            | TypedKind::Name(..)
            | TypedKind::IgnoredResult => false,
            TypedKind::Assign(_, target, value) => {
                is_target(target) || has_part(target) || has_part(value)
            }
            TypedKind::Step(_, target) => is_target(target) || has_part(target),
            TypedKind::Unary(_, inner)
            | TypedKind::Convert(inner)
            | TypedKind::Field(inner, _) => has_part(inner),
            TypedKind::Binary(_, left, right)
            | TypedKind::Element(left, right) => {
                has_part(left) || has_part(right)
            }
            TypedKind::Conditional(condition, yes, no) => {
                has_part(condition) || has_part(yes) || has_part(no)
            }
            TypedKind::List(values) => values.iter().any(has_part),
            // An argument can be a result of the function.
            TypedKind::Call(_, arguments) => arguments
                .iter()
                .any(|argument| is_target(argument) || has_part(argument)),
        }
    }

    /// Find the variable that an expression names.
    ///
    /// # Arguments
    /// * `target` - The expression.
    ///
    /// # Returns
    /// The variable.
    ///
    /// # Errors
    /// Fails if it is something else in memory, or a global variable.
    fn find_target(&mut self, target: &Typed) -> Result<usize, Gap> {
        match target.kind {
            TypedKind::Name(_, Some(local)) => self.find_variable(local),
            _ => Err(self.build_gap(ADDRESSES)),
        }
    }

    /// Find the variable for a local of the source, or add it.
    ///
    /// # Arguments
    /// * `local` - Its place among the locals.
    ///
    /// # Returns
    /// The variable.
    ///
    /// # Errors
    /// Fails if it is no number.
    fn find_variable(&mut self, local: usize) -> Result<usize, Gap> {
        if let Some(variable) = self.locals.get(&local) {
            return Ok(*variable);
        }
        let found = &self.source.locals[local];
        let known = found.known.as_ref().map(|known| &known.kind);
        let kind = self.find_type(known.unwrap_or(&KnownKind::Void))?;
        // Another block can have a variable with this name.
        let others = self.source.locals[..local].iter();
        let count = others.filter(|other| other.name == found.name).count();
        let name = if count == 0 {
            found.name.clone()
        } else {
            format!("{}.{}", found.name, count + 1)
        };
        self.variables.push(Variable {
            name,
            kind,
            is_temporary: false,
        });
        let variable = self.variables.len() - 1;
        self.locals.insert(local, variable);
        Ok(variable)
    }

    /// Find the type that the values of a known type have here.
    ///
    /// # Arguments
    /// * `kind` - The known type.
    ///
    /// # Returns
    /// The type.
    ///
    /// # Errors
    /// Fails if it is no number.
    fn find_type(&self, kind: &KnownKind) -> Result<NumberType, Gap> {
        match kind {
            KnownKind::Bool | KnownKind::Char | KnownKind::U8 => {
                Ok(NumberType::U8)
            }
            KnownKind::I8 => Ok(NumberType::I8),
            KnownKind::U16 => Ok(NumberType::U16),
            KnownKind::I16 => Ok(NumberType::I16),
            KnownKind::Void
            | KnownKind::Structure(_)
            | KnownKind::Pointer(_)
            | KnownKind::Array(..)
            | KnownKind::Fraction => Err(self.build_gap(ADDRESSES)),
        }
    }

    /// Add a step that copies a variable to a new one.
    ///
    /// # Arguments
    /// * `variable` - The variable.
    ///
    /// # Returns
    /// The copy.
    fn add_copy(&mut self, variable: usize) -> Value {
        let copy = self.add_temporary(self.variables[variable].kind);
        self.add_step(copy, StepKind::Copy(Value::Variable(variable)));
        Value::Variable(copy)
    }

    /// Add a temporary variable.
    ///
    /// # Arguments
    /// * `kind` - Its type.
    ///
    /// # Returns
    /// The variable.
    fn add_temporary(&mut self, kind: NumberType) -> usize {
        // The program can have a t1 of its own.
        let name = loop {
            self.temporaries += 1;
            let name = format!("t{}", self.temporaries);
            let mut locals = self.source.locals.iter();
            if locals.all(|local| local.name != name)
                && !self.checker.has_symbol(&name)
            {
                break name;
            }
        };
        self.variables.push(Variable {
            name,
            kind,
            is_temporary: true,
        });
        self.variables.len() - 1
    }

    /// Add a step to the open block.
    ///
    /// # Arguments
    /// * `target` - The variable that it writes.
    /// * `kind` - What the variable gets.
    fn add_step(&mut self, target: usize, kind: StepKind) {
        self.blocks.add_step(Step {
            target,
            kind,
            place: self.place,
        });
    }

    /// End the open block, if there is one.
    ///
    /// # Arguments
    /// * `end` - How the function goes on.
    fn end_block(&mut self, end: End) {
        self.blocks.end_block(end, self.place);
    }

    /// Begin a block. If the one before it is still open, it goes on here.
    ///
    /// # Arguments
    /// * `label` - Its label.
    fn begin_block(&mut self, label: usize) {
        self.blocks.begin_block(label, self.place);
    }

    /// Build the gap for something at the current place.
    ///
    /// # Arguments
    /// * `text` - What is missing.
    ///
    /// # Returns
    /// The gap.
    fn build_gap(&self, text: &'static str) -> Gap {
        Gap {
            name: self.source.name.to_string(),
            text,
            place: self.place,
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/test_lowering.rs"]
pub(crate) mod tests;
