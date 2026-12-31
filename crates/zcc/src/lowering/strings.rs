//! Writing and comparing strings.
//!
//! Only the running program knows where a string ends. So each step that writes
//! a piece says where the next one goes on, and nothing is searched twice:
//!
//! ```text
//! line = "* " + name + '!';      copy 2 bytes from &string.1 to &line
//!                                t1, t2 = append_str(&line + 2, 18, &name)
//!                                append_char(t1, t2, 33)
//! line += name;                  t3, t4 = find_str_end(&line, 20)
//!                                append_str(t3, t4, &name)
//! ```
//!
//! The first piece is special. If it is constant, its length is known. If it
//! is the target itself, as in `line = line + name`, it is there already, and
//! only its end is needed.
//!
//! **Order:** each piece is calculated and written before the next one is
//! looked at, from left to right. A function that makes a string also says
//! where it ends. So it can write a piece, and the next one goes on there:
//!
//! ```text
//! line = $"n = {n}!";            copy 4 bytes from &string.1 to &line
//!                                t1, t2 = call format_u16(&line + 4, 16, n)
//!                                append_char(t1, t2, 33)
//! ```
//!
//! **A second buffer** is needed if the target is also named on the right side,
//! see the module `buffers` of the checker. It gets the whole string, which is
//! copied then. The last step says how many bytes are left there, so only the
//! string is copied and not the whole buffer. `line += name + line` is
//! `line = line + name + line` here:
//!
//! ```text
//! line = name + line;            t2, t3 = append_str(&t1, 20, &name)
//!                                _, t4 = append_str(t2, t3, &line)
//!                                copy string of 20 bytes, t4 left, ...
//! ```
//!
//! After `#pragma strbuffer(library)`, this buffer is not a variable of the
//! function. The library lends it, and all other steps are the same:
//!
//! ```text
//! line = name + line;            t1 = reserve_str(20)
//!                                t2, t3 = append_str(t1, 20, &name)
//!                                _, t4 = append_str(t2, t3, &line)
//!                                copy string of 20 bytes, t4 left, ...
//!                                release_str(t1)
//! ```
//!
//! **The type of the result** is a promise: from `str[10] wrap()` come at most
//! 9 characters, wherever they go. So the function gets the smaller size, that
//! of the place or that of its type. What it says about the bytes that are left
//! is about this size. If something follows, the rest is added:
//!
//! ```text
//! line = wrap(name) + '!';       t1, t2 = call wrap(&line, 10, &name)
//!                                t3 = t2 + 10
//!                                append_char(t1, t3, 33)
//! ```
//!
//! Short functions never write more anyway, see the module `buffers` of the
//! checker. They get the whole size, and nothing is added. If only the running
//! program knows how much is left, a comparison finds the smaller size.
//!
//! **Stars** (`#pragma stroverflow(stars)`) have to see the whole value. So
//! it goes to a hidden place, except where it always fits:
//!
//! ```text
//! line = $"{name}{n}";           t1, t2 = append_str(&line, 20, &name)
//!                                call format_u16(&t3, 6, n)
//!                                append_str_or_stars(t1, t2, &t3)
//! ```
//!
//! **A width** (`{n,5}`) gives a value a place of its own in the string, here 6
//! bytes with the 0. It is written to the left side of it, and the bytes that
//! are left there say how many spaces are missing. Then it is moved, and the
//! next piece begins where that place ends:
//!
//! ```text
//! line = $"{n,5}!";              t1, t2 = call format_u16(&line, 6, n)
//!                                align_str_right(t1, t2, 5)
//!                                append_char(&line + 5, 15, 33)
//! ```
//!
//! If the whole width may not fit, it is made in a hidden place first, and then
//! copied like any other string, or like a value with stars.
//!
//! `line == name` is one step, too: `t1 = is_equal_str(&line, &name)`.
//!
//! No instruction does any of this. `operators` makes calls of these steps.

use super::calls::Wanted;
use super::{Gap, Translator, WRITTEN_STRINGS};
use crate::checker::strings::buffers::get_piece_call;
use crate::checker::strings::concatenation::find_length;
use crate::checker::strings::interpolation::find_overflow;
use crate::checker::strings::{get_string_call, list_pieces};
use crate::checker::typed::{Typed, TypedKind};
use crate::checker::types::KnownKind;
use crate::intermediate::{
    ADDRESS_TYPE, Calculation, Comparison, End, NumberType, STRING_GETTER,
    StepKind, StringOperation, Value,
};
use crate::target::CALLBACK_SIZE;
use crate::tree::{BinaryOperation, BufferOrigin, Overflow};

