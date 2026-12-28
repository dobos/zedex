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
//! `addresses` has arrays, pointers and all that is in memory, `data` the
//! start values of variables that are always there.
//!
//! What cannot be translated yet is a *gap*. It is reported and not guessed.

mod addresses;
mod blocks;
mod conditions;
mod data;

use std::collections::BTreeMap;
use std::fmt::{self, Display, Formatter};

use crate::checker::Checker;
use crate::checker::checked::{
    CheckedFunction, CheckedKind, CheckedStatement, NewVariable,
};
use crate::checker::scopes::Local;
use crate::checker::typed::{Typed, TypedKind};
use crate::checker::types::KnownKind;
use crate::intermediate::{
    ADDRESS_TYPE, Calculation, Data, End, Function, Item, NumberType, Step,
    StepKind, Value, Variable,
};
use crate::messages::Place;
use crate::tree::{BinaryOperation, StepOperation, UnaryOperation};
use addresses::{Destination, MemoryUse};
use blocks::Blocks;
use conditions::Target;

/// What is missing for structs.
const STRUCTURES: &str = "structs";

/// What is missing for arrays with a start value that are not always there.
const LOCAL_LISTS: &str = "start values of arrays in functions";

/// What is missing for calls.
const CALLS: &str = "calls and asm";

/// A gap is something that lowering cannot do yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gap {
    /// The function or variable with it.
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

/// A translation is a whole program in intermediate code.
pub struct Translation {
    /// All data, or what is missing for them. The variables outside of
    /// functions come first.
    pub data: Vec<Result<Data, Gap>>,
    /// Each function with a body in the order of the source, or its first gap.
    pub functions: Vec<Result<Function, Gap>>,
}

/// Translate a program.
///
/// # Arguments
/// * `checker` - The checked program. It has no mistakes.
///
/// # Returns
/// Its data and functions.
pub fn translate_program(checker: &Checker) -> Translation {
    let mut data = Vec::new();
    for variable in checker.list_variables() {
        let found = data::translate_variable(checker, &variable, &mut data);
        data.push(found);
    }
    let mut functions = Vec::new();
    for source in checker.list_functions() {
        let memory = MemoryUse::find(&source);
        for new in list_statics(source.statements) {
            let found = data::translate_static(
                checker, &source, &memory, new, &mut data,
            );
            data.extend(found);
        }
        let translator = Translator::new(checker, &source, &memory, &mut data);
        functions.push(translator.translate_function());
    }
    Translation { data, functions }
}

/// List the `static` variables in statements.
///
/// # Arguments
/// * `statements` - The statements.
///
/// # Returns
/// The variables in the order of the source.
fn list_statics<'a>(
    statements: impl IntoIterator<Item = &'a CheckedStatement>,
) -> Vec<&'a NewVariable> {
    let mut found = Vec::new();
    for statement in statements {
        if let CheckedKind::Variables(variables) = &statement.kind {
            found.extend(variables.iter().filter(|new| new.is_static));
        }
        found.extend(list_statics(statement.kind.list_parts().0));
    }
    found
}

/// Name a local so that no other one of the function has this name.
///
/// # Arguments
/// * `locals` - All locals of the function.
/// * `local` - Which one it is.
///
/// # Returns
/// Its name. For a second one with this name in another block, it is `i.2`.
fn name_local(locals: &[Local], local: usize) -> String {
    let name = &locals[local].name;
    let others = locals[..local].iter().filter(|other| other.name == *name);
    match others.count() {
        0 => name.clone(),
        count => format!("{name}.{}", count + 1),
    }
}

