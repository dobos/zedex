//! What the debugger has to know about the variables of the source.
//!
//! The steps only have numbers and addresses. To show `ball.x`, the debugger
//! needs the type of `ball`, where it is, and in which lines it is known.
//!
//! Each type gets a number, and names others by theirs. So a struct can have
//! a pointer to itself:
//!
//! ```text
//! struct Node { u8 value; Node* next; }
//!
//! 0  struct Node: value at 0 with type 1, next at 1 with type 2
//! 1  u8
//! 2  pointer to type 0
//! ```
//!
//! A variable is known from the statement behind its declaration to the end
//! of its block. At the declaration itself, it has no value yet. For
//! `for (u8 i = 0; ...)`, that is the whole loop except for `u8 i = 0`.
//!
//! For a parameter `str line`, the caller also gives the size. The debugger
//! gets it as a variable `line.size`, which no source can have.

use super::addresses::MemoryUse;
use super::name_local;
use crate::checker::Checker;
use crate::checker::checked::{
    CheckedFunction, CheckedKind, CheckedStatement, CheckedVariable,
};
use crate::checker::types::KnownKind;
use crate::intermediate::{
    Function, Home, Scope, SourceField, SourceType, SourceVariable,
};
use crate::messages::Place;

/// A describer collects the types of all variables.
pub(super) struct Describer<'a> {
    checker: &'a Checker<'a>,
    /// The types that have a number, by their place on the list.
    known: Vec<KnownKind>,
    /// What the debugger gets for each of them.
    pub types: Vec<SourceType>,
}

impl<'a> Describer<'a> {
    /// Build a describer without any types.
    ///
    /// # Arguments
    /// * `checker` - The checked program.
    ///
    /// # Returns
    /// The describer.
    pub fn new(checker: &'a Checker<'a>) -> Self {
        Self {
            checker,
            known: vec![],
            types: vec![],
        }
    }

    /// Describe a variable outside of functions.
    ///
    /// # Arguments
    /// * `variable` - The variable.
    ///
    /// # Returns
    /// What the debugger has to know. All functions know it.
    pub fn describe_global(
        &mut self,
        variable: &CheckedVariable,
    ) -> SourceVariable {
        SourceVariable {
            name: variable.name.to_string(),
            kind: self.find_type(&variable.known.kind),
            home: Home::Data(variable.name.to_string()),
            scope: None,
        }
    }

    /// Describe the parameters and variables of a function.
    ///
    /// # Arguments
    /// * `source` - The function.
    /// * `memory` - Which of its locals are in memory.
    /// * `function` - Its steps.
    ///
    /// # Returns
    /// Those that the steps use, in the order of the source.
    pub fn describe_locals(
        &mut self,
        source: &CheckedFunction,
        memory: &MemoryUse,
        function: &Function,
    ) -> Vec<SourceVariable> {
        let mut scopes = vec![None; source.locals.len()];
        find_scopes(source.statements, &mut scopes);
        let mut found = Vec::new();
        for (local, scope) in scopes.into_iter().enumerate() {
            let Some(known) = &source.locals[local].known else {
                continue;
            };
            let is_parameter = local < source.parameters;
            // Without a statement behind it, nobody can look at it.
            if !is_parameter && scope.is_none() {
                continue;
            }
            let name = name_local(source.locals, local);
            let mut items = function.items.iter();
            let item = items.position(|i| i.is_local && i.name == name);
            let mut variables = function.variables.iter();
            let variable =
                variables.position(|v| !v.is_temporary && v.name == name);
            let has_address = is_parameter
                && (known.kind.is_array()
                    || source.locals[local].word == "in"
                        && matches!(known.kind, KnownKind::Structure(_)));
            let home = match (memory.statics.get(&local), item, variable) {
                (Some(name), ..) => Home::Data(name.clone()),
                // A parameter whose address is taken was copied there.
                (_, Some(item), _) => Home::Item(item),
                (.., Some(variable)) if has_address => Home::Address(variable),
                (.., Some(variable)) => Home::Variable(variable),
                _ => continue,
            };
            found.push(SourceVariable {
                name: source.locals[local].name.clone(),
                kind: self.find_type(&known.kind),
                home,
                scope,
            });
            // The size of a parameter `str` is a further parameter.
            let size = format!("{name}.size");
            let mut variables = function.variables.iter();
            if known.kind == KnownKind::String(None)
                && let Some(variable) = variables.position(|v| v.name == size)
            {
                found.push(SourceVariable {
                    name: format!("{}.size", source.locals[local].name),
                    kind: self.find_type(&KnownKind::U8),
                    home: Home::Variable(variable),
                    scope,
                });
            }
        }
        found
    }

