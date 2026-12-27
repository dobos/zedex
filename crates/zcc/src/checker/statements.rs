//! Round 3 for functions and statements.
//!
//! This goes through the statements in the order of the source, and opens and
//! closes blocks on the way. What counts as a block, besides `{ }`:
//!
//! | Part | Its names end with |
//! |---|---|
//! | parameters | the function |
//! | what stands behind `if`, `else` or a loop | itself |
//! | `for (u8 i = 0; ...)`, `while (f(out u8 a))` | the loop |
//! | `if (f(out u8 a))` | the block around the `if`, as in C# |
//! | `else if (f(out u8 a))` | the whole chain |
//! | one `case` | itself |
//!
//! So `if (!read_key(out u8 key)) return;` can be followed by a use of `key`.

use super::Checker;
use super::names::SymbolKind;
use super::scopes::Local;
use super::values::is_constant_number;
use crate::tree::{
    Branch, Case, Direction, ForLoop, Function, Statement, StatementKind,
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
        self.source = symbol.source;
        self.is_in_function = true;
        self.scopes.begin();
        self.add_parameters(function);
        self.check_body(function.body.as_deref().unwrap_or_default());
        self.scopes.end();
        self.report_unknown_names();
        self.is_in_function = false;
        let scopes = std::mem::take(&mut self.scopes);
        self.locals.insert(index, scopes.into_locals());
    }

    /// Add the parameters of a function to its names.
    ///
    /// # Arguments
    /// * `function` - The function.
    fn add_parameters(&mut self, function: &Function) {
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
        self.scopes.begin();
        for statement in statements {
            self.check_statement(statement);
        }
        self.scopes.end();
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
            StatementKind::Action(value)
            | StatementKind::Return(Some(value))
            | StatementKind::Goto(Some(value)) => self.check_expression(value),
            StatementKind::If(branches, otherwise) => {
                self.check_branches(branches, otherwise.as_deref());
            }
            StatementKind::While(condition, body) => {
                self.scopes.begin();
                self.check_expression(condition);
                self.check_part(body);
                self.scopes.end();
            }
            StatementKind::DoWhile(body, condition) => {
                self.check_part(body);
                self.scopes.begin();
                self.check_expression(condition);
                self.scopes.end();
            }
            StatementKind::For(parts) => self.check_for(parts),
            StatementKind::Switch(value, cases) => {
                self.check_expression(value);
                for case in cases {
                    self.check_case(case);
                }
            }
            StatementKind::Return(None)
            | StatementKind::Goto(None)
            | StatementKind::Break
            | StatementKind::Continue
            | StatementKind::Assembly(..) => {}
        }
    }

    /// Check the statement behind `if`, `else` or a loop.
    ///
    /// # Arguments
    /// * `body` - The statement. Its names end with it, also without `{ }`.
    fn check_part(&mut self, body: &Statement) {
        if let StatementKind::Block(statements) = &body.kind {
            self.check_body(statements);
        } else {
            self.check_body(std::slice::from_ref(body));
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
        for (index, branch) in branches.iter().enumerate() {
            // From here on, everything is behind an else.
            if index == 1 {
                self.scopes.begin();
            }
            self.check_expression(&branch.condition);
            self.check_part(&branch.body);
        }
        if let Some(body) = otherwise {
            self.check_part(body);
        }
        if branches.len() > 1 {
            self.scopes.end();
        }
    }

    /// Check a `for` loop.
    ///
    /// # Arguments
    /// * `parts` - All its parts.
    fn check_for(&mut self, parts: &ForLoop) {
        self.scopes.begin();
        for statement in &parts.start {
            self.check_statement(statement);
        }
        if let Some(condition) = &parts.condition {
            self.check_expression(condition);
        }
        // They run behind the body, but do not know its variables.
        for step in &parts.steps {
            self.check_statement(step);
        }
        self.check_part(&parts.body);
        self.scopes.end();
    }

    /// Check one `case` of a `switch`.
    ///
    /// # Arguments
    /// * `case` - The case.
    fn check_case(&mut self, case: &Case) {
        for value in &case.values {
            self.check_expression(value);
        }
        self.check_body(&case.statements);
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
                } else {
                    self.check_expression(expression);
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