/// A translator writes the steps of one function.
struct Translator<'a> {
    checker: &'a Checker<'a>,
    source: &'a CheckedFunction<'a>,
    /// Which locals are in memory.
    memory: &'a MemoryUse,
    /// The data of the program so far. Texts are added.
    data: &'a mut Vec<Result<Data, Gap>>,
    /// All that the function uses in memory so far.
    items: Vec<Item>,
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
    /// Build a translator that has not begun yet.
    ///
    /// # Arguments
    /// * `checker` - The checked program.
    /// * `source` - The function.
    /// * `memory` - Which of its locals are in memory.
    /// * `data` - The data of the program so far.
    ///
    /// # Returns
    /// The translator.
    fn new(
        checker: &'a Checker<'a>,
        source: &'a CheckedFunction<'a>,
        memory: &'a MemoryUse,
        data: &'a mut Vec<Result<Data, Gap>>,
    ) -> Self {
        Self {
            checker,
            source,
            memory,
            data,
            items: vec![],
            variables: vec![],
            locals: BTreeMap::new(),
            temporaries: 0,
            blocks: Blocks::new(),
            targets: vec![],
            place: source.place,
        }
    }

    /// Translate the function.
    ///
    /// # Returns
    /// Its steps.
    ///
    /// # Errors
    /// Fails at the first gap.
    fn translate_function(self) -> Result<Function, Gap> {
        let mut translator = self;
        let source = translator.source;
        for local in 0..source.parameters {
            if source.locals[local].word == "out" {
                return Err(translator.build_gap(CALLS));
            }
            translator.find_variable(local)?;
        }
        // A parameter comes as a value. If something needs its address, it
        // goes to memory first.
        for local in 0..source.parameters {
            if translator.is_in_memory(local)
                && !translator.is_array_parameter(local)
            {
                let address =
                    Value::Address(translator.find_local_item(local), 0);
                let kind = translator.variables[local].kind;
                translator.store_value(kind, address, Value::Variable(local));
            }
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
            items: translator.items,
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
            // A static variable has its value before the program starts.
            if new.is_static {
                continue;
            }
            if !self.is_in_memory(new.local) {
                let variable = self.find_variable(new.local)?;
                if let Some(value) = &new.value {
                    self.translate_to(value, Some(variable))?;
                }
            } else if let Some(value) = &new.value {
                let kind = match value.known.kind {
                    KnownKind::Array(..) => {
                        return Err(self.build_gap(LOCAL_LISTS));
                    }
                    ref kind => self.find_type(kind)?,
                };
                let address =
                    Value::Address(self.find_local_item(new.local), 0);
                let value = self.translate_value(value)?;
                self.store_value(kind, address, value);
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
        if let TypedKind::Step(operation, changed) = &action.kind {
            // Without a value, x++ needs no copy of the old one.
            self.translate_change(*operation, changed, false)?;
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
            TypedKind::Name(_, Some(local)) if !self.is_in_memory(*local) => {
                let variable = self.find_variable(*local)?;
                return Ok(self.place_value(Value::Variable(variable), target));
            }
            TypedKind::Name(..)
            | TypedKind::Element(..)
            | TypedKind::Unary(UnaryOperation::Follow, _) => {
                self.find_type(kind)?;
                Calculation::Load(self.translate_address(value, false)?)
            }
            TypedKind::Unary(UnaryOperation::Locate, inner) => {
                let address = self.translate_address(inner, true)?;
                return Ok(self.place_value(address, target));
            }
            TypedKind::Assign(operation, changed, new) => {
                let found =
                    self.translate_assignment(*operation, changed, new)?;
                return Ok(self.place_value(found, target));
            }
            TypedKind::Step(operation, changed) => {
                let found = self.translate_change(*operation, changed, true)?;
                return Ok(self.place_value(found, target));
            }
            // An array becomes the address of its first element.
            TypedKind::Convert(inner)
                if matches!(inner.known.kind, KnownKind::Array(..)) =>
            {
                let address = self.translate_address(inner, true)?;
                return Ok(self.place_value(address, target));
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
                    Calculation::Binary(
                        old,
                        BinaryOperation::NotEqual,
                        inner,
                        zero,
                    )
                } else if let Value::Constant(number) = inner {
                    let number = Value::Constant(new.convert_value(number));
                    return Ok(self.place_value(number, target));
                } else {
                    Calculation::Convert(inner)
                }
            }
            TypedKind::Unary(UnaryOperation::Not, inner) => {
                let old = self.find_type(&inner.known.kind)?;
                let inner = self.translate_value(inner)?;
                let zero = Value::Constant(0);
                Calculation::Binary(old, BinaryOperation::Equal, inner, zero)
            }
            TypedKind::Unary(
                operation @ (UnaryOperation::Negate | UnaryOperation::Invert),
                inner,
            ) => Calculation::Unary(*operation, self.translate_value(inner)?),
            TypedKind::Binary(
                BinaryOperation::LogicalAnd | BinaryOperation::LogicalOr,
                ..,
            ) => return self.translate_logical(value, target),
            TypedKind::Conditional(condition, yes, no) => {
                let kind = self.find_type(kind)?;
                return self.translate_choice(condition, yes, no, kind, target);
            }
            TypedKind::Binary(operation, left, right)
                if !operation.is_comparison()
                    && (left.known.is_pointer()
                        || right.known.is_pointer()) =>
            {
                match self.translate_pointer_sum(*operation, left, right)? {
                    Calculation::Copy(found) => {
                        return Ok(self.place_value(found, target));
                    }
                    sum => sum,
                }
            }
            TypedKind::Binary(operation, left, right) => {
                let (shared, first, second) =
                    self.translate_sides(left, right)?;
                Calculation::Binary(shared, *operation, first, second)
            }
            TypedKind::Call(..) | TypedKind::IgnoredResult => {
                return Err(self.build_gap(CALLS));
            }
            TypedKind::Fraction(_)
            | TypedKind::Text(_)
            | TypedKind::List(_)
            | TypedKind::Field(..) => return Err(self.build_gap(STRUCTURES)),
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
    /// The value of the assignment, which is the one that was stored.
    ///
    /// # Errors
    /// Fails at a gap.
    fn translate_assignment(
        &mut self,
        operation: Option<BinaryOperation>,
        changed: &Typed,
        new: &Typed,
    ) -> Result<Value, Gap> {
        let destination = self.find_destination(changed, Some(new))?;
        let Some(operation) = operation else {
            return match destination {
                Destination::Variable(target) => {
                    self.translate_to(new, Some(target))
                }
                Destination::Memory(kind, address) => {
                    let new = self.translate_value(new)?;
                    self.store_value(kind, address, new);
                    Ok(new)
                }
            };
        };
        // x += y is x = x + y, and the old x is read before y.
        let old = self.load_old_value(destination);
        let old = self.save_value(old, new);
        let new = self.translate_value(new)?;
        Ok(self.change_value(destination, operation, old, new, changed))
    }

    /// Load the value of something that is changed next.
    ///
    /// # Arguments
    /// * `destination` - Where it is.
    ///
    /// # Returns
    /// The value.
    fn load_old_value(&mut self, destination: Destination) -> Value {
        match destination {
            Destination::Variable(variable) => Value::Variable(variable),
            Destination::Memory(kind, address) => {
                self.add_calculation(kind, Calculation::Load(address))
            }
        }
    }

    /// Change something with an operation.
    ///
    /// # Arguments
    /// * `destination` - Where it is.
    /// * `operation` - The operation.
    /// * `old` - Its value before.
    /// * `new` - The second value. For a pointer, a number of elements.
    /// * `changed` - What is changed, as it stands in the source.
    ///
    /// # Returns
    /// The new value.
    fn change_value(
        &mut self,
        destination: Destination,
        operation: BinaryOperation,
        old: Value,
        new: Value,
        changed: &Typed,
    ) -> Value {
        let kind = match destination {
            Destination::Variable(target) => self.variables[target].kind,
            Destination::Memory(kind, _) => kind,
        };
        let calculation = match self.get_step_size(changed) {
            Some(size) => self.build_sum(operation, old, new, size),
            None => Calculation::Binary(kind, operation, old, new),
        };
        match destination {
            Destination::Variable(target) => {
                self.add_step(target, calculation);
                Value::Variable(target)
            }
            Destination::Memory(kind, address) => {
                let result = self.add_calculation(kind, calculation);
                self.store_value(kind, address, result);
                result
            }
        }
    }

    /// Translate `x++` and the like.
    ///
    /// # Arguments
    /// * `operation` - Which of them it is.
    /// * `changed` - What is changed.
    /// * `is_needed` - Whether somebody uses the value.
    ///
    /// # Returns
    /// The new value, or for `x++` and `x--` the old one if it is needed.
    ///
    /// # Errors
    /// Fails at a gap.
    fn translate_change(
        &mut self,
        operation: StepOperation,
        changed: &Typed,
        is_needed: bool,
    ) -> Result<Value, Gap> {
        let (sign, is_old_needed) = match operation {
            StepOperation::IncrementBefore => (BinaryOperation::Add, false),
            StepOperation::IncrementAfter => (BinaryOperation::Add, is_needed),
            StepOperation::DecrementBefore => {
                (BinaryOperation::Subtract, false)
            }
            StepOperation::DecrementAfter => {
                (BinaryOperation::Subtract, is_needed)
            }
        };
        let destination = self.find_destination(changed, None)?;
        let old = self.load_old_value(destination);
        // What comes from memory is a copy already.
        let copy = match destination {
            Destination::Variable(variable) if is_old_needed => {
                self.add_copy(variable)
            }
            _ => old,
        };
        let one = Value::Constant(1);
        let new = self.change_value(destination, sign, old, one, changed);
        Ok(if is_old_needed { copy } else { new })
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
            self.add_step(target, Calculation::Copy(value));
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
        let is_changed = match &value.kind {
            TypedKind::Assign(_, target, _) | TypedKind::Step(_, target) => {
                is_target(target)
            }
            // An argument can be a result of the function.
            TypedKind::Call(_, arguments) => arguments.iter().any(is_target),
            _ => false,
        };
        let mut parts = value.list_parts().into_iter();
        is_changed || parts.any(|part| self.has_change(part, variable))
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
        let kind = if self.is_array_parameter(local) {
            ADDRESS_TYPE
        } else {
            self.find_type(known.unwrap_or(&KnownKind::Void))?
        };
        let name = name_local(self.source.locals, local);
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
            KnownKind::Pointer(_) => Ok(ADDRESS_TYPE),
            KnownKind::Void
            | KnownKind::Structure(_)
            | KnownKind::Array(..)
            | KnownKind::Fraction => Err(self.build_gap(STRUCTURES)),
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
        self.add_step(copy, Calculation::Copy(Value::Variable(variable)));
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
    /// * `calculation` - What the variable gets.
    fn add_step(&mut self, target: usize, calculation: Calculation) {
        self.add_step_kind(StepKind::Calculate(target, calculation));
    }

    /// Add a step of any kind to the open block.
    ///
    /// # Arguments
    /// * `kind` - What it does.
    fn add_step_kind(&mut self, kind: StepKind) {
        self.blocks.add_step(Step {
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
