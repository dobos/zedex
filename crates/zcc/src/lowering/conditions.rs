//! Conditions, loops and `switch`.
//!
//! **A condition has no value here, but two targets:** where to go if it is
//! true, and where if it is false. So `&&`, `||` and `!` need no operation:
//!
//! | Condition | Translated to |
//! |---|---|
//! | `a < b` | `if a < b go to yes, else no` |
//! | `!a` | the condition `a`, with `yes` and `no` exchanged |
//! | `a && b` | `a` with the targets *second* and `no`; at *second*, `b` |
//! | `a \|\| b` | `a` with the targets `yes` and *second*; at *second*, `b` |
//!
//! If `a` decides, `b` is never calculated, as it has to be. Only where a
//! value is needed, as in `bool c = a && b;`, one is made: 1 at the end of one
//! way, 0 at the end of the other.
//!
//! **A loop** has its condition behind the body, so that each round needs one
//! jump (D215):
//!
//! ```text
//!          go to test
//! body:    ...
//! next:    the steps of a for; continue leads here
//! test:    if i < 8 go to body, else end
//! end:     break leads here
//! ```
//!
//! This is textbook knowledge, known as *jumping code*. No source was read.

use super::{Gap, Translator};
use crate::checker::checked::{
    CheckedBranch, CheckedCase, CheckedLoop, CheckedStatement,
};
use crate::checker::typed::{Typed, TypedKind};
use crate::checker::types::KnownKind;
use crate::intermediate::{Calculation, Comparison, End, NumberType, Value};
use crate::tree::{BinaryOperation, UnaryOperation};

/// A target is a loop or `switch` around a statement, with the labels that a
/// jump out of it can need.
pub(super) struct Target {
    /// Where `break` goes.
    pub breaks: usize,
    /// Where `continue` goes. Nothing for a `switch`.
    pub continues: Option<usize>,
    /// The value and label of each case. `default` has no value.
    cases: Vec<(Option<i64>, usize)>,
}

impl Target {
    /// Find where a `goto` goes.
    ///
    /// # Arguments
    /// * `value` - The value of the case, or nothing for `default`.
    ///
    /// # Returns
    /// The label, or nothing for a loop.
    pub fn find_case(&self, value: Option<i64>) -> Option<usize> {
        let mut cases = self.cases.iter();
        let found = cases.find(|(number, _)| *number == value);
        found.map(|(_, label)| *label)
    }
}

