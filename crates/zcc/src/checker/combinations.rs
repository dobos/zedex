//! Rules between attributes, and between them and the rest of a function.
//!
//! `attributes` looks at each attribute alone. What is left are questions
//! about a whole function:
//!
//! - A parameter has one place: register, stack or behind the call.
//! - `[atreturnaddress]` stands only at `extern` functions and never with
//!   `out`, because the bytes behind a call are a part of the program.
//! - A `naked` function has only `asm` blocks. The compiler adds nothing to
//!   it, so there is no place for variables.
//! - All parameters of a `naked` function have a `[register]`.
//! - A `naked inline` function takes the place of its calls. So it is nowhere
//!   itself, and the hardware cannot call it.
//! - `[destroys]` and `[restores]` stand only where `asm` or foreign code is.
//!   The compiler knows itself what its own code destroys.
//! - `[careful]` stands only at `extern` and `naked` functions. For all
//!   others, the compiler takes care itself.

use super::Checker;
use super::attributes::find_attribute;
use crate::messages::MessageKind;
use crate::target::REGISTER_EXAMPLES;
use crate::tree::{
    AssemblyText, Direction, Function, Parameter, Statement, StatementKind,
};

/// The attributes that say where a parameter travels.
const PLACES: [&str; 3] = ["register", "stack", "atreturnaddress"];

impl Checker<'_> {
    /// Check whether the attributes of a function fit together, except for
    /// those of its parameters.
    ///
    /// # Arguments
    /// * `function` - The function.
    pub(super) fn check_combinations(&mut self, function: &Function) {
        let attributes = &function.attributes;
        if let Some(careful) = find_attribute(attributes, "careful")
            && function.body.is_some()
            && !function.is_naked
        {
            let text = format!(
                "the compiler writes {} itself and takes care; this is only \
                 for extern and naked functions",
                function.name
            );
            let kind = MessageKind::MisplacedAttribute;
            self.report(careful.place, kind, text);
        }
        let Some(body) = &function.body else {
            return;
        };
        if function.is_inserted() {
            let places = ["at", "section", "interrupt"];
            let mut found = attributes
                .iter()
                .filter(|attribute| places.contains(&attribute.name.as_str()));
            if let Some(found) = found.next() {
                let text = format!(
                    "{} is naked inline, so its assembly stands where it is \
                     called, and it has no address of its own for {}",
                    function.name, found.name
                );
                let kind = MessageKind::MisplacedAttribute;
                self.report(found.place, kind, text);
            }
        }
        if function.is_naked {
            self.check_naked_body(function, body);
        } else if let Some(promise) = find_attribute(attributes, "destroys")
            .or_else(|| find_attribute(attributes, "restores"))
            && !has_assembly(body, &|_| true)
        {
            let text = format!(
                "the compiler knows itself what {} destroys; this is only for \
                 extern and naked functions, and for those with asm",
                function.name
            );
            let kind = MessageKind::MisplacedAttribute;
            self.report(promise.place, kind, text);
        }
    }

    /// Check where a parameter travels. Only the first mistake is reported.
    ///
    /// # Arguments
    /// * `function` - The function.
    /// * `parameter` - Its parameter.
    pub(super) fn check_parameter_place(
        &mut self,
        function: &Function,
        parameter: &Parameter,
    ) {
        let name = &parameter.name;
        let mut places = parameter
            .attributes
            .iter()
            .filter(|attribute| PLACES.contains(&attribute.name.as_str()));
        let first = places.next();
        if let Some(first) = first
            && let Some(second) = places.find(|other| other.name != first.name)
        {
            let text = format!(
                "{name} has two places, {} and {}; it can only be in one",
                first.name, second.name
            );
            self.report(second.place, MessageKind::WrongAttribute, text);
            return;
        }
        match first {
            Some(first) if first.name == "atreturnaddress" => {
                if function.body.is_some() {
                    let text = "atreturnaddress is only possible for extern \
                                functions, others cannot read what is behind \
                                their call";
                    let kind = MessageKind::MisplacedAttribute;
                    self.report(first.place, kind, text.to_string());
                } else if parameter.direction == Direction::Out {
                    let text = format!(
                        "{name} is a result, but what is behind a call is a \
                         part of the program and does not change"
                    );
                    let kind = MessageKind::WrongAttribute;
                    self.report(first.place, kind, text);
                }
            }
            Some(first) if first.name == "register" => {}
            _ if function.is_naked => {
                let text = format!(
                    "{} is naked, so {name} needs a register, as in {}",
                    function.name, REGISTER_EXAMPLES.register
                );
                self.report(parameter.place, MessageKind::WrongNaked, text);
            }
            _ => {}
        }
    }

    /// Check that a naked function has only `asm` blocks. Only the first
    /// mistake is reported.
    ///
    /// # Arguments
    /// * `function` - The function.
    /// * `body` - Its statements.
    fn check_naked_body(&mut self, function: &Function, body: &[Statement]) {
        let mut others = body.iter().filter(|statement| {
            !matches!(statement.kind, StatementKind::Assembly(..))
        });
        if let Some(other) = others.next() {
            let text = format!(
                "{} is naked, so only asm blocks are possible in it",
                function.name
            );
            self.report(other.place, MessageKind::WrongNaked, text);
        }
    }
}

/// Check whether there is a certain `asm` block in statements, at any depth.
///
/// # Arguments
/// * `statements` - The statements.
/// * `is_wanted` - Says whether it is this one.
///
/// # Returns
/// True if there is one.
pub(super) fn has_assembly(
    statements: &[Statement],
    is_wanted: &dyn Fn(&AssemblyText) -> bool,
) -> bool {
    statements.iter().any(|statement| match &statement.kind {
        StatementKind::Assembly(_, text) => is_wanted(text),
        StatementKind::Block(statements) => has_assembly(statements, is_wanted),
        StatementKind::If(branches, otherwise) => {
            let mut bodies = branches.iter().map(|branch| &branch.body);
            bodies
                .any(|body| has_assembly(std::slice::from_ref(body), is_wanted))
                || otherwise.as_ref().is_some_and(|body| {
                    has_assembly(std::slice::from_ref(body), is_wanted)
                })
        }
        StatementKind::While(_, body) | StatementKind::DoWhile(body, _) => {
            has_assembly(std::slice::from_ref(body), is_wanted)
        }
        StatementKind::For(parts) => {
            has_assembly(std::slice::from_ref(&parts.body), is_wanted)
        }
        StatementKind::Switch(_, cases) => cases
            .iter()
            .any(|case| has_assembly(&case.statements, is_wanted)),
        StatementKind::Variables(_)
        | StatementKind::Action(_)
        | StatementKind::Return(_)
        | StatementKind::Break
        | StatementKind::Continue
        | StatementKind::Goto(_) => false,
    })
}

#[cfg(test)]
#[path = "../../tests/unit/checker/test_combinations.rs"]
mod tests;
