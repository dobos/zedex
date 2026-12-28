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

use super::names::SymbolKind;
use super::scopes::Local;
use super::types::KnownKind;
use super::values::is_constant_number;
use super::{Checker, Position};
use crate::messages::{MessageKind, Place};
use crate::tree::{
    Branch, Case, Direction, Expression, ForLoop, Function, Statement,
    StatementKind, Storage, Variables,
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
    fn check_statement(&mut self, statement: &Statement) {
        match &statement.kind {
            StatementKind::Block(statements) => self.check_body(statements),
            StatementKind::Variables(variables) => {
                self.check_variables(variables);
            }
            StatementKind::Action(value) | StatementKind::Goto(Some(value)) => {
                self.check_expression(value);
            }
            StatementKind::Return(value) => {
                self.check_return(value.as_ref(), statement.place);
            }
            StatementKind::If(branches, otherwise) => {
                self.check_branches(branches, otherwise.as_deref());
            }
            StatementKind::While(condition, body) => {
                self.check_condition(condition);
                self.check_statement(body);
            }
            StatementKind::DoWhile(body, condition) => {
                self.check_statement(body);
                self.check_condition(condition);
            }
            StatementKind::For(parts) => self.check_for(parts),
            StatementKind::Switch(value, cases) => {
                self.check_expression(value);
                self.check_cases(cases);
            }
            StatementKind::Goto(None)
            | StatementKind::Break
            | StatementKind::Continue
            | StatementKind::Assembly(..) => {}
        }
    }

    /// Check a `return`.
    ///
    /// # Arguments
    /// * `value` - The value behind it, if there is one.
    /// * `place` - Where it is.
    fn check_return(&mut self, value: Option<&Expression>, place: Place) {
        let result = self.position.result.clone();
        let is_void = result.as_ref().map(|r| r.kind == KnownKind::Void);
        let text = match (value, is_void) {
            (Some(value), Some(false)) => {
                // The result is known here.
                if let Some(result) = &result {
                    self.check_expression_for(value, result);
                }
                return;
            }
            (Some(value), _) => {
                self.check_lost_expression(value);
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
        for branch in branches {
            self.check_condition(&branch.condition);
            self.check_statement(&branch.body);
        }
        if let Some(body) = otherwise {
            self.check_statement(body);
        }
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
        if let Some(condition) = &parts.condition {
            self.check_condition(condition);
        }
        // They run behind the body, but do not know its variables.
        for step in &parts.steps {
            self.check_statement(step);
        }
        self.check_statement(&parts.body);
        self.position.scopes.end();
    }

    /// Check all cases of a `switch`.
    ///
    /// # Arguments
    /// * `cases` - The cases. A name is known from its declaration to the last
    ///   one of them.
    fn check_cases(&mut self, cases: &[Case]) {
        self.position.scopes.begin();
        for case in cases {
            for value in &case.values {
                self.check_expression(value);
            }
            for statement in &case.statements {
                self.check_statement(statement);
            }
        }
        self.position.scopes.end();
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
                    self.check_expression_for(expression, known);
                } else {
                    self.check_lost_expression(expression);
                }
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
        }
    }
}
