//! Round 3 for expressions: is every name known?
//!
//! For now, this only looks at names. The types of expressions follow.
//!
//! The parts are visited in the order in which they are calculated, from left
//! to right, because `out u8 key` declares a variable in the middle:
//! `read_key(out u8 key) && key != 0`.

use super::Checker;
use super::scopes::Local;
use crate::messages::{MessageKind, Place};
use crate::tree::{Argument, Expression, ExpressionKind, Storage};

impl Checker<'_> {
    /// Check the names in an expression.
    ///
    /// # Arguments
    /// * `expression` - The expression.
    pub(super) fn check_expression(&mut self, expression: &Expression) {
        self.check_parts(expression);
        // In a function, they are kept until its end is reached.
        if !self.is_in_function {
            self.report_unknown_names();
        }
    }

    /// Check an expression and all its parts.
    ///
    /// # Arguments
    /// * `expression` - The expression.
    fn check_parts(&mut self, expression: &Expression) {
        match &expression.kind {
            ExpressionKind::Number(_)
            | ExpressionKind::Fraction(_)
            | ExpressionKind::Character(_)
            | ExpressionKind::Text(_)
            | ExpressionKind::Truth(_) => {}
            ExpressionKind::Name(name) => {
                self.check_name(name, expression.place);
            }
            ExpressionKind::List(values) => {
                for value in values {
                    self.check_parts(value);
                }
            }
            ExpressionKind::Unary(_, value)
            | ExpressionKind::Step(_, value)
            | ExpressionKind::Field(value, _)
            | ExpressionKind::PointedField(value, _) => {
                self.check_parts(value);
            }
            ExpressionKind::Binary(_, left, right)
            | ExpressionKind::Assign(_, left, right)
            | ExpressionKind::Element(left, right) => {
                self.check_parts(left);
                self.check_parts(right);
            }
            ExpressionKind::Conditional(condition, yes, no) => {
                self.check_parts(condition);
                self.check_parts(yes);
                self.check_parts(no);
            }
            ExpressionKind::Cast(wanted, value) => {
                self.resolve_type(wanted);
                self.check_parts(value);
            }
            ExpressionKind::TypeSize(measured) => {
                self.resolve_type(measured);
            }
            ExpressionKind::ValueSize(value) => {
                // sizeof(Ball) looks like sizeof(ball).
                if !self.is_type_name(value) {
                    self.check_parts(value);
                }
            }
            ExpressionKind::Call(function, arguments) => {
                self.check_parts(function);
                for argument in arguments {
                    self.check_argument(argument);
                }
            }
        }
    }

    /// Check an argument of a call.
    ///
    /// # Arguments
    /// * `argument` - The argument. `out u8 x` declares a variable.
    fn check_argument(&mut self, argument: &Argument) {
        match argument {
            Argument::Value(value) | Argument::Result(value) => {
                self.check_parts(value);
            }
            Argument::NewResult(wanted, name, place) => {
                let storage = Storage::Normal;
                let known = self.resolve_variable_type(wanted, storage, None);
                self.add_local(Local {
                    name: name.clone(),
                    place: *place,
                    word: "variable",
                    known,
                    value: None,
                    depth: 0,
                });
            }
            Argument::IgnoredResult => {}
        }
    }

    /// Check whether an expression is only the name of a type.
    ///
    /// # Arguments
    /// * `expression` - The expression.
    ///
    /// # Returns
    /// True for a struct or a name from `typedef`.
    fn is_type_name(&self, expression: &Expression) -> bool {
        let ExpressionKind::Name(name) = &expression.kind else {
            return false;
        };
        self.scopes.find(name).is_none()
            && self
                .find_symbol(name)
                .is_some_and(|(_, symbol)| symbol.kind.is_type())
    }

    /// Check a name that stands for a value or a function.
    ///
    /// # Arguments
    /// * `name` - The name.
    /// * `place` - Where it is.
    fn check_name(&mut self, name: &str, place: Place) {
        if self.scopes.find(name).is_some() {
            return;
        }
        match self.find_symbol(name) {
            Some((_, symbol)) if symbol.kind.is_type() => {
                let text = format!("{name} is a type, not a value");
                self.report(place, MessageKind::WrongName, text);
            }
            Some(_) => {}
            None => self.unknown.push((name.to_string(), place)),
        }
    }

    /// Report all unknown names since the last time, each once.
    ///
    /// # Details
    /// At the end of a function, all its variables are known. So the message
    /// can say whether there is one with this name at another place.
    pub(super) fn report_unknown_names(&mut self) {
        let mut reported: Vec<String> = Vec::new();
        for (name, place) in std::mem::take(&mut self.unknown) {
            if reported.contains(&name) {
                continue;
            }
            let text = match self.scopes.find_anywhere(&name) {
                Some(local) => format!(
                    "{name} is not known here; the one in line {} begins \
                     behind its declaration and ends with its block",
                    local.place.line
                ),
                None => format!("{name} is unknown"),
            };
            self.report(place, MessageKind::UnknownName, text);
            reported.push(name);
        }
    }
}
