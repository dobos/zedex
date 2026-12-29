//! Structs as results of functions that the compiler does not write.
//!
//! A function writes a struct as its result to an address from the caller. In
//! `a = turn(a)`, this is also the address of the argument. So the function
//! has to read all that it needs before it writes. In our own functions, the
//! compiler takes care of it at each `return`. For `extern` and `[naked]`
//! ones, it expects the same (D228), and here is the warning for it.
//!
//! The warning only comes where it can go wrong, which means that an argument
//! can be at the *same place* as the result. Each of them has a variable or an
//! address where it begins, and a way from there to a part of it:
//!
//! | Result | Argument | The same place? |
//! |---|---|---|
//! | `a` | `a` | yes |
//! | `t.one` | `t.two`, or `t.one.x` | no, the ways part; yes |
//! | `l[1]` | `l[2]`, or `l[i]` | no; perhaps |
//! | `a` | `*p` | perhaps, if `a` has an address that somebody took |
//! | `return` | `p` with `in` | perhaps, both come from the caller |
//! | own variable | `p` with `in`, or a text | no, the caller cannot know it |
//!
//! Two addresses can only meet if one type contains the other. What travels as
//! a copy is never there. This is less than what is known as alias analysis:
//! nothing is followed through the program.
//!
//! **Texts** are different. In `line = describe(line)`, no function can read
//! all before it writes, because it would need a second buffer for that. So the
//! caller has it: the text goes to a hidden place first and is copied. The same
//! search says where this is needed, for all functions, and the warning says
//! that it costs memory (D262). Two parameters are taken for different texts.

use std::collections::BTreeSet;

use super::Checker;
use super::checked::{CheckedKind, CheckedStatement};
use super::functions::KnownParameter;
use super::scopes::Local;
use super::texts::get_text_call;
use super::typed::{CallForm, Typed, TypedKind};
use super::types::KnownKind;
use crate::messages::{MessageKind, Place, Problem, find_level};
use crate::tree::{Direction, Level, UnaryOperation};

/// An origin is where the way to something in memory begins.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Origin<'a> {
    /// A variable outside of functions.
    Global(&'a str),
    /// A local, by its place among them.
    Local(usize),
    /// Some address.
    Address,
}

/// A turn is one step on the way to a part of something.
#[derive(PartialEq, Eq)]
enum Turn<'a> {
    Field(&'a str),
    /// An element, with its number if it is a constant.
    Element(Option<i64>),
}

/// A spot is a part of the memory.
struct Spot<'a> {
    origin: Origin<'a>,
    turns: Vec<Turn<'a>>,
    /// The type of what is there.
    kind: &'a KnownKind,
}

impl Spot<'_> {
    /// Find whether two parts of the same variable have bytes in common.
    ///
    /// # Arguments
    /// * `other` - The second one.
    ///
    /// # Returns
    /// True or false if this is known, nothing if it depends on an index.
    fn find_common_bytes(&self, other: &Self) -> Option<bool> {
        let mut is_known = true;
        for pair in self.turns.iter().zip(&other.turns) {
            match pair {
                (Turn::Element(None), _) | (_, Turn::Element(None)) => {
                    is_known = false;
                }
                (first, second) if first != second => return Some(false),
                _ => {}
            }
        }
        is_known.then_some(true)
    }
}

/// The findings are what is reported about the calls of one function.
#[derive(Default)]
struct Findings {
    /// Results that are a struct: the place of the call, what a pragma says at
    /// the called function, and the warning.
    structures: Vec<(Place, Level, String)>,
    /// Texts that need a hidden place: the place of the call, and the warning.
    texts: Vec<(Place, String)>,
}

/// A finder looks for results in one function.
struct Finder<'a> {
    checker: &'a Checker<'a>,
    locals: &'a [Local],
    /// How many of the locals are parameters.
    parameters: usize,
    /// Those that keep their place and value when the function has ended.
    statics: BTreeSet<usize>,
    /// Those whose address was taken somewhere in the function.
    located: BTreeSet<usize>,
    /// What was found: where it is, which function it is about, and the text.
    found: Vec<(Place, &'a str, String)>,
    /// The calls whose text needs a hidden place, with the warning.
    copies: Vec<(Place, String)>,
}