    /// Find the number of a type, or give it one.
    ///
    /// # Arguments
    /// * `kind` - The type.
    ///
    /// # Returns
    /// The number, counted from 0.
    fn find_type(&mut self, kind: &KnownKind) -> usize {
        if let Some(number) = self.known.iter().position(|k| k == kind) {
            return number;
        }
        // It has its number before its parts are known, so they can use it.
        let number = self.known.len();
        self.known.push(kind.clone());
        self.types.push(SourceType::Plain("void"));
        self.types[number] = match kind {
            KnownKind::Void | KnownKind::Fraction => SourceType::Plain("void"),
            KnownKind::Bool => SourceType::Plain("bool"),
            KnownKind::Char => SourceType::Plain("char"),
            KnownKind::U8 => SourceType::Plain("u8"),
            KnownKind::I8 => SourceType::Plain("i8"),
            KnownKind::U16 => SourceType::Plain("u16"),
            KnownKind::I16 => SourceType::Plain("i16"),
            KnownKind::Function(_) => SourceType::Plain("function"),
            KnownKind::Pointer(target) => {
                SourceType::Pointer(self.find_type(&target.kind))
            }
            KnownKind::StringAddress => {
                SourceType::StringAddress(self.find_type(&KnownKind::Char))
            }
            KnownKind::String(size) => SourceType::String(
                self.find_type(&KnownKind::Char),
                size.unwrap_or(0),
            ),
            KnownKind::Array(element, count) => SourceType::Array(
                self.find_type(&element.kind),
                count.unwrap_or(0),
            ),
            KnownKind::Structure(name) => {
                let mut fields = Vec::new();
                let names = self.checker.list_field_names(kind);
                let kinds = self.checker.list_fields(kind);
                for (field, kind_of_field) in names.into_iter().zip(kinds) {
                    fields.push(SourceField {
                        offset: self.checker.get_offset(kind, &field),
                        kind: self.find_type(&kind_of_field),
                        name: field,
                    });
                }
                let size = self.checker.get_size(kind);
                SourceType::Structure(name.clone(), size, fields)
            }
        };
        number
    }
}

/// Find where the variables of a block are known.
///
/// # Arguments
/// * `statements` - The statements of the block.
/// * `scopes` - The answers, by the place among the locals of the function.
fn find_scopes(statements: &[CheckedStatement], scopes: &mut [Option<Scope>]) {
    let get_position = |place: &Place| (place.line, place.column);
    for (index, statement) in statements.iter().enumerate() {
        if let CheckedKind::Variables(variables) = &statement.kind {
            let mut places = Vec::new();
            collect_places(&statements[index + 1..], &mut places);
            let first = places.iter().copied().min_by_key(get_position);
            let last = places.iter().copied().max_by_key(get_position);
            let scope = first.zip(last).map(|(first, last)| Scope {
                first,
                last,
                declaration: statement.place,
            });
            for variable in variables {
                scopes[variable.local] = scope;
            }
        }
        for part in list_bodies(statement) {
            find_scopes(part, scopes);
        }
    }
}

/// Collect where statements are, with all that are inside of them.
///
/// # Arguments
/// * `statements` - The statements.
/// * `places` - The places are added here.
fn collect_places(statements: &[CheckedStatement], places: &mut Vec<Place>) {
    for statement in statements {
        places.push(statement.place);
        for part in list_bodies(statement) {
            collect_places(part, places);
        }
    }
}

/// List the statements inside of a statement.
///
/// # Arguments
/// * `statement` - The statement.
///
/// # Returns
/// Those that belong together, such as each case of a `switch`.
fn list_bodies(statement: &CheckedStatement) -> Vec<&[CheckedStatement]> {
    use std::slice::from_ref;
    match &statement.kind {
        CheckedKind::Block(statements) => vec![statements],
        CheckedKind::If(branches, otherwise) => {
            let bodies = branches.iter().map(|branch| from_ref(&branch.body));
            bodies.chain(otherwise.as_deref().map(from_ref)).collect()
        }
        CheckedKind::Loop(parts) => vec![from_ref(&*parts.body), &parts.steps],
        CheckedKind::Switch(_, cases) => {
            cases.iter().map(|case| &*case.statements).collect()
        }
        _ => vec![],
    }
}

#[cfg(test)]
#[path = "../../tests/unit/lowering/test_variables.rs"]
mod tests;
