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
//! | own variable | `p` with `in`, or a string | no, the caller cannot know |
//!
//! Two addresses can only meet if one type contains the other. What travels as
//! a copy is never there. This is less than what is known as alias analysis:
//! nothing is followed through the program.
//!
//! **Strings** are different. No function can read all before it writes its
//! string, because it would need a second buffer for that. The module
//! `strings::buffers` finds out where the caller needs one.
//!
//! **Returned addresses** use the same search: `return line;` in a function
//! with the result `const str` gives back where a variable was (D256).
//!
//! **Kept addresses:** a buffer without a name ends with its statement (D286).
//! In `const str p = $"n = {n}";`, `p` leads to memory that the next statement
//! may use for something else.

use std::collections::{BTreeMap, BTreeSet};

use super::Checker;
use super::checked::{CheckedKind, CheckedStatement};
use super::functions::KnownParameter;
use super::scopes::Local;
use super::strings::is_string;
use super::typed::{CallForm, Typed, TypedKind};
use super::types::KnownKind;
use crate::messages::{MessageKind, Place, Problem, find_level};
use crate::tree::{BufferOrigin, Direction, Level, UnaryOperation};

/// An origin is where the way to something in memory begins.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Origin<'a> {
    /// A variable outside of functions.
    Global(&'a str),
    /// A local, by its place among them.
    Local(usize),
    /// Some address.
    Address,
}

/// A turn is one step on the way to a part of something.
#[derive(PartialEq, Eq)]
pub(super) enum Turn<'a> {
    Field(&'a str),
    /// An element, with its number if it is a constant.
    Element(Option<i64>),
}

/// A spot is a part of the memory.
pub(super) struct Spot<'a> {
    pub(super) origin: Origin<'a>,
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
    /// Strings that need a second buffer: the place of the call or of the
    /// concatenated string, and the warning.
    strings: Vec<(Place, String)>,
    /// All others.
    others: Vec<Problem>,
}

/// A finder looks for results in one function.
pub(super) struct Finder<'a> {
    pub(super) checker: &'a Checker<'a>,
    /// The file with the function.
    pub(super) source: usize,
    locals: &'a [Local],
    /// How many of the locals are parameters.
    parameters: usize,
    /// Those that keep their place and value when the function has ended.
    pub(super) statics: BTreeSet<usize>,
    /// Those whose address was taken somewhere in the function.
    located: BTreeSet<usize>,
    /// What was found: where it is, which function it is about, and the text.
    found: Vec<(Place, &'a str, String)>,
    /// The strings that need a second buffer, with the warning.
    pub(super) copies: Vec<(Place, String)>,
    /// Everything else that is reported.
    pub(super) others: Vec<Problem>,
    /// The start values of locals that never change.
    starts: BTreeMap<usize, &'a Typed>,
    /// What the function gives back.
    result: Option<&'a KnownKind>,
}

/// Check whether a value is an address in a buffer without a name.
///
/// # Arguments
/// * `value` - The value.
///
/// # Returns
/// True if it leads to the result of a call or to a string that is put
/// together, or to a part of it.
fn is_nameless_address(value: &Typed) -> bool {
    matches!(&value.kind, TypedKind::Convert(inner)
        if is_nameless(inner) || is_nameless_address(inner))
}

/// Check whether a value is in memory that has no name in the source.
///
/// # Arguments
/// * `value` - The value.
///
/// # Returns
/// True for a string or struct that is calculated, and for an array, string or
/// struct in it.
fn is_nameless(value: &Typed) -> bool {
    let kind = &value.known.kind;
    let is_large = kind.is_array()
        || matches!(kind, KnownKind::String(_) | KnownKind::Structure(_));
    is_large
        && match &value.kind {
            TypedKind::Call(..)
            | TypedKind::Concatenation(_)
            | TypedKind::FormattedValue(..)
            | TypedKind::AlignedString(..)
            | TypedKind::StringCopy(_) => true,
            TypedKind::Field(inner, _) | TypedKind::Element(inner, _) => {
                is_nameless(inner)
            }
            TypedKind::Conditional(_, yes, no) => {
                is_nameless(yes) || is_nameless(no)
            }
            _ => false,
        }
}

