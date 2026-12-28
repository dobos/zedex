//! `switch`, and the statements that jump: `break`, `continue`, `goto`.
//!
//! A jump leaves what is around it. So the loops and `switch` statements that
//! are open at the moment are a stack, as the names of the blocks are. `break`
//! belongs to the last one, `continue` to the last loop, `goto case` to the
//! last `switch`.
//!
//! Each of them collects what is known on the ways that leave it, see `flow`.
//!
//! The values of the cases are constants with the type of what stands in the
//! brackets. `goto case 5` can stand in front of `case 5`, so it is only
//! compared with the cases when all are known.

use std::collections::BTreeMap;

use super::Checker;
use super::checked::{CheckedCase, CheckedKind};
use super::flow::Flow;
use super::types::{KnownKind, KnownType};
use crate::messages::{MessageKind, Place};
use crate::tree::{AllowanceKind, Case, Expression};

/// A target is a loop or `switch` that is open.
pub(super) struct Target {
    /// Whether it is a loop.
    is_loop: bool,
    /// What is known on all ways that `break` takes.
    pub breaks: Flow,
    /// The same for `continue`.
    pub continues: Flow,
    /// The type of the cases. Nothing for a loop, or after a mistake.
    known: Option<KnownType>,
    /// All `goto case` with their values, and `goto default` without one.
    jumps: Vec<(Option<i64>, Place)>,
}

impl Target {
    /// Build the target for a loop.
    ///
    /// # Arguments
    /// * `flow` - The flow of a place that nothing jumps to yet.
    ///
    /// # Returns
    /// The target.
    fn build_loop(flow: Flow) -> Self {
        Self {
            is_loop: true,
            breaks: flow.clone(),
            continues: flow,
            known: None,
            jumps: vec![],
        }
    }
}