impl Checker<'_> {
    /// Check all calls whose result is a struct or a text.
    pub(super) fn check_results(&mut self) {
        for index in 0..self.symbols.len() {
            let found = self.find_results(index);
            let source = self.symbols[index].source;
            for (place, text) in found.texts {
                self.hidden_places
                    .insert((source, place.line, place.column));
                let kind = MessageKind::HiddenCopy;
                self.problems[source].push(Problem::new(place, kind, text));
            }
            for (place, level, text) in found.structures {
                let kind = MessageKind::SharedResult;
                let mut problem = Problem::new(place, kind, text);
                problem.is_raised = level == Level::Error;
                if !self.problems[source].contains(&problem) {
                    self.problems[source].push(problem);
                }
            }
        }
    }

    /// Find the results in a function that can be at the place of an argument.
    ///
    /// # Arguments
    /// * `index` - Its symbol.
    ///
    /// # Returns
    /// The results with their warnings. Those that a pragma switches off at the
    /// called function are not in it.
    fn find_results(&self, index: usize) -> Findings {
        let (Some(statements), Some(locals)) =
            (self.statements.get(&index), self.locals.get(&index))
        else {
            return Findings::default();
        };
        let name = self.symbols[index].name;
        let mut finder = Finder {
            checker: self,
            locals,
            parameters: self.list_parameters(name).len(),
            statics: BTreeSet::new(),
            located: BTreeSet::new(),
            found: vec![],
            copies: vec![],
        };
        finder.add_locals(statements);
        finder.add_statements(statements);
        let found = finder.found.into_iter();
        let found = found.filter_map(|(place, function, text)| {
            // Who wrote the function knows what it does, so the pragma counts
            // where the function is declared.
            let (_, symbol) = self.find_symbol(function)?;
            let levels = &self.program.sources[symbol.source].file.levels;
            let level =
                find_level(levels, MessageKind::SharedResult, symbol.place);
            (level != Level::Off).then_some((place, level, text))
        });
        Findings {
            structures: found.collect(),
            texts: finder.copies,
        }
    }

    /// Check whether the text of a call goes to a hidden place first.
    ///
    /// # Arguments
    /// * `source` - The file.
    /// * `place` - Where the call is.
    ///
    /// # Returns
    /// True if the function could read what it has just written.
    pub(crate) fn is_place_hidden(&self, source: usize, place: Place) -> bool {
        self.hidden_places
            .contains(&(source, place.line, place.column))
    }
}

impl<'a> Finder<'a> {
    /// Add the locals that are static, or whose address is taken.
    ///
    /// # Arguments
    /// * `statements` - The statements of the function.
    fn add_locals(
        &mut self,
        statements: impl IntoIterator<Item = &'a CheckedStatement>,
    ) {
        for statement in statements {
            if let CheckedKind::Variables(variables) = &statement.kind {
                let statics = variables.iter().filter(|new| new.is_static);
                self.statics.extend(statics.map(|new| new.local));
            }
            let (statements, values) = statement.kind.list_parts();
            self.add_locals(statements);
            for value in values {
                self.add_located(value);
            }
        }
    }

    /// Add the locals whose address an expression takes.
    ///
    /// # Arguments
    /// * `value` - The expression.
    fn add_located(&mut self, value: &'a Typed) {
        let is_address = match &value.kind {
            TypedKind::Unary(UnaryOperation::Locate, _) => true,
            TypedKind::Convert(inner) => inner.known.kind.is_array(),
            _ => false,
        };
        if is_address
            && let Some(spot) = self.find_target(value)
            && let Origin::Local(local) = spot.origin
        {
            self.located.insert(local);
        }
        for part in value.list_parts() {
            self.add_located(part);
        }
    }

    /// Look at statements.
    ///
    /// # Arguments
    /// * `statements` - The statements.
    fn add_statements(
        &mut self,
        statements: impl IntoIterator<Item = &'a CheckedStatement>,
    ) {
        for statement in statements {
            if let CheckedKind::Return(Some(value)) = &statement.kind {
                self.verify_call(value, None);
            }
            let (statements, values) = statement.kind.list_parts();
            self.add_statements(statements);
            for value in values {
                self.add_value(value);
            }
        }
    }