/// A piece is a part of a string whose value is calculated.
enum StringPiece<'a> {
    /// These characters.
    Constant(&'a [u8]),
    /// The string at this address.
    String(Value),
    /// The same, but it is the string of a value, which becomes stars if it
    /// does not fit.
    FormattedValue(Value),
    /// One character.
    Character(Value),
}

/// A string start says where a string goes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum StringStart {
    /// To the beginning of the place. What was there is gone.
    New,
    /// Behind the string that is there.
    Behind,
}

/// A wanted end says what is needed about the end of a string.
#[derive(Clone, Copy, PartialEq, Eq)]
enum StringEnd {
    /// Nothing follows.
    Nothing,
    /// How many bytes are left from the 0 on.
    Left,
    /// Where the 0 is, too.
    Both,
}

impl Translator<'_> {
    /// Write a string to a variable, which can also be named in the string.
    ///
    /// # Arguments
    /// * `value` - The string.
    /// * `kind` - The type of the place.
    /// * `target` - Its address.
    /// * `size` - How many bytes are there.
    /// * `start` - Where the string goes.
    ///
    /// # Errors
    /// Fails at a gap.
    pub(super) fn translate_whole_string(
        &mut self,
        value: &Typed,
        kind: &KnownKind,
        target: Value,
        size: Value,
        start: StringStart,
    ) -> Result<(), Gap> {
        let place = (target, size);
        self.write_whole_string(value, kind, place, start, StringEnd::Nothing)?;
        Ok(())
    }

    /// Write the string that the function gives back.
    ///
    /// # Arguments
    /// * `value` - The string.
    /// * `target` - The address where the caller wants it.
    /// * `size` - How many bytes are there.
    ///
    /// # Returns
    /// Where the 0 is, and how many bytes are left from there.
    ///
    /// # Errors
    /// Fails at a gap.
    pub(super) fn translate_returned_string(
        &mut self,
        value: &Typed,
        target: Value,
        size: Value,
    ) -> Result<Vec<Value>, Gap> {
        let kind = self.source.result;
        let (start, end) = (StringStart::New, StringEnd::Both);
        let (position, left) =
            self.write_whole_string(value, kind, (target, size), start, end)?;
        Ok(vec![position, left])
    }

    /// Write an empty string at the end of a function without a `return`.
    ///
    /// # Returns
    /// Where the 0 is, and how many bytes are left from there. Nothing if the
    /// function never comes here.
    pub(super) fn return_empty_string(&mut self) -> Vec<Value> {
        let (Some(target), Some(size), true) =
            (self.result_address, self.result_size, self.blocks.is_open())
        else {
            return vec![];
        };
        let target = Value::Variable(target);
        self.add_step_kind(StepKind::Clear(1, target));
        vec![target, Value::Variable(size)]
    }

    /// Find the size that a function gets for its string.
    ///
    /// ```text
    /// line = wrap();      call wrap(&line, 10)
    /// string = wrap();      t1 = 10
    ///                     if string.size < 10 go to then, else end
    ///                     then:  t1 = string.size
    ///                     end:   call wrap(string, t1)
    /// ```
    ///
    /// # Arguments
    /// * `size` - How many bytes the place has.
    /// * `most` - The largest number that this can be, if it is known.
    /// * `call` - The call.
    ///
    /// # Returns
    /// The smaller one of this and the size of the result type. For a short
    /// function, always the size of the place.
    fn find_passed_size(
        &mut self,
        size: Value,
        most: Option<i64>,
        call: &Typed,
    ) -> Value {
        let bytes = self.checker.get_size(&call.known.kind);
        let limit = Value::Constant(bytes);
        if self.checker.is_call_short(call)
            || most.is_some_and(|most| most <= bytes)
        {
            return size;
        }
        if let Value::Constant(size) = size {
            return Value::Constant(size.min(bytes));
        }
        let target = self.add_temporary(NumberType::U8);
        self.add_step(target, Calculation::Copy(limit));
        let [then, end] = ["then", "end"].map(|n| self.blocks.add_label(n));
        let comparison = Comparison {
            kind: NumberType::U8,
            operation: BinaryOperation::Less,
            left: size,
            right: limit,
        };
        self.end_block(End::Branch(comparison, then, end));
        self.begin_block(then);
        self.add_step(target, Calculation::Copy(size));
        self.begin_block(end);
        Value::Variable(target)
    }

    /// Add what a function has not got to the bytes that it has left.
    ///
    /// # Arguments
    /// * `left` - What is left of the size that it has got.
    /// * `size` - How many bytes the place has.
    /// * `passed` - How many of them the function has got.
    ///
    /// # Returns
    /// What is left of the whole place.
    fn add_rest(&mut self, left: Value, size: Value, passed: Value) -> Value {
        let kind = NumberType::U8;
        let rest = match (size, passed) {
            _ if size == passed => return left,
            (Value::Constant(size), Value::Constant(passed)) => {
                Value::Constant(size - passed)
            }
            _ => {
                let subtract = BinaryOperation::Subtract;
                self.add_calculation(
                    kind,
                    Calculation::Binary(kind, subtract, size, passed),
                )
            }
        };
        let add = BinaryOperation::Add;
        self.add_calculation(kind, Calculation::Binary(kind, add, left, rest))
    }

    /// Find the largest number of bytes that a place can have.
    ///
    /// # Arguments
    /// * `size` - How many bytes it has.
    ///
    /// # Returns
    /// The number. Nothing if only the running program knows it.
    fn find_most_bytes(&self, size: Value) -> Option<i64> {
        match size {
            Value::Constant(bytes) => Some(bytes),
            // A function gets no more for its string than its type says, unless
            // it is short.
            Value::Variable(variable)
                if self.result_size == Some(variable)
                    && !self.checker.is_function_short(self.source.name) =>
            {
                Some(self.checker.get_size(self.source.result))
            }
            Value::Variable(_) | Value::Address(..) => None,
        }
    }

    /// Write a string, through a second buffer if this is needed.
    ///
    /// # Arguments
    /// * `value` - The string.
    /// * `kind` - The type of the place.
    /// * `place` - Its address, and how many bytes are there.
    /// * `start` - Where the string goes.
    /// * `wanted` - What is needed about the end. For a place whose size is
    ///   known, nothing is.
    ///
    /// # Returns
    /// Where the 0 is, and how many bytes are left from there. What is not
    /// wanted means nothing.
    ///
    /// # Errors
    /// Fails at a gap.
    fn write_whole_string(
        &mut self,
        value: &Typed,
        kind: &KnownKind,
        place: (Value, Value),
        start: StringStart,
        wanted: StringEnd,
    ) -> Result<(Value, Value), Gap> {
        let checker = self.checker;
        let file = self.source.location.source;
        let call = get_string_call(value).filter(|_| start == StringStart::New);
        let is_careful = call.is_some_and(|call| self.is_call_careful(call));
        if !is_careful && !checker.is_buffer_needed(file, value.place) {
            return self.write_string(value, place, start, wanted);
        }
        // It has the size of the target, so the string is cut off as there.
        // That of a function can be shorter.
        let bytes = checker.find_buffer_size(kind, call);
        let origin = checker.find_buffer_origin(file, value.place);
        let is_reserved = origin == BufferOrigin::Library;
        let size = match bytes {
            // Only the running program knows it, and so does the library.
            0 if is_reserved => place.1,
            0 => return Err(self.build_gap(WRITTEN_STRINGS)),
            _ => Value::Constant(bytes),
        };
        let source = match is_reserved {
            true => self.add_reserved_buffer(size),
            false => self.add_temporary_item(bytes),
        };
        let mut buffer = (source, size);
        if start == StringStart::Behind {
            let old = StringPiece::String(place.0);
            buffer = self.write_piece(&old, buffer, StringEnd::Both);
        }
        // Then the string is copied with all that is known about it.
        let is_known = matches!(place.1, Value::Constant(_));
        let wanted_left = match is_known {
            true => StringEnd::Left,
            false => StringEnd::Nothing,
        };
        let new = StringStart::New;
        let (_, left) = self.write_string(value, buffer, new, wanted_left)?;
        if is_known {
            let kind = StepKind::CopyString(bytes, left, place.0, source);
            self.add_step_kind(kind);
        }
        let end = match is_known {
            true => place,
            false => {
                self.write_piece(&StringPiece::String(source), place, wanted)
            }
        };
        if is_reserved {
            self.add_step_kind(StepKind::String(
                StringOperation::Release,
                vec![source],
                vec![],
            ));
        }
        Ok(end)
    }

    /// Make the callback for a string that a function asks for.
    ///
    /// # Arguments
    /// * `string` - The string: a `const str`, or a concatenated one in pieces.
    ///
    /// # Returns
    /// The address of the callback. For a string that is always at the same
    /// address, it is in the program, for all others in a place that exists
    /// until the statement ends.
    ///
    /// # Errors
    /// Fails at a gap.
    pub(super) fn translate_string_pieces(
        &mut self,
        string: &Typed,
    ) -> Result<Value, Gap> {
        if let TypedKind::Concatenation(pieces) = &string.kind {
            return self.translate_split_string(pieces);
        }
        if let TypedKind::Convert(inner) = &string.kind
            && let TypedKind::StringConstant(characters) = &inner.kind
            && self.checker.has_constant_producer()
        {
            return Ok(self.add_string_callback(characters));
        }
        let string = self.translate_value(string)?;
        if let Value::Address(item, distance) = string
            && !self.items[item].is_local
        {
            let name = self.items[item].name.clone();
            return Ok(self.add_fixed_callback(&name, distance));
        }
        let address = self.add_temporary_item(CALLBACK_SIZE);
        let name = STRING_GETTER.to_string();
        self.add_step_kind(StepKind::Callback(name, address, string));
        Ok(address)
    }

    /// Ask the library for a second buffer.
    ///
    /// # Arguments
    /// * `size` - How many bytes it needs.
    ///
    /// # Returns
    /// The variable with its address.
    fn add_reserved_buffer(&mut self, size: Value) -> Value {
        let address = self.add_temporary(ADDRESS_TYPE);
        self.add_step_kind(StepKind::String(
            StringOperation::Reserve,
            vec![size],
            vec![Some(address)],
        ));
        Value::Variable(address)
    }

    /// Check whether a function asks for a place of its own for its string.
    ///
    /// # Arguments
    /// * `call` - The call.
    ///
    /// # Returns
    /// True if it is `[careful]`.
    fn is_call_careful(&self, call: &Typed) -> bool {
        matches!(&call.kind, TypedKind::Call(name, ..)
            if self.checker.is_careful(name))
    }

    /// Write a string to a place that has nothing to do with it.
    ///
    /// # Arguments
    /// * `value` - The string.
    /// * `target` - The address of the place.
    /// * `size` - How many bytes are there.
    ///
    /// # Errors
    /// Fails at a gap.
    pub(super) fn translate_string(
        &mut self,
        value: &Typed,
        target: Value,
        size: Value,
    ) -> Result<(), Gap> {
        let (start, end) = (StringStart::New, StringEnd::Nothing);
        self.write_string(value, (target, size), start, end)?;
        Ok(())
    }

    /// Write a string directly, one piece after the other.
    ///
    /// # Arguments
    /// * `value` - The string.
    /// * `place` - The address of the place, and how many bytes are there.
    /// * `start` - Where the string goes.
    /// * `wanted` - What is needed about the end.
    ///
    /// # Returns
    /// The same as `write_whole_string`.
    ///
    /// # Errors
    /// Fails at a gap.
    fn write_string(
        &mut self,
        value: &Typed,
        place: (Value, Value),
        start: StringStart,
        wanted: StringEnd,
    ) -> Result<(Value, Value), Gap> {
        let mut pieces = list_pieces(value);
        // An empty string adds nothing.
        pieces.retain(|piece| {
            !matches!(&piece.kind, TypedKind::StringConstant(characters)
                if characters.is_empty())
        });
        let (target, size) = place;
        if pieces.is_empty() {
            if start == StringStart::New {
                self.add_step_kind(StepKind::Clear(1, target));
            }
            return Ok(place);
        }
        let most = self.find_most_bytes(size);
        // How many bytes are left at least, or nothing if nobody knows.
        let mut least = match (size, start) {
            (Value::Constant(bytes), StringStart::New) => Some(bytes),
            _ => None,
        };
        let mut end = place;
        // Whether the next piece goes behind a string whose end is not known.
        let mut is_behind = start == StringStart::Behind;
        let count = pieces.len();
        for (index, piece) in pieces.into_iter().enumerate() {
            let is_last = index + 1 == count;
            let is_first = index == 0 && start == StringStart::New;
            let wanted = if is_last { wanted } else { StringEnd::Both };
            if is_behind {
                let values = vec![end.0, end.1];
                end = self.add_string_step(StringOperation::FindEnd, values);
                is_behind = false;
            }
            let length = find_length(piece);
            let is_fitting =
                least.zip(length).is_some_and(|(left, most)| left > most);
            least = least.zip(length).map(|(left, most)| left - most);
            let has_stars =
                !is_fitting && find_overflow(piece) == Some(Overflow::Stars);
            if let TypedKind::AlignedString(inner, width) = &piece.kind {
                // A careful function needs a place of its own.
                let is_careful = match &list_pieces(inner)[..] {
                    [piece] => get_piece_call(piece)
                        .is_some_and(|call| self.is_call_careful(call)),
                    _ => false,
                };
                end = match is_fitting && !is_careful {
                    true => self.write_aligned(inner, *width, end, wanted)?,
                    false => self.add_aligned(inner, *width, end, wanted)?,
                };
                continue;
            }
            // A careful function needs a place of its own, unless this is one.
            let is_alone = is_first && is_last;
            let call = get_piece_call(piece).filter(|call| {
                !has_stars && (is_alone || !self.is_call_careful(call))
            });
            if let Some(call) = call {
                end = self.write_call(call, end, most, wanted)?;
                continue;
            }
            let piece = self.translate_piece(piece, has_stars)?;
            match (&piece, size) {
                (StringPiece::Constant(characters), Value::Constant(bytes))
                    if is_first && (characters.len() as i64) < bytes =>
                {
                    end =
                        self.write_start(characters, (target, bytes), is_last);
                }
                // The string is there already.
                (StringPiece::String(source), _)
                    if is_first && *source == target =>
                {
                    is_behind = !is_last;
                }
                _ => end = self.write_piece(&piece, end, wanted),
            }
        }
        Ok(end)
    }

    /// Write a string with a width where it fits.
    ///
    /// # Arguments
    /// * `value` - The string without its width.
    /// * `width` - The width, negative for the left side.
    /// * `place` - Where it goes, and how many bytes are left there.
    /// * `wanted` - What is needed about the end.
    ///
    /// # Returns
    /// The same as `write_whole_string`.
    ///
    /// # Errors
    /// Fails at a gap.
    fn write_aligned(
        &mut self,
        value: &Typed,
        width: i64,
        place: (Value, Value),
        wanted: StringEnd,
    ) -> Result<(Value, Value), Gap> {
        let (target, size) = place;
        let count = width.abs();
        let field = (target, Value::Constant(count + 1));
        let (start, both) = (StringStart::New, StringEnd::Both);
        let (end, left) = self.write_string(value, field, start, both)?;
        let (operation, values) = match width < 0 {
            true => (StringOperation::AlignLeft, vec![end, left]),
            false => {
                let width = Value::Constant(count);
                (StringOperation::AlignRight, vec![end, left, width])
            }
        };
        // Nobody has to say where this ends.
        let results = vec![None; 2];
        self.add_step_kind(StepKind::String(operation, values, results));
        let mut end = place;
        if wanted == StringEnd::Both {
            end.0 = self.add_distance(target, count);
        }
        if wanted != StringEnd::Nothing {
            end.1 = self.subtract_size(size, count);
        }
        Ok(end)
    }

    /// Write a string with a width where it may not fit, or where its function
    /// needs a place of its own.
    ///
    /// # Arguments
    /// * `value` - The string without its width.
    /// * `width` - The width, negative for the left side.
    /// * `place` - Where it goes, and how many bytes are left there.
    /// * `wanted` - What is needed about the end.
    ///
    /// # Returns
    /// The same as `write_whole_string`.
    ///
    /// # Errors
    /// Fails at a gap.
    fn add_aligned(
        &mut self,
        value: &Typed,
        width: i64,
        place: (Value, Value),
        wanted: StringEnd,
    ) -> Result<(Value, Value), Gap> {
        let bytes = width.abs() + 1;
        let source = self.add_temporary_item(bytes);
        let hidden = (source, Value::Constant(bytes));
        self.write_aligned(value, width, hidden, StringEnd::Nothing)?;
        let piece = match find_overflow(value) {
            Some(Overflow::Stars) => StringPiece::FormattedValue(source),
            _ => StringPiece::String(source),
        };
        Ok(self.write_piece(&piece, place, wanted))
    }

    /// Find how many bytes are left behind some characters.
    ///
    /// # Arguments
    /// * `size` - How many bytes were left in front of them.
    /// * `count` - How many characters there are.
    ///
    /// # Returns
    /// The number.
    fn subtract_size(&mut self, size: Value, count: i64) -> Value {
        if let Value::Constant(size) = size {
            return Value::Constant(size - count);
        }
        let kind = NumberType::U8;
        let subtract = BinaryOperation::Subtract;
        let count = Value::Constant(count);
        let rest = Calculation::Binary(kind, subtract, size, count);
        self.add_calculation(kind, rest)
    }

    /// Calculate a piece that is not written by a call.
    ///
    /// # Arguments
    /// * `piece` - The piece.
    /// * `has_stars` - Whether stars take its place if it does not fit.
    ///
    /// # Returns
    /// The piece with its value.
    ///
    /// # Errors
    /// Fails at a gap.
    fn translate_piece<'b>(
        &mut self,
        piece: &'b Typed,
        has_stars: bool,
    ) -> Result<StringPiece<'b>, Gap> {
        let found = match (&piece.kind, &piece.known.kind) {
            (TypedKind::StringConstant(characters), _) => {
                return Ok(StringPiece::Constant(characters));
            }
            (TypedKind::FormattedValue(inner, _), kind) => {
                if let TypedKind::StringConstant(characters) = &inner.kind {
                    return Ok(match has_stars {
                        true => StringPiece::FormattedValue(
                            self.add_string(characters),
                        ),
                        false => StringPiece::Constant(characters),
                    });
                }
                match &inner.known.kind {
                    // It is written already, as in the block of a string in
                    // pieces.
                    KnownKind::StringAddress => self.translate_value(inner)?,
                    _ => self.translate_hidden_string(inner, kind)?,
                }
            }
            (_, KnownKind::String(_)) => {
                self.translate_address(piece, false)?
            }
            _ => self.translate_value(piece)?,
        };
        Ok(match piece.known.kind {
            _ if has_stars => StringPiece::FormattedValue(found),
            KnownKind::Char => StringPiece::Character(found),
            _ => StringPiece::String(found),
        })
    }

    /// Let a function write a piece.
    ///
    /// # Arguments
    /// * `call` - The call.
    /// * `place` - Where the piece goes, and how many bytes are left there.
    /// * `most` - The largest number that this can be, if it is known.
    /// * `wanted` - What is needed about the end.
    ///
    /// # Returns
    /// The same as `write_whole_string`.
    ///
    /// # Errors
    /// Fails at a gap.
    fn write_call(
        &mut self,
        call: &Typed,
        place: (Value, Value),
        most: Option<i64>,
        wanted: StringEnd,
    ) -> Result<(Value, Value), Gap> {
        let (target, size) = place;
        let passed = self.find_passed_size(size, most, call);
        let (results, mut end) = self.add_end(place, wanted);
        self.translate_call(call, Wanted::String(target, passed, results))?;
        if wanted != StringEnd::Nothing {
            end.1 = self.add_rest(end.1, size, passed);
        }
        Ok(end)
    }

    /// Write a constant string to the beginning of a place, where it fits.
    ///
    /// # Arguments
    /// * `characters` - The characters.
    /// * `place` - The address of the place, and how many bytes are there.
    /// * `is_last` - Whether nothing follows. Then it also brings the 0.
    ///
    /// # Returns
    /// Where the next piece goes, and how many bytes are left there.
    fn write_start(
        &mut self,
        characters: &[u8],
        place: (Value, i64),
        is_last: bool,
    ) -> (Value, Value) {
        let (target, bytes) = place;
        let count = characters.len() as i64;
        if let ([character], false) = (characters, is_last) {
            let character = Value::Constant((*character).into());
            self.store_value(NumberType::U8, target, character);
        } else {
            let source = self.add_string(characters);
            let count = count + i64::from(is_last);
            self.add_step_kind(StepKind::Copy(count, target, source));
        }
        let end = match is_last {
            true => target,
            false => self.add_distance(target, count),
        };
        (end, Value::Constant(bytes - count))
    }

    /// Write a string to a hidden place.
    ///
    /// # Arguments
    /// * `value` - The string.
    /// * `kind` - Its type, with a size.
    ///
    /// # Returns
    /// The address of the place.
    ///
    /// # Errors
    /// Fails at a gap. The checker has reported a type without a size.
    pub(super) fn translate_hidden_string(
        &mut self,
        value: &Typed,
        kind: &KnownKind,
    ) -> Result<Value, Gap> {
        let bytes = self.checker.get_size(kind);
        if bytes == 0 {
            return Err(self.build_gap(WRITTEN_STRINGS));
        }
        let target = self.add_temporary_item(bytes);
        let size = Value::Constant(bytes);
        self.translate_string(value, target, size)?;
        Ok(target)
    }

    /// Compare the characters of two strings.
    ///
    /// # Arguments
    /// * `left` - The first string, as an address.
    /// * `right` - The second one.
    /// * `target` - The variable that gets the result, if there is one.
    ///
    /// # Returns
    /// The variable with 1 if they are equal, else 0.
    ///
    /// # Errors
    /// Fails at a gap.
    pub(super) fn translate_string_comparison(
        &mut self,
        left: &Typed,
        right: &Typed,
        target: Option<usize>,
    ) -> Result<Value, Gap> {
        let (_, left, right) = self.translate_sides(left, right)?;
        let target =
            target.unwrap_or_else(|| self.add_temporary(NumberType::U8));
        self.add_step_kind(StepKind::String(
            StringOperation::Compare,
            vec![left, right],
            vec![Some(target)],
        ));
        Ok(Value::Variable(target))
    }

    /// Write a piece.
    ///
    /// # Arguments
    /// * `piece` - The piece.
    /// * `place` - Where it goes, and how many bytes are left there.
    /// * `wanted` - What is needed about the end.
    ///
    /// # Returns
    /// The same as `write_whole_string`.
    fn write_piece(
        &mut self,
        piece: &StringPiece,
        place: (Value, Value),
        wanted: StringEnd,
    ) -> (Value, Value) {
        let (results, end) = self.add_end(place, wanted);
        let (operation, value) = self.find_piece_step(piece);
        let values = vec![place.0, place.1, value];
        self.add_step_kind(StepKind::String(operation, values, results.into()));
        end
    }

    /// Add the variables for the end of a string.
    ///
    /// # Arguments
    /// * `place` - The address of the place, and how many bytes are there.
    /// * `wanted` - What is needed about the end.
    ///
    /// # Returns
    /// The variables that the step sets, and what is known behind it. What is
    /// not wanted means nothing.
    fn add_end(
        &mut self,
        place: (Value, Value),
        wanted: StringEnd,
    ) -> ([Option<usize>; 2], (Value, Value)) {
        let position = (wanted == StringEnd::Both)
            .then(|| self.add_temporary(ADDRESS_TYPE));
        let left = (wanted != StringEnd::Nothing)
            .then(|| self.add_temporary(NumberType::U8));
        let end = (
            position.map_or(place.0, Value::Variable),
            left.map_or(place.1, Value::Variable),
        );
        ([position, left], end)
    }

    /// Find the step that writes a piece.
    ///
    /// # Arguments
    /// * `piece` - The piece.
    ///
    /// # Returns
    /// What the step does, and its last value.
    fn find_piece_step(
        &mut self,
        piece: &StringPiece,
    ) -> (StringOperation, Value) {
        match piece {
            // This is shorter than a string with one character.
            StringPiece::Constant([character]) => {
                let character = Value::Constant((*character).into());
                (StringOperation::AppendCharacter, character)
            }
            StringPiece::Constant(characters) => {
                (StringOperation::Append, self.add_string(characters))
            }
            StringPiece::String(address) => (StringOperation::Append, *address),
            StringPiece::FormattedValue(address) => {
                (StringOperation::AppendOrStars, *address)
            }
            StringPiece::Character(value) => {
                (StringOperation::AppendCharacter, *value)
            }
        }
    }

    /// Add a step for a string behind which another one goes on.
    ///
    /// # Arguments
    /// * `operation` - What the step does.
    /// * `values` - Its values.
    ///
    /// # Returns
    /// Where the 0 is, and how many bytes are left from there.
    fn add_string_step(
        &mut self,
        operation: StringOperation,
        values: Vec<Value>,
    ) -> (Value, Value) {
        let position = self.add_temporary(ADDRESS_TYPE);
        let left = self.add_temporary(NumberType::U8);
        let results = vec![Some(position), Some(left)];
        self.add_step_kind(StepKind::String(operation, values, results));
        (Value::Variable(position), Value::Variable(left))
    }
}

#[cfg(test)]
#[path = "../../tests/unit/lowering/test_strings.rs"]
mod tests;