impl Checker<'_> {
    /// Begin a loop.
    pub(super) fn begin_loop(&mut self) {
        let flow = self.get_closed_flow();
        self.position.targets.push(Target::build_loop(flow));
    }

    /// End a loop or `switch`.
    ///
    /// # Returns
    /// What was collected.
    pub(super) fn end_target(&mut self) -> Target {
        let target = self.position.targets.pop();
        target.unwrap_or_else(|| Target::build_loop(Flow::default()))
    }

    /// Check a `break` or `continue`.
    ///
    /// # Arguments
    /// * `is_break` - Which of them it is.
    /// * `place` - Where it is.
    pub(super) fn check_jump(&mut self, is_break: bool, place: Place) {
        let flow = self.leave_flow();
        let mut targets = self.position.targets.iter_mut().rev();
        let Some(target) = targets.find(|t| is_break || t.is_loop) else {
            let text = if is_break {
                "break ends a loop or a switch, but there is none around it"
            } else {
                "continue is for loops, but there is none around it"
            };
            self.report(place, MessageKind::WrongJump, text.to_string());
            return;
        };
        let ways = if is_break {
            &mut target.breaks
        } else {
            &mut target.continues
        };
        *ways = std::mem::take(ways).combine(flow);
    }

    /// Check a `goto case` or `goto default`.
    ///
    /// # Arguments
    /// * `value` - The value of the case, or nothing for `default`.
    /// * `place` - Where it is.
    ///
    /// # Returns
    /// Its meaning, or nothing after a mistake.
    ///
    /// # Details
    /// The case that it goes to begins with what is known in front of all
    /// cases. This way has at least the same, so it changes nothing there.
    pub(super) fn check_goto(
        &mut self,
        value: Option<&Expression>,
        place: Place,
    ) -> Option<CheckedKind> {
        let index = self.position.targets.iter().rposition(|t| !t.is_loop);
        let known = index.and_then(|i| self.position.targets[i].known.clone());
        if index.is_none() {
            let text = "goto is only possible in a switch".to_string();
            self.report(place, MessageKind::WrongJump, text);
        }
        let mut number = None;
        if let Some(value) = value {
            number = self.check_case_value(value, known.as_ref());
            if let (Some(index), Some(number)) = (index, number) {
                let jumps = &mut self.position.targets[index].jumps;
                jumps.push((Some(number), value.place));
            }
        } else if let Some(index) = index {
            self.position.targets[index].jumps.push((None, place));
        }
        self.leave_flow();
        (value.is_some() == number.is_some())
            .then_some(CheckedKind::Goto(number))
    }

    /// Calculate the value of a case.
    ///
    /// # Arguments
    /// * `value` - The expression.
    /// * `known` - The type that it needs, or nothing after a mistake.
    ///
    /// # Returns
    /// The value, or nothing after a mistake.
    fn check_case_value(
        &mut self,
        value: &Expression,
        known: Option<&KnownType>,
    ) -> Option<i64> {
        let Some(known) = known else {
            self.check_lost_expression(value);
            return None;
        };
        let typed = self.check_expression_for(value, known)?;
        self.evaluate(&typed)
    }

    /// Check a `switch`.
    ///
    /// # Arguments
    /// * `value` - What is compared with the cases.
    /// * `cases` - The cases. A name is known from its declaration to the last
    ///   one of them.
    /// * `place` - Where the `switch` is.
    ///
    /// # Returns
    /// Its meaning, or nothing after a mistake in its value.
    pub(super) fn check_switch(
        &mut self,
        value: &Expression,
        cases: &[Case],
        place: Place,
    ) -> Option<CheckedKind> {
        let mut typed = self.check_expression(value);
        self.follow_checked(typed.as_ref());
        let mut known = None;
        if let Some(typed) = &mut typed {
            if typed.known.is_number() || typed.known.is_condition() {
                self.warn_lost_comparison(typed);
                known = Some(KnownType::new(typed.known.kind.clone()));
            } else {
                let text = format!(
                    "switch needs a number, a character or a bool, not {}",
                    typed.known
                );
                self.report(value.place, MessageKind::WrongType, text);
            }
        }
        let closed = self.get_closed_flow();
        self.position.targets.push(Target {
            is_loop: false,
            known: known.clone(),
            ..Target::build_loop(closed.clone())
        });
        self.position.scopes.begin();
        let start = self.exchange_flow(closed);
        let mut found = BTreeMap::new();
        let mut is_complete = known.is_some();
        let mut default = None;
        let mut checked = Vec::new();
        for (index, case) in cases.iter().enumerate() {
            let values = self.check_case_values(
                case,
                known.as_ref(),
                &mut found,
                &mut default,
            );
            is_complete &= values.len() == case.values.len();
            let is_last = index + 1 == cases.len();
            // An empty case shares the statements of the next one.
            self.combine_flow(start.clone());
            let statements = self.check_statements(&case.statements);
            checked.push(CheckedCase { values, statements });
            if is_last || !case.statements.is_empty() {
                self.verify_case_end(case, is_last);
            }
        }
        self.position.scopes.end();
        let target = self.end_target();
        let is_allowed = self.is_allowed(AllowanceKind::Fallthrough, place);
        // With `true` and `false`, or 256 values of a u8, no others are left.
        let range = known.as_ref().and_then(KnownType::get_range);
        let has_all = range
            .is_some_and(|(first, last)| found.len() as i64 > last - first);
        if default.is_none() && !has_all {
            // All other values go on behind the switch, as in C.
            self.combine_flow(start);
            if !is_allowed {
                let text = "this switch needs a default, for all other values";
                self.report(place, MessageKind::MissingCase, text.to_string());
            }
        }
        self.combine_flow(target.breaks);
        for (number, place) in target.jumps {
            let Some(number) = number else {
                // Without the pragma, there was a message already.
                if default.is_none() && (is_allowed || has_all) {
                    let text = "there is no default in this switch";
                    let kind = MessageKind::MissingCase;
                    self.report(place, kind, text.to_string());
                }
                continue;
            };
            if is_complete && !found.contains_key(&number) {
                let kind = known.as_ref().map(|known| &known.kind);
                let value = match u8::try_from(number) {
                    Ok(code @ b' '..=b'~')
                        if kind == Some(&KnownKind::Char) =>
                    {
                        format!("'{}'", char::from(code))
                    }
                    _ if kind == Some(&KnownKind::Bool) => {
                        (number != 0).to_string()
                    }
                    _ => number.to_string(),
                };
                let text = format!("there is no case {value} in this switch");
                self.report(place, MessageKind::MissingCase, text);
            }
        }
        Some(CheckedKind::Switch(typed?, checked))
    }

    /// Check the values of a case.
    ///
    /// # Arguments
    /// * `case` - The case.
    /// * `known` - The type of the values, or nothing after a mistake.
    /// * `found` - The values so far, with their lines. The new ones are added.
    /// * `default` - The line of `default`, if there was one.
    ///
    /// # Returns
    /// The values, without those that have a mistake.
    fn check_case_values(
        &mut self,
        case: &Case,
        known: Option<&KnownType>,
        found: &mut BTreeMap<i64, usize>,
        default: &mut Option<usize>,
    ) -> Vec<i64> {
        let mut numbers = Vec::new();
        if case.values.is_empty()
            && let Some(line) = default.replace(case.place.line)
        {
            let text = format!("there is a default already, in line {line}");
            self.report(case.place, MessageKind::RepeatedCase, text);
        }
        for value in &case.values {
            let Some(number) = self.check_case_value(value, known) else {
                continue;
            };
            numbers.push(number);
            if let Some(line) = found.get(&number) {
                let text = format!(
                    "there is a case for this value already, in line {line}"
                );
                self.report(value.place, MessageKind::RepeatedCase, text);
            } else {
                found.insert(number, value.place.line);
            }
        }
        numbers
    }

    /// Verify that a case does not run into the next one.
    ///
    /// # Arguments
    /// * `case` - The case.
    /// * `is_last` - Whether it is the last one.
    fn verify_case_end(&mut self, case: &Case, is_last: bool) {
        if self.position.flow.is_dead
            || self.is_allowed(AllowanceKind::Fallthrough, case.place)
        {
            return;
        }
        let what = if is_last {
            "comes to the end of the switch"
        } else {
            "runs into the next one"
        };
        let text = format!(
            "this case {what}; it has to end with break, continue, return or \
             goto"
        );
        self.report(case.place, MessageKind::OpenCase, text);
        // As if there were a break.
        let flow = self.leave_flow();
        if let Some(target) = self.position.targets.last_mut() {
            target.breaks = std::mem::take(&mut target.breaks).combine(flow);
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/checker/test_jumps.rs"]
mod tests;
