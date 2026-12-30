//! Which way does the program go, and what has a value there?
//!
//! The checker goes through a function in the order in which it runs, and
//! keeps a *flow* on the way: can this place be reached, and which variables
//! surely have a value? Where two ways meet, only what both have stays:
//!
//! ```text
//! u8 a, b;                        { }
//! if (x > 1) {                    { }
//!     a = 5; b = 5;               { a b }
//! } else {                        { }
//!     a = 6;                      { a }
//! }                               { a b } and { a } meet: { a }
//! ```
//!
//! `return`, `break`, `continue`, `goto` and calls of `[noreturn]` functions
//! leave. What stands behind them
//! cannot be reached, and a way that cannot be reached does not count where it
//! meets another one. So after `if (x > 1) { return 1; } else { a = 6; }`, `a`
//! has a value.
//!
//! **Loops.** The body of a `while` may never run, so what it sets does not
//! count behind it. One pass is enough: a second round has at least the values
//! of the first one. Behind the loop come the way on which the condition is
//! false and all `break`. If the condition is always true, only `break` is
//! left.
//!
//! **Conditions** have two ends. In `x > 1 && read(out a)`, `a` has a value if
//! the whole is true, but not if it is false.
//!
//! These are the rules of C#, where they are called *reachability* and
//! *definite assignment*. No source was read.
//!
//! Only single values are followed. Arrays and structs are often filled piece
//! by piece. An `asm` block can do everything, so all counts as set behind it.
//! It is no `return`, though: the compiler may have put something on the stack
//! that a `RET` would take for an address. Only `[naked]` functions have
//! nothing there, so they can end without one.

use std::collections::BTreeSet;

use super::Checker;
use super::scopes::Local;
use super::strings::can_write_string;
use super::typed::{CallForm, Typed, TypedKind};
use super::types::{KnownKind, KnownType};
use crate::messages::{MessageKind, Place};
use crate::tree::{AllowanceKind, BinaryOperation, Direction, UnaryOperation};

/// A flow is what is known at one place of a function.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Flow {
    /// Whether the program never comes here.
    pub is_dead: bool,
    /// Whether there was a message about that already.
    is_noted: bool,
    /// The locals that have a value, by their place in the function.
    assigned: BTreeSet<usize>,
}

impl Flow {
    /// Build the flow of a place that is never reached.
    ///
    /// # Returns
    /// The flow. There was no message about it yet.
    fn build_dead() -> Self {
        Self {
            is_dead: true,
            ..Self::default()
        }
    }

    /// Combine two ways that meet.
    ///
    /// # Arguments
    /// * `other` - The other way.
    ///
    /// # Returns
    /// What is known on both. A way that is never reached does not count.
    pub fn combine(self, other: Self) -> Self {
        match (self.is_dead, other.is_dead) {
            (true, true) => Self {
                is_noted: self.is_noted && other.is_noted,
                ..self
            },
            (true, false) => other,
            (false, true) => self,
            (false, false) => Self {
                assigned: &self.assigned & &other.assigned,
                ..self
            },
        }
    }
}