    /// Look at an expression.
    ///
    /// # Arguments
    /// * `value` - The expression.
    fn add_value(&mut self, value: &'a Typed) {
        if let TypedKind::Assign(None, changed, new) = &value.kind {
            self.verify_call(new, self.find_spot(changed));
            if let Some(call) = get_text_call(new)
                && let Some(target) = self.find_spot(changed)
            {
                let size = self.checker.get_size(&changed.known.kind);
                self.verify_text_call(call, &target, size);
            }
        }
        for part in value.list_parts() {
            self.add_value(part);
        }
    }

    /// Verify that a call does not write its result over an argument.
    ///
    /// # Arguments
    /// * `value` - The call. Everything else is no problem.
    /// * `target` - Where its result goes, or nothing for a `return`.
    fn verify_call(&mut self, value: &'a Typed, target: Option<Spot<'a>>) {
        let checker = self.checker;
        let (TypedKind::Call(name, values, form), KnownKind::Structure(_)) =
            (&value.kind, &value.known.kind)
        else {
            return;
        };
        // Behind a function pointer can be anything, so the result goes to
        // another place first.
        let is_pointer = matches!(form, CallForm::Pointer(_));
        if is_pointer || !checker.is_foreign(name) || checker.is_careful(name) {
            return;
        }
        let parameters = checker.list_parameters(name);
        let pairs = || parameters.iter().zip(values);
        // Then the result goes to another place first anyway.
        if pairs()
            .any(|(p, v)| p.direction == Direction::Out && self.is_stored(v))
        {
            return;
        }
        for (parameter, argument) in pairs() {
            let Some(argument) = self.find_argument(parameter, argument) else {
                continue;
            };
            let verb = match &target {
                Some(target)
                    if target.origin == argument.origin
                        && target.origin != Origin::Address =>
                {
                    match target.find_common_bytes(&argument) {
                        Some(true) => "writes",
                        Some(false) => continue,
                        None => "can write",
                    }
                }
                _ if self.can_meet(target.as_ref(), &argument, value) => {
                    "can write"
                }
                _ => continue,
            };
            let text = format!(
                "{name} {verb} its result to the place of its argument {}; \
                 this goes wrong if it writes before it has read all, and \
                 [careful] at {name} prevents it",
                parameter.name
            );
            self.found.push((value.place, name, text));
            return;
        }
    }

    /// Find out whether a call can read the text that it writes.
    ///
    /// # Arguments
    /// * `call` - The call.
    /// * `target` - Where its text goes.
    /// * `size` - How many bytes are there, or 0 if it is not known.
    fn verify_text_call(
        &mut self,
        call: &'a Typed,
        target: &Spot<'a>,
        size: i64,
    ) {
        let TypedKind::Call(name, values, _) = &call.kind else {
            return;
        };
        let parameters = self.checker.list_parameters(name);
        for (parameter, value) in parameters.iter().zip(values) {
            let is_character =
                !parameter.is_buffer() && parameter.direction == Direction::Out;
            let argument = if parameter.is_buffer() || is_character {
                // A character of the text is stored behind the call, but the
                // text comes last.
                self.find_spot(value)
            } else {
                self.find_argument(parameter, value)
            };
            let Some(argument) = argument else {
                continue;
            };
            let is_same = target.origin == argument.origin
                && target.origin != Origin::Address;
            let can_meet = if is_same {
                target.find_common_bytes(&argument) != Some(false)
            } else {
                // The caller has to know whether two of its texts are one.
                !(self.is_address(target) && self.is_received(&argument))
                    && self.can_meet(Some(target), &argument, call)
            };
            if can_meet {
                let parameter = &parameter.name;
                let reason = if is_character {
                    format!("{parameter} can be a part of the text")
                } else {
                    format!(
                        "{name} can read its argument {parameter} while it \
                         writes its result to the same place"
                    )
                };
                let place = match size {
                    0 => "a hidden place".to_string(),
                    _ => format!("a hidden place of {size} bytes"),
                };
                let text = format!(
                    "{reason}, so the text goes to {place} first and is copied"
                );
                self.copies.push((call.place, text));
                return;
            }
        }
    }

