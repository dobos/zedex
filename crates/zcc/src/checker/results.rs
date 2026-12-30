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
//!
//! **Joined texts** need the same. Pieces are written one behind the other, so
//! what is written can only destroy a piece that is still to come:
//!
//! ```text
//! a = a + b;          fine: a is read and written at the same places
//! a = b + a;          b would be written over a
//! a += a;             the 0 at the end of a is the first to go
//! ```
//!
//! So in `=`, all pieces behind the first one are compared with the target. In
//! `+=`, all are.
//!
//! A `return` writes to a place that only the caller knows. It has checked its
//! arguments, and all that is in them. So only what the function finds
//! elsewhere matters here, such as a global variable.
//!
//! **Returned addresses** use the same search: `return line;` in a function
//! with the result `const str` gives back where a variable was (D256).

use std::collections::{BTreeMap, BTreeSet};

use super::Checker;
use super::checked::{CheckedKind, CheckedStatement};
use super::functions::KnownParameter;
use super::scopes::Local;
use super::texts::{get_text_call, is_text, list_pieces};
use super::typed::{CallForm, Typed, TypedKind};
use super::types::KnownKind;
use crate::messages::{MessageKind, Place, Problem, find_level};
use crate::tree::{BinaryOperation, Direction, Level, UnaryOperation};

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
    /// Texts that need a hidden place: the place of the call or of the joined
    /// text, and the warning.
    texts: Vec<(Place, String)>,
    /// All others.
    others: Vec<Problem>,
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
    /// Those that get another value somewhere in the function.
    changed: BTreeSet<usize>,
    /// What was found: where it is, which function it is about, and the text.
    found: Vec<(Place, &'a str, String)>,
    /// The texts that need a hidden place, with the warning.
    copies: Vec<(Place, String)>,
    /// Everything else that is reported.
    others: Vec<Problem>,
    /// The start values of locals that never change.
    starts: BTreeMap<usize, &'a Typed>,
    /// What the function gives back.
    result: Option<&'a KnownKind>,
}

