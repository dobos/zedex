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

use super::attributes::Owner;
use super::names::SymbolKind;
use super::scopes::Local;
use super::types::KnownKind;
use super::values::is_constant_number;
use super::{Checker, Position};
use crate::messages::{MessageKind, Place};
use crate::tree::{
    Branch, Direction, Expression, ForLoop, Function, Statement, StatementKind,
    Storage, Variables,
};

impl Checker<'_> {
    /// Check a function with everything in it.
    ///
    /// # Arguments
    /// * `index` - Its symbol. If it is no function, nothing happens.
    pub(super) fn check_function(&mut self, index: usize) {
        let symbol = self.symbols[index];
        let SymbolKind::Function(function) = symbol.kind else {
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
        self.check_body(function.body.as_deref().unwrap_or_default());
        if function.body.is_some() {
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
    fn check_body(&mut self, statements: &[Statement]) {
        self.position.scopes.begin();
        for statement in statements {
            self.check_statement(statement);
        }
        self.position.scopes.end();
    }

    /// Check one statement.
    ///
    /// # Arguments
    /// * `statement` - The statement.
    pub(super) fn check_statement(&mut self, statement: &Statement) {
        // For a block, the first statement in it is the better place.
        if !matches!(statement.kind, StatementKind::Block(_)) {
            self.verify_reached(statement.place);
        }
        match &statement.kind {
            StatementKind::Block(statements) => self.check_body(statements),
            StatementKind::Variables(variables) => {
                self.check_variables(variables);
            }
            StatementKind::Action(value) => {
                let typed = self.check_expression(value);
                self.follow_checked(typed.as_ref());
            }
            StatementKind::Return(value) => {
                self.check_return(value.as_ref(), statement.place);
            }
            StatementKind::If(branches, otherwise) => {
                self.check_branches(branches, otherwise.as_deref());
            }
            StatementKind::While(condition, body) => {
                self.check_loop(Some(condition), body, &[]);
            }
            StatementKind::DoWhile(body, condition) => {
                self.begin_loop();
                self.check_statement(body);
                let target = self.end_target();
                self.combine_flow(target.continues);
                let condition = self.check_condition(condition);
                let (_, end) =
                    self.follow_checked_condition(condition.as_ref());
                self.position.flow = end.combine(target.breaks);
            }
            StatementKind::For(parts) => self.check_for(parts),
            StatementKind::Switch(value, cases) => {
                self.check_switch(value, cases, statement.place);
            }
            StatementKind::Goto(value) => {
                self.check_goto(value.as_ref(), statement.place);
            }
            StatementKind::Break => self.check_jump(true, statement.place),
            StatementKind::Continue => self.check_jump(false, statement.place),
            StatementKind::Assembly(attributes, _) => {
                self.check_attributes(attributes, Owner::Assembly, 1);
                self.check_changes(attributes);
                self.follow_assembly();
            }
        }
    }

    /// Check a `return`.
    ///
    /// # Arguments
    /// * `value` - The value behind it, if there is one.
    /// * `place` - Where it is.
    fn check_return(&mut self, value: Option<&Expression>, place: Place) {
        if self.is_without_end() {
            let text = "this function is noreturn, so it has no return";
            self.report(place, MessageKind::WrongJump, text.to_string());
        }
        self.check_result(value, place);
        self.verify_results(Some(place));
        self.leave_flow();
    }

    /// Check the value of a `return`.
    ///
    /// # Arguments
    /// * `value` - The value, if there is one.
    /// * `place` - Where the `return` is.
    fn check_result(&mut self, value: Option<&Expression>, place: Place) {
        let result = self.position.result.clone();
        let is_void = result.as_ref().map(|r| r.kind == KnownKind::Void);
        let text = match (value, is_void) {
            (Some(value), Some(false)) => {
                // The result is known here.
                if let Some(result) = &result {
                    let typed = self.check_expression_for(value, result);
                    self.follow_checked(typed.as_ref());
                }
                return;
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
    }

    /// Check a chain of `if` and `else if`.
    ///
    /// # Arguments
    /// * `branches` - The branches.
    /// * `otherwise` - What stands behind the last `else`.
    fn check_branches(
        &mut self,
        branches: &[Branch],
        otherwise: Option<&Statement>,
    ) {
        let mut end = self.get_closed_flow();
        for branch in branches {
            let condition = self.check_condition(&branch.condition);
            let (yes, no) = self.follow_checked_condition(condition.as_ref());
            self.position.flow = yes;
            self.check_statement(&branch.body);
            end = end.combine(self.exchange_flow(no));
        }
        if let Some(body) = otherwise {
            self.check_statement(body);
        }
        self.combine_flow(end);
    }

    /// Check a `for` loop.
    ///
    /// # Arguments
    /// * `parts` - All its parts.
    fn check_for(&mut self, parts: &ForLoop) {
        self.position.scopes.begin();
        for statement in &parts.start {
            self.check_statement(statement);
        }
        let condition = parts.condition.as_ref();
        self.check_loop(condition, &parts.body, &parts.steps);
        self.position.scopes.end();
    }

    /// Check a loop with its condition in front.
    ///
    /// # Arguments
    /// * `condition` - The condition. Without one, it is always true.
    /// * `body` - What is repeated.
    /// * `steps` - What runs behind the body. It does not know its variables.
    fn check_loop(
        &mut self,
        condition: Option<&Expression>,
        body: &Statement,
        steps: &[Statement],
    ) {
        let end = match condition {
            Some(condition) => {
                let condition = self.check_condition(condition);
                let (yes, no) =
                    self.follow_checked_condition(condition.as_ref());
                self.position.flow = yes;
                no
            }
            None => self.get_closed_flow(),
        };
        self.begin_loop();
        self.check_statement(body);
        let target = self.end_target();
        self.combine_flow(target.continues);
        for step in steps {
            self.check_statement(step);
        }
        self.position.flow = end.combine(target.breaks);
    }

    /// Check a declaration of local variables, and add their names.
    ///
    /// # Arguments
    /// * `variables` - The declaration.
    ///
    /// # Details
    /// The value comes first, so a variable is not known in its own value.
    fn check_variables(&mut self, variables: &Variables) {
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
            if let Some(expression) = &variable.value {
                if let Some(known) = number {
                    value = self.calculate_for(expression, known);
                } else if storage == Storage::Static {
                    self.check_stored_value(expression, known.as_ref());
                } else if let Some(known) = &known {
                    let typed = self.check_expression_for(expression, known);
                    self.follow_checked(typed.as_ref());
                } else {
                    self.check_lost_expression(expression);
                    self.follow_checked(None);
                }
            }
            if owner == Owner::Local {
                self.check_local_register(
                    &variables.attributes,
                    &variable.name,
                    known.as_ref(),
                );
            } else {
                let attributes = &variables.attributes;
                self.place_static_variable(
                    variable,
                    attributes,
                    known.as_ref(),
                );
            }
            let is_read_only = known.as_ref().is_some_and(|k| k.is_read_only());
            let word = if is_read_only {
                "const"
            } else if storage == Storage::Static {
                "static"
            } else {
                "variable"
            };
            self.add_local(Local {
                name: variable.name.clone(),
                place: variable.place,
                word,
                known,
                value,
                depth: 0,
            });
            if variable.value.is_some() {
                self.assign_local(&variable.name);
            }
        }
    }
}
