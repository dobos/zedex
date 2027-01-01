//! Round 3 for functions and statements.
//!
//! This goes through the statements in the order of the source, and opens and
//! closes blocks on the way:
//!
//! - A name that is declared between `{` and `}` ends with the `}`. All cases
//!   of a `switch` are in the same braces, so they share their names.
//! - What is declared in the head of a `for` ends with the loop.
//! - A parameter ends with its function.
//!
//! No other place can declare a name. Behind `if` or a loop without braces, a
//! declaration is a mistake that the parser finds.

use super::attributes::{Owner, find_attribute};
use super::checked::{
    CheckedAssembly, CheckedBranch, CheckedKind, CheckedLoop, CheckedStatement,
    NewVariable,
};
use super::scopes::Local;
use super::typed::Typed;
use super::types::KnownKind;
use super::values::is_constant_number;
use super::{Checker, Position};
use crate::messages::{MessageKind, Place};
use crate::tree::{
    Attribute, Branch, Direction, Expression, ExpressionKind, ForLoop,
    Function, Statement, StatementKind, Storage, Variables,
};

impl Checker<'_> {
    /// Check a function with everything in it.
    ///
    /// # Arguments
    /// * `index` - Its symbol. For the type of a function pointer, only the
    ///   names of the parameters are checked, for all else nothing happens.
    pub(super) fn check_function(&mut self, index: usize) {
        let symbol = self.symbols[index];
        let Some(function) = self.get_function(index) else {
            return;
        };
        self.position = Position {
            source: symbol.source,
            is_in_function: true,
            symbol: Some(index),
            result: self.find_signature(index).and_then(|found| found.result),
            ..Position::default()
        };
        self.position.scopes.begin();
        self.add_parameters(function);
        if let Some(body) = &function.body {
            let statements = self.check_body(body);
            self.statements.insert(index, statements);
            self.verify_end(&function.name, function.place);
        }
        self.position.scopes.end();
        self.report_unknown_names();
        let scopes = std::mem::take(&mut self.position.scopes);
        self.locals.insert(index, scopes.into_locals());
    }

    /// Add the parameters of a function to its names.
    ///
    /// # Arguments
    /// * `function` - The function.
    pub(super) fn add_parameters(&mut self, function: &Function) {
        for parameter in &function.parameters {
            if parameter.name.is_empty() {
                // Only a type can do without it, and it has no code.
                continue;
            }
            let known = self.resolve_type(&parameter.wanted);
            let local = Local {
                name: parameter.name.clone(),
                place: parameter.place,
                word: match parameter.direction {
                    Direction::Copy => "parameter",
                    Direction::In => "in",
                    Direction::Out => "out",
                },
                known,
                value: None,
                is_static: false,
                depth: 0,
            };
            // Without a block, nothing can be hidden by the name.
            if function.body.is_some() {
                self.add_local(local);
            } else {
                self.add_free_local(local);
            }
        }
    }

    /// Check the statements of a block.
    ///
    /// # Arguments
    /// * `statements` - The statements.
    ///
    /// # Returns
    /// Their meaning, without those that have a mistake.
    fn check_body(
        &mut self,
        statements: &[Statement],
    ) -> Vec<CheckedStatement> {
        self.position.scopes.begin();
        let checked = self.check_statements(statements);
        self.position.scopes.end();
        checked
    }

    /// Check statements in the current block.
    ///
    /// # Arguments
    /// * `statements` - The statements.
    ///
    /// # Returns
    /// Their meaning, without those that have a mistake.
    pub(super) fn check_statements(
        &mut self,
        statements: &[Statement],
    ) -> Vec<CheckedStatement> {
        let statements = statements.iter();
        statements
            .filter_map(|statement| self.check_statement(statement))
            .collect()
    }

    /// Check one statement.
    ///
    /// # Arguments
    /// * `statement` - The statement.
    ///
    /// # Returns
    /// Its meaning, or nothing after a mistake.
    fn check_statement(
        &mut self,
        statement: &Statement,
    ) -> Option<CheckedStatement> {
        let place = statement.place;
        // For a block, the first statement in it is the better place.
        if !matches!(statement.kind, StatementKind::Block(_)) {
            self.verify_reached(place);
        }
        let kind = match &statement.kind {
            StatementKind::Block(statements) => {
                CheckedKind::Block(self.check_body(statements))
            }
            StatementKind::Variables(variables) => {
                CheckedKind::Variables(self.check_variables(variables)?)
            }
            StatementKind::Action(value) => {
                let typed = self.check_expression(value);
                self.follow_checked(typed.as_ref());
                CheckedKind::Action(typed?)
            }
            StatementKind::Return(value) => {
                self.check_return(value.as_ref(), place)?
            }
            StatementKind::If(branches, otherwise) => {
                self.check_branches(branches, otherwise.as_deref())?
            }
            StatementKind::While(condition, body) => {
                self.check_loop(Some(condition), body, &[])?
            }
            StatementKind::DoWhile(body, condition) => {
                self.check_late_loop(body, condition)?
            }
            StatementKind::For(parts) => self.check_for(parts, place)?,
            StatementKind::Switch(value, cases) => {
                self.check_switch(value, cases, place)?
            }
            StatementKind::Goto(value) => {
                self.check_goto(value.as_ref(), place)?
            }
            StatementKind::Break => {
                self.check_jump(true, place);
                CheckedKind::Break
            }
            StatementKind::Continue => {
                self.check_jump(false, place);
                CheckedKind::Continue
            }
            StatementKind::Assembly(attributes, text) => {
                self.check_attributes(attributes, Owner::Assembly, 1);
                self.check_changes(attributes);
                self.follow_assembly();
                CheckedKind::Assembly(CheckedAssembly {
                    changes: list_changes(attributes),
                    parts: self.check_assembly(text),
                    line: text.place.line,
                })
            }
        };
        Some(CheckedStatement { kind, place })
    }

    /// Check a `return`.
    ///
    /// # Arguments
    /// * `value` - The value behind it, if there is one.
    /// * `place` - Where it is.
    ///
    /// # Returns
    /// Its meaning, or nothing after a mistake.
    fn check_return(
        &mut self,
        value: Option<&Expression>,
        place: Place,
    ) -> Option<CheckedKind> {
        if self.is_without_end() {
            let text = "this function is noreturn, so it has no return";
            self.report(place, MessageKind::WrongJump, text.to_string());
        }
        let typed = self.check_result(value, place);
        self.verify_results(Some(place));
        self.leave_flow();
        Some(CheckedKind::Return(match value {
            Some(_) => Some(typed?),
            None => None,
        }))
    }

    /// Check the value of a `return`.
    ///
    /// # Arguments
    /// * `value` - The value, if there is one.
    /// * `place` - Where the `return` is.
    ///
    /// # Returns
    /// The value with its types. Nothing if there is none, or after a mistake.
    fn check_result(
        &mut self,
        value: Option<&Expression>,
        place: Place,
    ) -> Option<Typed> {
        let result = self.position.result.clone();
        let is_void = result.as_ref().map(|r| r.kind == KnownKind::Void);
        let text = match (value, is_void) {
            (Some(value), Some(false)) => {
                // The result is known here.
                let typed = self.check_expression_for(value, &result?);
                self.follow_checked(typed.as_ref());
                return typed;
            }
            (Some(value), _) => {
                self.check_lost_expression(value);
                self.follow_checked(None);
                "a void function has no result, so return stands alone"
            }
            (None, _) => "the function has a result, so return needs a value",
        };
        if is_void == Some(value.is_some()) {
            self.report(place, MessageKind::WrongType, text.to_string());
        }
        None
    }

    /// Check a chain of `if` and `else if`.
    ///
    /// # Arguments
    /// * `branches` - The branches.
    /// * `otherwise` - What stands behind the last `else`.
    ///
    /// # Returns
    /// Its meaning, or nothing after a mistake.
    fn check_branches(
        &mut self,
        branches: &[Branch],
        otherwise: Option<&Statement>,
    ) -> Option<CheckedKind> {
        let mut end = self.get_closed_flow();
        let mut checked = Vec::new();
        for branch in branches {
            let condition = self.check_condition(&branch.condition);
            let (yes, no) = self.follow_checked_condition(condition.as_ref());
            self.position.flow = yes;
            let body = self.check_statement(&branch.body);
            end = end.combine(self.exchange_flow(no));
            let parts = condition.zip(body);
            checked.push(
                parts
                    .map(|(condition, body)| CheckedBranch { condition, body }),
            );
        }
        let last = otherwise.map(|body| self.check_statement(body));
        self.combine_flow(end);
        let last = match last {
            Some(body) => Some(Box::new(body?)),
            None => None,
        };
        let checked = checked.into_iter().collect::<Option<_>>()?;
        Some(CheckedKind::If(checked, last))
    }

    /// Check a `for` loop.
    ///
    /// # Arguments
    /// * `parts` - All its parts.
    /// * `place` - Where it is.
    ///
    /// # Returns
    /// A block with what runs once and the loop, or nothing after a mistake.
    fn check_for(
        &mut self,
        parts: &ForLoop,
        place: Place,
    ) -> Option<CheckedKind> {
        self.position.scopes.begin();
        let mut statements = self.check_statements(&parts.start);
        let condition = parts.condition.as_ref();
        let kind = self.check_loop(condition, &parts.body, &parts.steps);
        self.position.scopes.end();
        statements.push(CheckedStatement { kind: kind?, place });
        Some(CheckedKind::Block(statements))
    }

    /// Check a loop with its condition in front.
    ///
    /// # Arguments
    /// * `condition` - The condition. Without one, it is always true.
    /// * `body` - What is repeated.
    /// * `steps` - What runs behind the body. It does not know its variables.
    ///
    /// # Returns
    /// Its meaning, or nothing after a mistake.
    fn check_loop(
        &mut self,
        condition: Option<&Expression>,
        body: &Statement,
        steps: &[Statement],
    ) -> Option<CheckedKind> {
        let mut end = self.get_closed_flow();
        let mut checked = None;
        if let Some(condition) = condition {
            checked = self.check_condition(condition);
            (self.position.flow, end) =
                self.follow_checked_condition(checked.as_ref());
        }
        self.begin_loop();
        let body = self.check_statement(body);
        let target = self.end_target();
        self.combine_flow(target.continues);
        let steps = self.check_statements(steps);
        self.position.flow = end.combine(target.breaks);
        if condition.is_some() && checked.is_none() {
            return None;
        }
        Some(CheckedKind::Loop(CheckedLoop {
            condition: checked,
            is_body_first: false,
            body: Box::new(body?),
            steps,
        }))
    }

    /// Check a loop with its condition behind the body.
    ///
    /// # Arguments
    /// * `body` - What is repeated.
    /// * `condition` - The condition.
    ///
    /// # Returns
    /// Its meaning, or nothing after a mistake.
    fn check_late_loop(
        &mut self,
        body: &Statement,
        condition: &Expression,
    ) -> Option<CheckedKind> {
        self.begin_loop();
        let body = self.check_statement(body);
        let target = self.end_target();
        self.combine_flow(target.continues);
        let condition = self.check_condition(condition);
        let (_, end) = self.follow_checked_condition(condition.as_ref());
        self.position.flow = end.combine(target.breaks);
        Some(CheckedKind::Loop(CheckedLoop {
            condition: Some(condition?),
            is_body_first: true,
            body: Box::new(body?),
            steps: vec![],
        }))
    }

    /// Check a declaration of local variables, and add their names.
    ///
    /// # Arguments
    /// * `variables` - The declaration.
    ///
    /// # Returns
    /// Those that need memory or a register, or nothing after a mistake.
    ///
    /// # Details
    /// The value comes first, so a variable is not known in its own value.
    fn check_variables(
        &mut self,
        variables: &Variables,
    ) -> Option<Vec<NewVariable>> {
        let mut checked = Some(Vec::new());
        let storage = variables.storage;
        let owner = if storage == Storage::Static {
            Owner::Variable
        } else {
            Owner::Local
        };
        let count = variables.variables.len();
        self.check_attributes(&variables.attributes, owner, count);
        for variable in &variables.variables {
            let known = self.resolve_variable_type(
                &variables.wanted,
                storage,
                variable.value.as_ref(),
            );
            self.verify_start_value(storage, variable, known.as_ref());
            let number = known.as_ref().filter(|k| is_constant_number(k));
            let mut value = None;
            let mut stored = None;
            if let Some(expression) = &variable.value {
                if let Some(known) = number {
                    value = self.calculate_for(expression, known);
                } else if storage == Storage::Static {
                    stored =
                        self.check_stored_value(expression, known.as_ref());
                } else if let Some(known) = &known {
                    stored = self.check_expression_for(expression, known);
                    self.follow_checked(stored.as_ref());
                } else {
                    self.check_lost_expression(expression);
                    self.follow_checked(None);
                }
            }
            let mut placement = None;
            if owner == Owner::Local {
                self.check_local_register(
                    &variables.attributes,
                    &variable.name,
                    known.as_ref(),
                );
            } else {
                let attributes = &variables.attributes;
                let found = self.place_static_variable(
                    variable,
                    attributes,
                    known.as_ref(),
                );
                placement = found.map(|found| self.name_placement(found));
            }
            let is_read_only = known.as_ref().is_some_and(|k| k.is_read_only());
            let word = if is_read_only {
                "const"
            } else if storage == Storage::Static {
                "static"
            } else {
                "variable"
            };
            let is_static = storage == Storage::Static
                || (is_read_only
                    && stored.as_ref().is_some_and(Typed::is_known));
            let is_known = value.is_some() || stored.is_some();
            if known.is_none() || (variable.value.is_some() && !is_known) {
                checked = None;
            } else if value.is_none()
                && let Some(checked) = &mut checked
            {
                checked.push(NewVariable {
                    local: self.position.scopes.count_all(),
                    is_static: storage == Storage::Static,
                    placement,
                    value: stored,
                });
            }
            self.add_local(Local {
                name: variable.name.clone(),
                place: variable.place,
                word,
                known,
                value,
                is_static,
                depth: 0,
            });
            if variable.value.is_some() {
                self.assign_local(&variable.name);
            }
        }
        checked
    }
}

/// List the registers that an `asm` block changes.
///
/// # Arguments
/// * `attributes` - Its attributes.
///
/// # Returns
/// The names behind `changes`. Nothing if it is not there.
pub(super) fn list_changes(attributes: &[Attribute]) -> Option<Vec<String>> {
    let changes = find_attribute(attributes, "changes")?;
    let names = changes.values.iter().filter_map(|value| match &value.kind {
        ExpressionKind::Name(name) => Some(name.clone()),
        _ => None,
    });
    Some(names.collect())
}