impl Checker<'_> {
    /// Check where structs and texts go that are calculated, and which
    /// addresses are returned.
    pub(super) fn check_results(&mut self) {
        for index in 0..self.symbols.len() {
            let found = self.find_results(index);
            let source = self.symbols[index].source;
            self.problems[source].extend(found.others);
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
        let signature = self.get_signature(name);
        let mut finder = Finder {
            checker: self,
            locals,
            parameters: self.list_parameters(name).len(),
            statics: BTreeSet::new(),
            located: BTreeSet::new(),
            changed: BTreeSet::new(),
            found: vec![],
            copies: vec![],
            others: vec![],
            starts: BTreeMap::new(),
            result: signature
                .and_then(|signature| signature.result.as_ref())
                .map(|known| &known.kind),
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
            others: finder.others,
        }
    }

    /// Find how large a hidden place for a text is.
    ///
    /// # Arguments
    /// * `kind` - The type of the place where the text goes afterwards.
    /// * `call` - The call that gives the text, if it is one.
    ///
    /// # Returns
    /// The size of that place or of the result type, whichever is smaller. 0
    /// if nobody knows, which is an error.
    pub(crate) fn find_hidden_size(
        &self,
        kind: &KnownKind,
        call: Option<&Typed>,
    ) -> i64 {
        let sizes = [Some(kind), call.map(|call| &call.known.kind)];
        let sizes = sizes.into_iter().flatten().map(|kind| self.get_size(kind));
        sizes.filter(|size| *size > 0).min().unwrap_or(0)
    }

    /// Check whether a text goes to a hidden place first.
    ///
    /// # Arguments
    /// * `source` - The file.
    /// * `place` - Where the call or the joined text is.
    ///
    /// # Returns
    /// True if something could be read that was just written.
    pub(crate) fn is_place_hidden(&self, source: usize, place: Place) -> bool {
        self.hidden_places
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
                                || known.kind == KnownKind::TextAddress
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

    /// Add the locals that an expression changes, or whose address it takes.
    ///
    /// # Arguments
    /// * `value` - The expression.
    fn add_located(&mut self, value: &'a Typed) {
        if let TypedKind::Assign(_, place, _) | TypedKind::Step(_, place) =
            &value.kind
            && let TypedKind::Name(_, Some(local)) = place.kind
        {
            self.changed.insert(local);
        }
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
                match self.result {
                    Some(kind @ KnownKind::Text(_)) => {
                        self.verify_text(None, value, None, kind);
                    }
                    Some(KnownKind::TextAddress | KnownKind::Pointer(_)) => {
                        self.verify_returned(value, value.place);
                    }
                    _ => {}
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
            let target = self.find_spot(changed);
            let kind = &changed.known.kind;
            if let KnownKind::Text(_) = kind {
                self.verify_text(*operation, new, target.as_ref(), kind);
            } else if operation.is_none() {
                self.verify_call(new, target);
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

    /// Find out whether a text can be made from what it replaces.
    ///
    /// # Arguments
    /// * `operation` - `+` if it goes behind the text that is there.
    /// * `new` - The text.
    /// * `target` - Where it goes, or nothing for a `return`.
    /// * `kind` - The type of the text there.
    fn verify_text(
        &mut self,
        operation: Option<BinaryOperation>,
        new: &'a Typed,
        target: Option<&Spot<'a>>,
        kind: &'a KnownKind,
    ) {
        if operation.is_none()
            && let Some(call) = get_text_call(new)
        {
            return self.verify_text_call(call, target, kind);
        }
        let count = usize::from(operation.is_none());
        let pieces = list_pieces(new).into_iter().skip(count);
        let can_meet = pieces
            .filter(|piece| target.is_some() || !self.is_given(piece))
            .filter_map(|piece| self.find_piece(piece))
            .any(|piece| self.can_text_meet(target, &piece, kind));
        if !can_meet {
            return;
        }
        let reason = match operation {
            Some(_) => "what is added can be a part of the text in front of it",
            None => {
                "the text can be made from the one that it replaces, and not \
                 only at its beginning"
            }
        };
        if self.checker.get_size(kind) == 0 {
            let text = format!(
                "{reason}, so it needs a hidden place, and only the running \
                 program knows the size; a cast gives it one, as in \
                 (str[20])(a + b)"
            );
            let kind = MessageKind::WrongSize;
            self.others.push(Problem::new(new.place, kind, text));
            return;
        }
        let size = self.checker.find_hidden_size(kind, None);
        self.add_copy(new.place, reason, size);
    }

    /// Note that a text goes to a hidden place first.
    ///
    /// # Arguments
    /// * `place` - Where the text is in the source.
    /// * `reason` - Why it is needed.
    /// * `size` - How large the hidden place is.
    fn add_copy(&mut self, place: Place, reason: &str, size: i64) {
        let text = format!(
            "{reason}, so the text goes to a hidden place of {size} bytes \
             first and is copied"
        );
        self.copies.push((place, text));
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
                    && value.known.kind == KnownKind::TextAddress =>
            {
                return self.verify_returned(start, place);
            }
            TypedKind::Convert(inner)
                if is_text(inner)
                    && matches!(
                        inner.kind,
                        TypedKind::Call(..)
                            | TypedKind::Join(_)
                            | TypedKind::TextCopy(_)
                    )
                    && inner.known.kind != KnownKind::TextAddress =>
            {
                "a hidden place"
            }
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
        let hint = if value.known.kind == KnownKind::TextAddress {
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

    /// Check whether a text can be a part of the one that is written.
    ///
    /// # Arguments
    /// * `target` - Where the text goes, or nothing for a `return`.
    /// * `source` - What is read.
    /// * `kind` - The type of the text that is written.
    ///
    /// # Returns
    /// False if this is impossible. The caller has to know whether two of its
    /// texts are one.
    fn can_text_meet(
        &self,
        target: Option<&Spot>,
        source: &Spot,
        kind: &KnownKind,
    ) -> bool {
        match target {
            None => {
                !self.is_received(source) && self.can_meet(None, source, kind)
            }
            Some(target)
                if target.origin == source.origin
                    && target.origin != Origin::Address =>
            {
                target.find_common_bytes(source) != Some(false)
            }
            Some(target) => {
                !(self.is_address(target) && self.is_received(source))
                    && self.can_meet(Some(target), source, kind)
            }
        }
    }

    /// Check whether the caller has passed a text, or something with it.
    ///
    /// # Arguments
    /// * `value` - The text, or its address.
    ///
    /// # Returns
    /// True for `name` and `person->name` with parameters that do not change.
    /// For `person->parent->name`, the caller cannot see it.
    fn is_given(&self, value: &Typed) -> bool {
        self.count_pointers(value).is_some_and(|count| count <= 1)
    }

    /// Count the pointers on the way from a parameter to something.
    ///
    /// # Arguments
    /// * `value` - What is in memory, or an address, which counts as well.
    ///
    /// # Returns
    /// The number, or nothing if the way does not begin at a parameter, or if
    /// the parameter changes.
    fn count_pointers(&self, value: &Typed) -> Option<usize> {
        let is_address = value.known.is_pointer()
            || value.known.kind == KnownKind::TextAddress;
        match &value.kind {
            TypedKind::Name(_, Some(local))
                if *local < self.parameters
                    && !self.changed.contains(local)
                    && !self.located.contains(local) =>
            {
                Some(usize::from(is_address))
            }
            TypedKind::Field(inner, _) | TypedKind::Element(inner, _) => {
                Some(self.count_pointers(inner)? + usize::from(is_address))
            }
            TypedKind::Unary(UnaryOperation::Follow, inner) => {
                Some(self.count_pointers(inner)? + usize::from(is_address))
            }
            TypedKind::Unary(UnaryOperation::Locate, inner)
            | TypedKind::Convert(inner) => self.count_pointers(inner),
            _ => None,
        }
    }

    /// Find the memory of a piece of a text.
    ///
    /// # Arguments
    /// * `piece` - The piece.
    ///
    /// # Returns
    /// The memory. Nothing for a character, which is a copy, and for what has a
    /// place of its own.
    fn find_piece(&self, piece: &'a Typed) -> Option<Spot<'a>> {
        let mut spot = match piece.known.kind {
            KnownKind::Text(_) => self.find_text(piece),
            KnownKind::TextAddress => self.find_target(piece),
            _ => None,
        }?;
        spot.kind = &KnownKind::Char;
        Some(spot)
    }

    /// Find out whether a call can read the text that it writes.
    ///
    /// # Arguments
    /// * `call` - The call.
    /// * `target` - Where its text goes, or nothing for a `return`.
    /// * `kind` - The type of the text there.
    fn verify_text_call(
        &mut self,
        call: &'a Typed,
        target: Option<&Spot<'a>>,
        kind: &'a KnownKind,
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
            let Some(mut argument) = argument else {
                continue;
            };
            if let KnownKind::Text(_) = argument.kind {
                // A place of another size can be the same.
                argument.kind = &KnownKind::Char;
            }
            if target.is_none() && self.is_given(value) {
                continue;
            }
            if self.can_text_meet(target, &argument, &call.known.kind) {
                let parameter = &parameter.name;
                let reason = if is_character {
                    format!("{parameter} can be a part of the text")
                } else {
                    format!(
                        "{name} can read its argument {parameter} while it \
                         writes its result to the same place"
                    )
                };
                let size = self.checker.find_hidden_size(kind, Some(call));
                self.add_copy(call.place, &reason, size);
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

    /// Find the memory of an array or a text.
    ///
    /// # Arguments
    /// * `value` - The array or text.
    ///
    /// # Returns
    /// The memory. Nothing if it has a place that nobody else knows.
    fn find_text(&self, value: &'a Typed) -> Option<Spot<'a>> {
        match &value.kind {
            // Its value is what is there afterwards. For a struct, that would
            // be a copy.
            TypedKind::Assign(_, changed, _) => self.find_text(changed),
            _ => self.find_spot(value),
        }
    }

    /// Find the memory to which an address leads.
    ///
    /// # Arguments
    /// * `value` - The address.
    ///
    /// # Returns
    /// The memory, or nothing for a constant text.
    fn find_target(&self, value: &'a Typed) -> Option<Spot<'a>> {
        match &value.kind {
            _ if self.is_constant_text(value) => None,
            TypedKind::Name(_, Some(local))
                if value.known.kind == KnownKind::TextAddress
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
                self.find_text(inner)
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

    /// Check whether an address surely leads to a constant text.
    ///
    /// # Arguments
    /// * `value` - The address, or a list with such addresses.
    ///
    /// # Returns
    /// True for a text in quotes, and for a `const str` that has one as its
    /// start value, also as an element or a field of something constant.
    fn is_constant_text(&self, value: &Typed) -> bool {
        let is_kept = value.known.is_read_only()
            || value.known.kind == KnownKind::TextAddress;
        match &value.kind {
            TypedKind::Text(_) => true,
            // Beside the texts in a list.
            TypedKind::Constant(_) => value.known.is_number(),
            TypedKind::List(values) => {
                values.iter().all(|value| self.is_constant_text(value))
            }
            TypedKind::Convert(inner) => {
                is_text(inner) && self.is_constant_text(inner)
            }
            TypedKind::Conditional(_, yes, no) => {
                self.is_constant_text(yes) && self.is_constant_text(no)
            }
            TypedKind::Name(_, Some(local)) if is_kept => self
                .starts
                .get(local)
                .is_some_and(|start| self.is_constant_text(start)),
            TypedKind::Name(name, None) if is_kept => {
                let symbol = self.checker.find_symbol(name);
                let values = &self.checker.start_values;
                symbol
                    .and_then(|(index, _)| values.get(&index))
                    .is_some_and(|start| self.is_constant_text(start))
            }
            TypedKind::Element(inner, _) | TypedKind::Field(inner, _) => {
                self.is_constant_text(inner)
            }
            _ => false,
        }
    }
}

#[cfg(test)]
#[path = "../../tests/unit/checker/test_results.rs"]
mod tests;