impl Checker<'_> {
    /// Check where structs and strings go that are calculated, and which
    /// addresses are returned.
    pub(super) fn check_results(&mut self) {
        self.short_functions = self.find_short_functions();
        let findings: Vec<_> = (0..self.symbols.len())
            .map(|index| self.find_results(index))
            .collect();
        for (index, found) in findings.into_iter().enumerate() {
            let source = self.symbols[index].source;
            self.problems[source].extend(found.others);
            for (place, text) in found.strings {
                self.buffered_strings.insert((
                    source,
                    place.line,
                    place.column,
                ));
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
        let (Some(statements), Some(mut finder)) =
            (self.statements.get(&index), self.build_finder(index))
        else {
            return Findings::default();
        };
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
            strings: finder.copies,
            others: finder.others,
        }
    }

    /// Build a finder that knows the locals of a function.
    ///
    /// # Arguments
    /// * `index` - The symbol of the function.
    ///
    /// # Returns
    /// The finder. Nothing for a function without a body, and for everything
    /// else.
    pub(super) fn build_finder(&self, index: usize) -> Option<Finder<'_>> {
        let statements = self.statements.get(&index)?;
        let locals = self.locals.get(&index)?;
        let name = self.symbols[index].name;
        let signature = self.get_signature(name);
        let mut finder = Finder {
            checker: self,
            source: self.symbols[index].source,
            locals,
            parameters: self.list_parameters(name).len(),
            statics: BTreeSet::new(),
            located: BTreeSet::new(),
            found: vec![],
            copies: vec![],
            others: vec![],
            starts: BTreeMap::new(),
            result: signature
                .and_then(|signature| signature.result.as_ref())
                .map(|known| &known.kind),
        };
        finder.add_locals(statements);
        Some(finder)
    }

    /// Find how large a second buffer for a string is.
    ///
    /// # Arguments
    /// * `kind` - The type of the place where the string goes afterwards.
    /// * `call` - The call that gives the string, if it is one.
    ///
    /// # Returns
    /// The size of that place or of the result type, whichever is smaller. 0
    /// if nobody knows, which is an error.
    pub(crate) fn find_buffer_size(
        &self,
        kind: &KnownKind,
        call: Option<&Typed>,
    ) -> i64 {
        let sizes = [Some(kind), call.map(|call| &call.known.kind)];
        let sizes = sizes.into_iter().flatten().map(|kind| self.get_size(kind));
        sizes.filter(|size| *size > 0).min().unwrap_or(0)
    }

    /// Find where the second buffer for a string comes from.
    ///
    /// # Arguments
    /// * `source` - The file.
    /// * `place` - Where the string is.
    ///
    /// # Returns
    /// What the last `#pragma strbuffer` in front of it says.
    pub(crate) fn find_buffer_origin(
        &self,
        source: usize,
        place: Place,
    ) -> BufferOrigin {
        self.program.sources[source].file.find_buffer_origin(place)
    }

    /// Check whether a string goes to a second buffer first.
    ///
    /// # Arguments
    /// * `source` - The file.
    /// * `place` - Where the call or the concatenated string is.
    ///
    /// # Returns
    /// True if its target is also named on its right side.
    pub(crate) fn is_buffer_needed(&self, source: usize, place: Place) -> bool {
        self.buffered_strings
            .contains(&(source, place.line, place.column))
    }
}