impl Checker<'_> {
    /// Go on at another place.
    ///
    /// # Arguments
    /// * `flow` - What is known there.
    ///
    /// # Returns
    /// What was known at the old place.
    pub(super) fn exchange_flow(&mut self, flow: Flow) -> Flow {
        std::mem::replace(&mut self.position.flow, flow)
    }

    /// Leave the current place, behind `return` and the like.
    ///
    /// # Returns
    /// What was known here.
    pub(super) fn leave_flow(&mut self) -> Flow {
        let next = self.get_closed_flow();
        self.exchange_flow(next)
    }

    /// Get the flow of a place that no way leads to so far.
    ///
    /// # Returns
    /// A flow that is never reached. If that is so for the current place too,
    /// it is the same region, and one message is enough for both.
    pub(super) fn get_closed_flow(&self) -> Flow {
        if self.position.flow.is_dead {
            self.position.flow.clone()
        } else {
            Flow::build_dead()
        }
    }

    /// Combine the current way with another one that comes here.
    ///
    /// # Arguments
    /// * `other` - What is known on the other way.
    pub(super) fn combine_flow(&mut self, other: Flow) {
        let flow = std::mem::take(&mut self.position.flow);
        self.position.flow = flow.combine(other);
    }

    /// Warn if a statement is never reached. Those behind it stay silent.
    ///
    /// # Arguments
    /// * `place` - Where the statement is.
    pub(super) fn verify_reached(&mut self, place: Place) {
        let flow = &mut self.position.flow;
        if flow.is_dead && !flow.is_noted {
            flow.is_noted = true;
            let text = "the program never comes here".to_string();
            self.warn(place, MessageKind::DeadCode, text);
        }
    }

    /// Follow an expression that was checked.
    ///
    /// # Arguments
    /// * `value` - The expression. After a mistake there is none, and nobody
    ///   knows what it would have set. Then everything counts as set.
    pub(super) fn follow_checked(&mut self, value: Option<&Typed>) {
        match value {
            Some(value) => self.follow_expression(value),
            None => self.assign_all(),
        }
    }

    /// Follow a condition that was checked.
    ///
    /// # Arguments
    /// * `value` - The condition, or nothing after a mistake.
    ///
    /// # Returns
    /// What is known if it is true, and if it is false.
    pub(super) fn follow_checked_condition(
        &mut self,
        value: Option<&Typed>,
    ) -> (Flow, Flow) {
        if let Some(value) = value {
            return self.follow_condition(value);
        }
        self.assign_all();
        (self.position.flow.clone(), self.position.flow.clone())
    }

    /// Follow a condition to both of its ends.
    ///
    /// # Arguments
    /// * `value` - The condition.
    ///
    /// # Returns
    /// What is known if it is true, and if it is false.
    fn follow_condition(&mut self, value: &Typed) -> (Flow, Flow) {
        match &value.kind {
            TypedKind::Constant(number) => {
                let flow = self.position.flow.clone();
                let never = self.get_closed_flow();
                if *number != 0 {
                    (flow, never)
                } else {
                    (never, flow)
                }
            }
            TypedKind::Unary(UnaryOperation::Not, inner) => {
                let (yes, no) = self.follow_condition(inner);
                (no, yes)
            }
            TypedKind::Binary(BinaryOperation::LogicalAnd, left, right) => {
                let (yes, first_no) = self.follow_condition(left);
                self.position.flow = yes;
                let (yes, no) = self.follow_condition(right);
                (yes, first_no.combine(no))
            }
            TypedKind::Binary(BinaryOperation::LogicalOr, left, right) => {
                let (first_yes, no) = self.follow_condition(left);
                self.position.flow = no;
                let (yes, no) = self.follow_condition(right);
                (first_yes.combine(yes), no)
            }
            _ => {
                self.follow_expression(value);
                (self.position.flow.clone(), self.position.flow.clone())
            }
        }
    }

    /// Follow an expression in the order in which it is calculated.
    ///
    /// # Arguments
    /// * `value` - The expression.
    pub(super) fn follow_expression(&mut self, value: &Typed) {
        match &value.kind {
            TypedKind::Constant(_)
            | TypedKind::Fraction(_)
            | TypedKind::StringConstant(_)
            | TypedKind::Function(_)
            | TypedKind::StringSize(_)
            | TypedKind::IgnoredResult => {}
            TypedKind::Name(name, _) => self.verify_assigned(name, value.place),
            TypedKind::List(values) | TypedKind::Concatenation(values) => {
                for value in values {
                    self.follow_expression(value);
                }
            }
            TypedKind::Unary(UnaryOperation::Locate, place) => {
                // Whoever has the address can give it a value.
                self.follow_place(place);
                self.assign_place(place);
            }
            TypedKind::Unary(UnaryOperation::Not, _)
            | TypedKind::Binary(
                BinaryOperation::LogicalAnd | BinaryOperation::LogicalOr,
                ..,
            ) => {
                let (yes, no) = self.follow_condition(value);
                self.position.flow = yes.combine(no);
            }
            TypedKind::Convert(inner) if can_write_string(value, inner) => {
                // As with &, a function that gets this address can fill it.
                self.follow_place(inner);
                self.assign_place(inner);
            }
            TypedKind::Unary(_, inner)
            | TypedKind::Convert(inner)
            | TypedKind::StringCopy(inner)
            | TypedKind::StringPieces(inner)
            | TypedKind::FormattedValue(inner, _)
            | TypedKind::AlignedString(inner, _)
            | TypedKind::Step(_, inner)
            | TypedKind::Field(inner, _) => self.follow_expression(inner),
            TypedKind::Binary(_, left, right)
            | TypedKind::Element(left, right) => {
                self.follow_expression(left);
                self.follow_expression(right);
            }
            TypedKind::Assign(operation, target, inner) => {
                if operation.is_some() {
                    self.follow_expression(target);
                } else {
                    self.follow_place(target);
                }
                self.follow_expression(inner);
                self.assign_place(target);
            }
            TypedKind::Conditional(condition, yes, no) => {
                let (first, second) = self.follow_condition(condition);
                self.position.flow = first;
                self.follow_expression(yes);
                let first = self.exchange_flow(second);
                self.follow_expression(no);
                self.combine_flow(first);
            }
            TypedKind::Call(name, values, form) => {
                self.follow_call(name, values, form);
            }
        }
    }

    /// Follow a call. Its results are there when it has ended.
    ///
    /// # Arguments
    /// * `name` - The function.
    /// * `values` - The arguments.
    /// * `form` - How the call is written.
    fn follow_call(&mut self, name: &str, values: &[Typed], form: &CallForm) {
        let index = self.find_symbol(name).map(|(index, _)| index);
        let signature = index.and_then(|index| self.find_signature(index));
        let parameters =
            signature.map_or_else(Vec::new, |signature| signature.parameters);
        let is_result = |index: usize| {
            let parameter = parameters.get(index);
            parameter.is_some_and(|p| p.direction == Direction::Out)
        };
        let mut order: Vec<_> = values.iter().enumerate().collect();
        match form {
            CallForm::Pointer(pointer) => self.follow_expression(pointer),
            CallForm::SwappedOperator => order.reverse(),
            CallForm::Named | CallForm::Operator => {}
        }
        for (index, value) in order {
            if is_result(index) {
                self.follow_place(value);
            } else {
                self.follow_expression(value);
            }
        }
        for (index, value) in values.iter().enumerate() {
            if is_result(index) {
                self.assign_place(value);
            }
        }
        if index.is_some_and(|index| self.has_attribute(index, "noreturn")) {
            self.leave_flow();
        }
    }

    /// Follow what is calculated to find a place in memory. The value there is
    /// not read.
    ///
    /// # Arguments
    /// * `place` - Something in memory.
    fn follow_place(&mut self, place: &Typed) {
        match &place.kind {
            TypedKind::Name(..) | TypedKind::IgnoredResult => {}
            TypedKind::Field(inner, _) => self.follow_place(inner),
            TypedKind::Element(array, index) => {
                if array.known.is_pointer() {
                    self.follow_expression(array);
                } else {
                    self.follow_place(array);
                }
                self.follow_expression(index);
            }
            _ => self.follow_expression(place),
        }
    }

    /// Note that a place in memory has a value now.
    ///
    /// # Arguments
    /// * `place` - The place. Only a whole variable matters. A string also has
    ///   a value if it is written character by character.
    fn assign_place(&mut self, place: &Typed) {
        match &place.kind {
            TypedKind::Name(name, _) => self.assign_local(name),
            TypedKind::Element(text, _)
                if matches!(text.known.kind, KnownKind::String(_)) =>
            {
                self.assign_place(text);
            }
            _ => {}
        }
    }

    /// Note that a local variable has a value now.
    ///
    /// # Arguments
    /// * `name` - Its name. If it is no local, nothing happens.
    pub(super) fn assign_local(&mut self, name: &str) {
        if let Some((index, _)) = self.position.scopes.find_with_index(name) {
            self.position.flow.assigned.insert(index);
        }
    }

    /// Note that all local variables have a value, because nobody knows which
    /// ones do.
    fn assign_all(&mut self) {
        let known = self.position.scopes.get_known();
        self.position.flow.assigned.extend(known);
    }

    /// Note an `asm` block.
    pub(super) fn follow_assembly(&mut self) {
        self.assign_all();
    }

    /// Check whether a local variable may have no value here.
    ///
    /// # Arguments
    /// * `index` - Its place in the function.
    /// * `local` - The variable.
    ///
    /// # Returns
    /// True if there is a way to this place that does not set it.
    fn is_unassigned(&self, index: usize, local: &Local) -> bool {
        let flow = &self.position.flow;
        matches!(local.word, "variable" | "out")
            && local.known.as_ref().is_some_and(is_single_value)
            && !flow.is_dead
            && !flow.assigned.contains(&index)
    }

    /// Verify that a variable has a value where it is read.
    ///
    /// # Arguments
    /// * `name` - The name.
    /// * `place` - Where it is read.
    fn verify_assigned(&mut self, name: &str, place: Place) {
        let found = self.position.scopes.find_with_index(name);
        let is_wrong = found.is_some_and(|(i, l)| self.is_unassigned(i, l));
        if !is_wrong || self.is_allowed(AllowanceKind::Unassigned, place) {
            return;
        }
        let text = format!(
            "{name} may have no value here; it needs one on every way that \
             leads to this place"
        );
        self.report(place, MessageKind::UnassignedVariable, text);
        // Once is enough.
        self.assign_local(name);
    }

    /// Verify that all results of a function have a value where it ends.
    ///
    /// # Arguments
    /// * `place` - The `return`. At the end of the function there is none,
    ///   and the parameter itself is named.
    pub(super) fn verify_results(&mut self, place: Option<Place>) {
        let locals = self.position.scopes.list_known();
        let wrong: Vec<_> = locals
            .into_iter()
            .filter(|(index, local)| {
                local.word == "out" && self.is_unassigned(*index, local)
            })
            .map(|(_, local)| (local.name.clone(), local.place))
            .collect();
        for (name, own_place) in wrong {
            let place = place.unwrap_or(own_place);
            if self.is_allowed(AllowanceKind::Unassigned, place) {
                continue;
            }
            let text = format!(
                "{name} is a result, but it may have no value when the \
                 function ends"
            );
            self.report(place, MessageKind::UnassignedVariable, text);
        }
    }

    /// Check whether the current function never comes back.
    ///
    /// # Returns
    /// True for `[noreturn]`.
    pub(super) fn is_without_end(&self) -> bool {
        let index = self.position.symbol;
        index.is_some_and(|index| self.has_attribute(index, "noreturn"))
    }

    /// Verify what is needed at the `}` of a function.
    ///
    /// # Arguments
    /// * `name` - The function.
    /// * `place` - Where its name is.
    pub(super) fn verify_end(&mut self, name: &str, place: Place) {
        // A naked function has only what its asm blocks say, also its RET.
        let index = self.position.symbol;
        let is_naked =
            index.is_some_and(|index| self.has_attribute(index, "naked"));
        if self.position.flow.is_dead || is_naked {
            return;
        }
        if self.is_without_end() {
            let text = format!(
                "{name} is noreturn, but it can come to its end and would \
                 return there"
            );
            self.report(place, MessageKind::MissingReturn, text);
            return;
        }
        self.verify_results(None);
        let result = self.position.result.as_ref();
        let has_result = result.is_some_and(|r| r.kind != KnownKind::Void);
        if has_result && !self.is_allowed(AllowanceKind::Unreturned, place) {
            let text = format!(
                "{name} has a result, but it can come to its end without a \
                 return"
            );
            self.report(place, MessageKind::MissingReturn, text);
        }
    }
}

/// Check whether a type is a value that is set as a whole.
///
/// # Arguments
/// * `known` - The type.
///
/// # Returns
/// False for arrays and structs. For the program, a string is a value.
fn is_single_value(known: &KnownType) -> bool {
    known.is_number()
        || known.is_condition()
        || known.is_address()
        || known.kind.is_string()
}

#[cfg(test)]
#[path = "../../tests/unit/checker/test_flow.rs"]
mod tests;