impl Translator<'_> {
    /// Translate a condition to jumps.
    ///
    /// # Arguments
    /// * `value` - The condition.
    /// * `yes` - The label for true.
    /// * `no` - The label for false.
    ///
    /// # Errors
    /// Fails at a gap.
    pub(super) fn translate_condition(
        &mut self,
        value: &Typed,
        yes: usize,
        no: usize,
    ) -> Result<(), Gap> {
        let comparison = match &value.kind {
            TypedKind::Constant(number) => {
                let target = if *number != 0 { yes } else { no };
                self.end_block(End::Jump(target));
                return Ok(());
            }
            TypedKind::Unary(UnaryOperation::Not, inner) => {
                return self.translate_condition(inner, no, yes);
            }
            TypedKind::Binary(
                operation @ (BinaryOperation::LogicalAnd
                | BinaryOperation::LogicalOr),
                left,
                right,
            ) => {
                if *operation == BinaryOperation::LogicalAnd {
                    let second = self.blocks.add_label("and");
                    self.translate_condition(left, second, no)?;
                    self.begin_block(second);
                } else {
                    let second = self.blocks.add_label("or");
                    self.translate_condition(left, yes, second)?;
                    self.begin_block(second);
                }
                return self.translate_condition(right, yes, no);
            }
            TypedKind::Conditional(condition, first, second) => {
                let labels = ["then", "else"].map(|n| self.blocks.add_label(n));
                self.translate_condition(condition, labels[0], labels[1])?;
                self.begin_block(labels[0]);
                self.translate_condition(first, yes, no)?;
                self.begin_block(labels[1]);
                return self.translate_condition(second, yes, no);
            }
            TypedKind::Binary(operation, left, right)
                if operation.is_comparison()
                    && left.known.kind != KnownKind::StringAddress =>
            {
                let (kind, left, right) = self.translate_sides(left, right)?;
                Comparison {
                    kind,
                    operation: *operation,
                    left,
                    right,
                }
            }
            TypedKind::Convert(inner)
                if inner.known.kind != KnownKind::Bool =>
            {
                self.build_comparison(inner)?
            }
            _ => self.build_comparison(value)?,
        };
        self.end_block(End::Branch(comparison, yes, no));
        Ok(())
    }

    /// Compare a value with 0. Everything else counts as true.
    ///
    /// # Arguments
    /// * `value` - The value.
    ///
    /// # Returns
    /// The comparison.
    ///
    /// # Errors
    /// Fails at a gap.
    fn build_comparison(&mut self, value: &Typed) -> Result<Comparison, Gap> {
        Ok(Comparison {
            kind: self.find_type(&value.known.kind)?,
            operation: BinaryOperation::NotEqual,
            left: self.translate_value(value)?,
            right: Value::Constant(0),
        })
    }

    /// Translate `&&` or `||` where its value is needed.
    ///
    /// # Arguments
    /// * `value` - The condition.
    /// * `target` - The variable that gets the value, if there is one.
    ///
    /// # Returns
    /// The variable with the value.
    ///
    /// # Errors
    /// Fails at a gap.
    pub(super) fn translate_logical(
        &mut self,
        value: &Typed,
        target: Option<usize>,
    ) -> Result<Value, Gap> {
        let target =
            target.unwrap_or_else(|| self.add_temporary(NumberType::U8));
        let [yes, no, end] =
            ["true", "false", "end"].map(|n| self.blocks.add_label(n));
        self.translate_condition(value, yes, no)?;
        self.begin_block(yes);
        self.add_step(target, Calculation::Copy(Value::Constant(1)));
        self.end_block(End::Jump(end));
        self.begin_block(no);
        self.add_step(target, Calculation::Copy(Value::Constant(0)));
        self.begin_block(end);
        Ok(Value::Variable(target))
    }

    /// Translate `condition ? yes : no`.
    ///
    /// # Arguments
    /// * `condition` - The condition.
    /// * `yes` - The value if it is true.
    /// * `no` - The value if it is false.
    /// * `kind` - The type of both.
    /// * `target` - The variable that gets the value, if there is one.
    ///
    /// # Returns
    /// The variable with the value.
    ///
    /// # Errors
    /// Fails at a gap.
    pub(super) fn translate_choice(
        &mut self,
        condition: &Typed,
        yes: &Typed,
        no: &Typed,
        kind: NumberType,
        target: Option<usize>,
    ) -> Result<Value, Gap> {
        let target = target.unwrap_or_else(|| self.add_temporary(kind));
        let [first, second, end] =
            ["then", "else", "end"].map(|n| self.blocks.add_label(n));
        self.translate_condition(condition, first, second)?;
        self.begin_block(first);
        self.translate_to(yes, Some(target))?;
        self.end_block(End::Jump(end));
        self.begin_block(second);
        self.translate_to(no, Some(target))?;
        self.begin_block(end);
        Ok(Value::Variable(target))
    }

    /// Translate a chain of `if` and `else if`.
    ///
    /// # Arguments
    /// * `branches` - The conditions with what they decide about.
    /// * `otherwise` - What stands behind the last `else`.
    ///
    /// # Errors
    /// Fails at the first gap.
    pub(super) fn translate_branches(
        &mut self,
        branches: &[CheckedBranch],
        otherwise: Option<&CheckedStatement>,
    ) -> Result<(), Gap> {
        let end = self.blocks.add_label("end");
        for (index, branch) in branches.iter().enumerate() {
            let is_last = index + 1 == branches.len() && otherwise.is_none();
            let yes = self.blocks.add_label("then");
            let no = if is_last {
                end
            } else {
                self.blocks.add_label("else")
            };
            self.begin_statement(branch.condition.place);
            self.translate_condition(&branch.condition, yes, no)?;
            self.begin_block(yes);
            self.translate_statements(std::slice::from_ref(&branch.body))?;
            self.end_block(End::Jump(end));
            self.begin_block(no);
        }
        if let Some(body) = otherwise {
            self.translate_statements(std::slice::from_ref(body))?;
            self.begin_block(end);
        }
        Ok(())
    }

    /// Translate a loop.
    ///
    /// # Arguments
    /// * `parts` - Its parts.
    ///
    /// # Errors
    /// Fails at the first gap.
    pub(super) fn translate_loop(
        &mut self,
        parts: &CheckedLoop,
    ) -> Result<(), Gap> {
        // while (true) needs no test.
        let condition = parts.condition.as_ref();
        let condition =
            condition.filter(|c| c.get_value().is_none_or(|v| v == 0));
        let [body, next, end] =
            ["body", "next", "end"].map(|n| self.blocks.add_label(n));
        // A round without a test begins with the body again.
        let test = match condition {
            Some(_) => self.blocks.add_label("test"),
            None => body,
        };
        if !parts.is_body_first {
            self.end_block(End::Jump(test));
        }
        self.targets.push(Target {
            breaks: end,
            continues: Some(if parts.steps.is_empty() { test } else { next }),
            cases: vec![],
        });
        self.blocks.notice_use(body);
        self.begin_block(body);
        self.translate_statements(std::slice::from_ref(&*parts.body))?;
        self.targets.pop();
        if !parts.steps.is_empty() {
            self.begin_block(next);
            self.translate_statements(&parts.steps)?;
        }
        if let Some(condition) = condition {
            self.begin_block(test);
            self.begin_statement(condition.place);
            self.translate_condition(condition, body, end)?;
        } else {
            self.end_block(End::Jump(body));
        }
        self.begin_block(end);
        Ok(())
    }

    /// Translate a `switch`.
    ///
    /// # Arguments
    /// * `value` - What is compared with the cases.
    /// * `cases` - The cases.
    ///
    /// # Errors
    /// Fails at the first gap.
    pub(super) fn translate_switch(
        &mut self,
        value: &Typed,
        cases: &[CheckedCase],
    ) -> Result<(), Gap> {
        let value = self.translate_value(value)?;
        let end = self.blocks.add_label("end");
        // A goto can lead to a case further down, so all labels come first.
        let mut labels = Vec::new();
        let mut targets = Vec::new();
        for case in cases {
            let label = match case.values.first() {
                Some(first) => self.blocks.add_label(&format!("case {first}")),
                None => {
                    let label = self.blocks.add_label("default");
                    targets.push((None, label));
                    label
                }
            };
            let values = case.values.iter();
            targets.extend(values.map(|value| (Some(*value), label)));
            labels.push(label);
        }
        let target = Target {
            breaks: end,
            continues: None,
            cases: targets,
        };
        // Without a default, all other values go on behind the switch.
        let others = target.find_case(None).unwrap_or(end);
        let numbers = target.cases.iter();
        let numbers = numbers
            .filter_map(|(value, label)| value.map(|value| (value, *label)));
        self.end_block(End::Switch(value, numbers.collect(), others));
        self.targets.push(target);
        for (case, label) in cases.iter().zip(labels) {
            self.begin_block(label);
            self.translate_statements(&case.statements)?;
        }
        self.targets.pop();
        self.begin_block(end);
        Ok(())
    }

    /// Jump out of what is around a statement.
    ///
    /// # Arguments
    /// * `find_label` - Finds the label in a loop or `switch`, or nothing if
    ///   the jump does not belong to it.
    pub(super) fn leave_target(
        &mut self,
        find_label: impl Fn(&Target) -> Option<usize>,
    ) {
        let label = self.targets.iter().rev().find_map(find_label);
        // The checker has reported a jump without a target.
        if let Some(label) = label {
            self.end_block(End::Jump(label));
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/lowering/test_conditions.rs"]
mod tests;