impl<'a> Finder<'a> {
    /// Add the locals that are static, that never change, or whose address is
    /// taken.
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
                for new in variables {
                    let known = self.locals[new.local].known.as_ref();
                    if let Some(value) = &new.value
                        && known.is_some_and(|known| {
                            known.is_read_only()
                                || known.kind == KnownKind::StringAddress
                        })
                    {
                        self.starts.insert(new.local, value);
                    }
                }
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
                if let Some(KnownKind::StringAddress | KnownKind::Pointer(_)) =
                    self.result
                {
                    self.verify_returned(value, value.place);
                }
            }
            if let CheckedKind::Variables(variables) = &statement.kind {
                for new in variables {
                    if let Some(value) = &new.value
                        && let Some(known) = &self.locals[new.local].known
                    {
                        self.verify_kept(&known.kind, value);
                    }
                }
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
        if let TypedKind::Assign(operation, changed, new) = &value.kind {
            if let KnownKind::String(_) = changed.known.kind {
                self.verify_string(*operation, new, changed);
            } else if operation.is_none() {
                self.verify_call(new, self.find_spot(changed));
                self.verify_kept(&changed.known.kind, new);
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
                _ if self.can_meet(
                    target.as_ref(),
                    &argument,
                    &value.known.kind,
                ) =>
                {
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

    /// Verify that a value that is stored has no address of a buffer without a
    /// name.
    ///
    /// # Arguments
    /// * `kind` - The type of the variable that gets it. A `str` gets the
    ///   characters, and only an address can lead to a place that is gone.
    /// * `value` - The value.
    fn verify_kept(&mut self, kind: &KnownKind, value: &Typed) {
        let is_address =
            matches!(kind, KnownKind::StringAddress | KnownKind::Pointer(_));
        match (&value.kind, kind) {
            (TypedKind::Conditional(_, yes, no), _) => {
                self.verify_kept(kind, yes);
                self.verify_kept(kind, no);
            }
            (TypedKind::List(values), KnownKind::Array(element, _)) => {
                for value in values {
                    self.verify_kept(&element.kind, value);
                }
            }
            (TypedKind::List(values), KnownKind::Structure(_)) => {
                let fields = self.checker.list_fields(kind);
                for (field, value) in fields.into_iter().zip(values) {
                    self.verify_kept(&field, value);
                }
            }
            _ if is_address && is_nameless_address(value) => {
                let text = "this is an address in a buffer without a name, \
                            whose memory is free again when the statement has \
                            ended; a variable such as str[20] keeps the \
                            characters";
                let kind = MessageKind::LostAddress;
                let problem = Problem::new(value.place, kind, text.to_string());
                self.others.push(problem);
            }
            _ => {}
        }
    }

    /// Verify that a returned address leads to something that still exists.
    ///
    /// # Arguments
    /// * `value` - The address.
    /// * `place` - Where the `return` has it.
    fn verify_returned(&mut self, value: &'a Typed, place: Place) {
        let name = match &value.kind {
            TypedKind::Conditional(_, yes, no) => {
                self.verify_returned(yes, yes.place);
                return self.verify_returned(no, no.place);
            }
            TypedKind::Name(_, Some(local))
                if let Some(start) = self.starts.get(local).copied()
                    && value.known.kind == KnownKind::StringAddress =>
            {
                // This has a warning where the variable gets its value.
                if is_nameless_address(start) {
                    return;
                }
                return self.verify_returned(start, place);
            }
            _ if is_nameless_address(value) => "a buffer without a name",
            _ => match self.find_target(value) {
                Some(spot)
                    if let Origin::Local(local) = spot.origin
                        && !self.is_kept(&spot)
                        && !self.is_received(&spot) =>
                {
                    &self.locals[local].name
                }
                _ => return,
            },
        };
        let hint = if value.known.kind == KnownKind::StringAddress {
            "a result such as str[20] gives the characters back"
        } else {
            "static keeps a variable"
        };
        let text = format!(
            "this is an address in {name}, whose memory is free again when \
             the function has ended; {hint}"
        );
        let kind = MessageKind::LostAddress;
        self.others.push(Problem::new(place, kind, text));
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
    /// * `kind` - The type of the result.
    ///
    /// # Returns
    /// False if this is impossible.
    fn can_meet(
        &self,
        target: Option<&Spot>,
        argument: &Spot,
        kind: &KnownKind,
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
        let (first, second) = (kind, argument.kind);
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
    pub(super) fn is_address(&self, spot: &Spot) -> bool {
        match spot.origin {
            Origin::Global(_) => false,
            Origin::Address => true,
            Origin::Local(local) => {
                let found = &self.locals[local];
                let known = found.known.as_ref().map(|known| &known.kind);
                local < self.parameters
                    && (found.word == "in"
                        || known.is_some_and(|known| {
                            known.is_array() || known.is_string()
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
                KnownKind::String(_) => *part == KnownKind::Char,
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
    pub(super) fn find_argument(
        &self,
        parameter: &KnownParameter,
        value: &'a Typed,
    ) -> Option<Spot<'a>> {
        match value.known.kind {
            KnownKind::Structure(_) if parameter.direction == Direction::In => {
                self.find_spot(value)
            }
            KnownKind::Pointer(_) | KnownKind::StringAddress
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
    pub(super) fn find_spot(&self, value: &'a Typed) -> Option<Spot<'a>> {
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

    /// Find the memory of an array or a string.
    ///
    /// # Arguments
    /// * `value` - The array or string.
    ///
    /// # Returns
    /// The memory. Nothing if it has a place that nobody else knows.
    fn find_string(&self, value: &'a Typed) -> Option<Spot<'a>> {
        match &value.kind {
            // Its value is what is there afterwards. For a struct, that would
            // be a copy.
            TypedKind::Assign(_, changed, _) => self.find_string(changed),
            _ => self.find_spot(value),
        }
    }

    /// Find the memory to which an address leads.
    ///
    /// # Arguments
    /// * `value` - The address.
    ///
    /// # Returns
    /// The memory, or nothing for a constant string.
    pub(super) fn find_target(&self, value: &'a Typed) -> Option<Spot<'a>> {
        match &value.kind {
            _ if self.is_constant_string(value) => None,
            TypedKind::Name(_, Some(local))
                if value.known.kind == KnownKind::StringAddress
                    && let Some(start) = self.starts.get(local) =>
            {
                self.find_target(start)
            }
            TypedKind::Unary(UnaryOperation::Locate, inner) => {
                let mut spot = self.find_spot(inner)?;
                // From one element, the others can be reached.
                if let Some(Turn::Element(_)) = spot.turns.last() {
                    spot.turns.pop();
                }
                Some(spot)
            }
            TypedKind::Convert(inner) if inner.known.kind.is_array() => {
                self.find_string(inner)
            }
            TypedKind::Convert(inner)
                if inner.known.is_pointer()
                    || inner.known.kind == KnownKind::StringAddress =>
            {
                self.find_target(inner)
            }
            TypedKind::Name(_, Some(local))
                if *local < self.parameters
                    && value.known.kind == KnownKind::StringAddress =>
            {
                Some(Spot {
                    origin: Origin::Local(*local),
                    turns: vec![],
                    kind: &KnownKind::Char,
                })
            }
            _ => match &value.known.kind {
                KnownKind::StringAddress => Some(Spot {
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

    /// Check whether an address surely leads to a constant string.
    ///
    /// # Arguments
    /// * `value` - The address, or a list with such addresses.
    ///
    /// # Returns
    /// True for a string in quotes, and for a `const str` that has one as its
    /// start value, also as an element or a field of something constant.
    pub(super) fn is_constant_string(&self, value: &Typed) -> bool {
        let is_kept = value.known.is_read_only()
            || value.known.kind == KnownKind::StringAddress;
        match &value.kind {
            TypedKind::StringConstant(_) => true,
            // Beside the strings in a list.
            TypedKind::Constant(_) => value.known.is_number(),
            TypedKind::List(values) => {
                values.iter().all(|value| self.is_constant_string(value))
            }
            TypedKind::Convert(inner) => {
                is_string(inner) && self.is_constant_string(inner)
            }
            TypedKind::Conditional(_, yes, no) => {
                self.is_constant_string(yes) && self.is_constant_string(no)
            }
            TypedKind::Name(_, Some(local)) if is_kept => self
                .starts
                .get(local)
                .is_some_and(|start| self.is_constant_string(start)),
            TypedKind::Name(name, None) if is_kept => {
                let symbol = self.checker.find_symbol(name);
                let values = &self.checker.start_values;
                symbol
                    .and_then(|(index, _)| values.get(&index))
                    .is_some_and(|start| self.is_constant_string(start))
            }
            TypedKind::Element(inner, _) | TypedKind::Field(inner, _) => {
                self.is_constant_string(inner)
            }
            _ => false,
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/checker/test_results.rs"]
mod tests;