    /// Check whether a further result of a call is stored in memory.
    ///
    /// # Arguments
    /// * `value` - What stands behind `out`.
    ///
    /// # Returns
    /// False for a variable that can be in a register, and for `out` alone.
    fn is_stored(&self, value: &Typed) -> bool {
        match value.kind {
            TypedKind::IgnoredResult => false,
            TypedKind::Name(_, Some(local)) => {
                self.statics.contains(&local) || self.located.contains(&local)
            }
            _ => true,
        }
    }

    /// Check whether a result can be at the place of an argument, if they are
    /// not in the same variable.
    ///
    /// # Arguments
    /// * `target` - Where the result goes, or nothing for a `return`.
    /// * `argument` - Where the argument is.
    /// * `value` - The call.
    ///
    /// # Returns
    /// False if this is impossible.
    fn can_meet(
        &self,
        target: Option<&Spot>,
        argument: &Spot,
        value: &Typed,
    ) -> bool {
        let is_possible = match target {
            // The caller does not know the variables of this function.
            None => match argument.origin {
                Origin::Local(local) => {
                    self.is_address(argument) || self.statics.contains(&local)
                }
                Origin::Global(_) | Origin::Address => true,
            },
            Some(target) => {
                match (self.is_address(target), self.is_address(argument)) {
                    (false, false) => false,
                    (true, true) => true,
                    // It was there before this variable.
                    (true, false) if self.is_received(target) => {
                        self.is_kept(argument)
                    }
                    (false, true) if self.is_received(argument) => {
                        self.is_kept(target)
                    }
                    (true, false) => self.is_known_outside(argument),
                    (false, true) => self.is_known_outside(target),
                }
            }
        };
        let (first, second) = (&value.known.kind, argument.kind);
        is_possible
            && (self.has_part(first, second) || self.has_part(second, first))
    }

    /// Check whether nobody knows what is at a spot.
    ///
    /// # Arguments
    /// * `spot` - The spot.
    ///
    /// # Returns
    /// True behind a pointer, and for parameters that are addresses.
    fn is_address(&self, spot: &Spot) -> bool {
        match spot.origin {
            Origin::Global(_) => false,
            Origin::Address => true,
            Origin::Local(local) => {
                let found = &self.locals[local];
                let known = found.known.as_ref().map(|known| &known.kind);
                local < self.parameters
                    && (found.word == "in"
                        || known.is_some_and(|known| {
                            known.is_array() || known.is_text()
                        }))
            }
        }
    }

    /// Check whether the caller has passed the address of a spot.
    ///
    /// # Arguments
    /// * `spot` - The spot.
    ///
    /// # Returns
    /// True for a parameter that is an address. It cannot change, while a
    /// pointer could lead to something else by now.
    fn is_received(&self, spot: &Spot) -> bool {
        matches!(spot.origin, Origin::Local(_)) && self.is_address(spot)
    }

    /// Check whether a variable was there before the function was called.
    ///
    /// # Arguments
    /// * `spot` - A part of the variable.
    ///
    /// # Returns
    /// False for a local that is not `static`.
    fn is_kept(&self, spot: &Spot) -> bool {
        match spot.origin {
            Origin::Local(local) => self.statics.contains(&local),
            Origin::Global(_) | Origin::Address => true,
        }
    }

    /// Check whether a pointer can lead to a variable.
    ///
    /// # Arguments
    /// * `spot` - A part of the variable.
    ///
    /// # Returns
    /// False for a local whose address nobody took.
    fn is_known_outside(&self, spot: &Spot) -> bool {
        match spot.origin {
            Origin::Local(local) => {
                self.statics.contains(&local) || self.located.contains(&local)
            }
            Origin::Global(_) | Origin::Address => true,
        }
    }

    /// Check whether a type is a part of another one.
    ///
    /// # Arguments
    /// * `whole` - The type that can be larger.
    /// * `part` - The other one.
    ///
    /// # Returns
    /// True if it is the same, or somewhere in it. Nobody knows what is behind
    /// a `void*`, so also for `void`.
    fn has_part(&self, whole: &KnownKind, part: &KnownKind) -> bool {
        whole == part
            || *part == KnownKind::Void
            || match whole {
                KnownKind::Text(_) => *part == KnownKind::Char,
                KnownKind::Array(element, _) => {
                    self.has_part(&element.kind, part)
                }
                KnownKind::Structure(_) => {
                    let fields = self.checker.list_fields(whole);
                    fields.iter().any(|field| self.has_part(field, part))
                }
                _ => false,
            }
    }

    /// Find the memory that a function can read through an argument.
    ///
    /// # Arguments
    /// * `parameter` - The parameter.
    /// * `value` - The argument.
    ///
    /// # Returns
    /// The memory. Nothing if a copy or another value travels.
    fn find_argument(
        &self,
        parameter: &KnownParameter,
        value: &'a Typed,
    ) -> Option<Spot<'a>> {
        match value.known.kind {
            KnownKind::Structure(_) if parameter.direction == Direction::In => {
                self.find_spot(value)
            }
            KnownKind::Pointer(_) | KnownKind::TextAddress
                if parameter.direction != Direction::Out =>
            {
                self.find_target(value)
            }
            _ => None,
        }
    }

    /// Find the memory of a value.
    ///
    /// # Arguments
    /// * `value` - The value.
    ///
    /// # Returns
    /// The memory. Nothing if it has a place that nobody else knows.
    fn find_spot(&self, value: &'a Typed) -> Option<Spot<'a>> {
        let (mut spot, turn) = match &value.kind {
            TypedKind::Name(name, local) => {
                let origin = local.map_or(Origin::Global(name), Origin::Local);
                return Some(Spot {
                    origin,
                    turns: vec![],
                    kind: &value.known.kind,
                });
            }
            TypedKind::Unary(UnaryOperation::Follow, address) => {
                return self.find_target(address);
            }
            TypedKind::Field(inner, name) => {
                (self.find_spot(inner)?, Turn::Field(name))
            }
            TypedKind::Element(array, index) => {
                if array.known.is_pointer() {
                    return self.find_target(array);
                }
                (self.find_spot(array)?, Turn::Element(index.get_value()))
            }
            _ => return None,
        };
        spot.turns.push(turn);
        spot.kind = &value.known.kind;
        Some(spot)
    }

    /// Find the memory to which an address leads.
    ///
    /// # Arguments
    /// * `value` - The address.
    ///
    /// # Returns
    /// The memory, or nothing for a text.
    fn find_target(&self, value: &'a Typed) -> Option<Spot<'a>> {
        match &value.kind {
            TypedKind::Text(_) => None,
            TypedKind::Unary(UnaryOperation::Locate, inner) => {
                let mut spot = self.find_spot(inner)?;
                // From one element, the others can be reached.
                if let Some(Turn::Element(_)) = spot.turns.last() {
                    spot.turns.pop();
                }
                Some(spot)
            }
            TypedKind::Convert(inner) if inner.known.kind.is_array() => {
                match inner.kind {
                    TypedKind::Text(_) => None,
                    _ => self.find_spot(inner),
                }
            }
            TypedKind::Convert(inner)
                if inner.known.is_pointer()
                    || inner.known.kind == KnownKind::TextAddress =>
            {
                self.find_target(inner)
            }
            TypedKind::Name(_, Some(local))
                if *local < self.parameters
                    && value.known.kind == KnownKind::TextAddress =>
            {
                Some(Spot {
                    origin: Origin::Local(*local),
                    turns: vec![],
                    kind: &KnownKind::Char,
                })
            }
            _ => match &value.known.kind {
                KnownKind::TextAddress => Some(Spot {
                    origin: Origin::Address,
                    turns: vec![],
                    kind: &KnownKind::Char,
                }),
                KnownKind::Pointer(target) => Some(Spot {
                    origin: Origin::Address,
                    turns: vec![],
                    kind: &target.kind,
                }),
                _ => None,
            },
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/checker/test_results.rs"]
mod tests;
