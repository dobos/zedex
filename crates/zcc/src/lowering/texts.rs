//! Writing and comparing texts.
//!
//! Only the running program knows where a text ends. So each step that writes
//! a piece says where the next one goes on, and nothing is searched twice:
//!
//! ```text
//! line = "* " + name + '!';      copy 2 bytes from &text.1 to &line
//!                                t1, t2 = append_str(&line + 2, 18, &name)
//!                                append_char(t1, t2, 33)
//! line += name;                  t3, t4 = find_end(&line, 20)
//!                                append_str(t3, t4, &name)
//! ```
//!
//! The first piece is special. If it is constant, its length is known. If it
//! is the target itself, as in `line = line + name`, it is there already, and
//! only its end is needed.
//!
//! **Order:** all pieces are calculated from left to right, and a function
//! writes its text to a hidden place. Then the characters are copied. A single
//! call, as in `line = describe(5)`, needs no hidden place: the function writes
//! to `line`.
//!
//! **Hidden places** for texts that are made from what they replace are found
//! by the checker, see its module `results`. The last step says how many bytes
//! are left there, so only the text is copied and not the whole place:
//!
//! ```text
//! line = name + line;            t2, t3 = append_str(&t1, 20, &name)
//!                                _, t4 = append_str(t2, t3, &line)
//!                                copy text of 20 bytes, t4 left, ...
//! ```
//!
//! **Values**, as in `$"n = {n}"`, become texts in a hidden place each. Only
//! then it is known whether they fit. Otherwise stars are written:
//!
//! ```text
//! line = $"n = {n}";             copy 4 bytes from &text.1 to &line
//!                                call format_u16(&t1, 6, n)
//!                                append_value(&line + 4, 16, &t1)
//! ```
//!
//! `line == name` is one step, too: `t1 = is_equal_str(&line, &name)`.
//!
//! No instruction does any of this. `operators` makes calls of these steps.

use super::calls::Wanted;
use super::{Gap, Translator, WRITTEN_TEXTS};
use crate::checker::texts::{get_text_call, list_pieces};
use crate::checker::typed::{Typed, TypedKind};
use crate::checker::types::KnownKind;
use crate::intermediate::{
    ADDRESS_TYPE, Calculation, Comparison, End, NumberType, StepKind,
    TextOperation, Value,
};
use crate::tree::BinaryOperation;

/// A piece is a part of a text whose values are calculated.
enum Piece<'a> {
    /// These characters.
    Constant(&'a [u8]),
    /// The text at this address.
    Text(Value),
    /// The same, but it is the text of a value, which is never cut off.
    Formatted(Value),
    /// One character.
    Character(Value),
}

/// A text start says where a text goes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TextStart {
    /// To the beginning of the place. What was there is gone.
    New,
    /// Behind the text that is there.
    Behind,
}

impl Translator<'_> {
    /// Write a text where something can be that it is made from.
    ///
    /// # Arguments
    /// * `value` - The text.
    /// * `kind` - The type of the place.
    /// * `target` - Its address.
    /// * `size` - How many bytes are there.
    /// * `start` - Where the text goes.
    ///
    /// # Errors
    /// Fails at a gap.
    pub(super) fn translate_whole_text(
        &mut self,
        value: &Typed,
        kind: &KnownKind,
        target: Value,
        size: Value,
        start: TextStart,
    ) -> Result<(), Gap> {
        let checker = self.checker;
        let file = self.source.location.source;
        let call = get_text_call(value).filter(|_| start == TextStart::New);
        let is_careful = call.is_some_and(|call| {
            matches!(&call.kind, TypedKind::Call(name, ..)
                if checker.is_careful(name))
        });
        if !is_careful && !checker.is_place_hidden(file, value.place) {
            return self.translate_text(value, target, size, start);
        }
        // It has the size of the target, so the text is cut off as there. That
        // of a function can be shorter.
        let bytes = checker.find_hidden_size(kind, call);
        if bytes == 0 {
            return Err(self.build_gap(WRITTEN_TEXTS));
        }
        let source = self.add_temporary_item(bytes);
        let is_known = matches!(size, Value::Constant(_));
        if call.is_some() {
            self.translate_text(value, source, size, TextStart::New)?;
            if is_known {
                // Only the function knows how long its text is.
                self.add_step_kind(StepKind::Copy(bytes, target, source));
                return Ok(());
            }
            self.write_pieces(&[Piece::Text(source)], target, size, start);
            return Ok(());
        }
        let pieces = self.translate_pieces(value)?;
        // A value has to know the place that there really is. If it were only
        // cut off by the copy, a wrong number could be left.
        let (target, size) = match start {
            TextStart::New => (target, size),
            TextStart::Behind => {
                self.add_text_step(TextOperation::FindEnd, vec![target, size])
            }
        };
        let new = TextStart::New;
        if start == new && is_known {
            let left = self.write_pieces_for(&pieces, source, size, new, true);
            let kind = StepKind::CopyText(bytes, left, target, source);
            self.add_step_kind(kind);
        } else {
            self.write_pieces(&pieces, source, size, new);
            self.write_pieces(&[Piece::Text(source)], target, size, new);
        }
        Ok(())
    }

    /// Write a text to a place that has nothing to do with it.
    ///
    /// # Arguments
    /// * `value` - The text.
    /// * `target` - The address of the place.
    /// * `size` - How many bytes are there.
    /// * `start` - Where the text goes.
    ///
    /// # Errors
    /// Fails at a gap.
    pub(super) fn translate_text(
        &mut self,
        value: &Typed,
        target: Value,
        size: Value,
        start: TextStart,
    ) -> Result<(), Gap> {
        if start == TextStart::New
            && let Some(call) = get_text_call(value)
        {
            let size = self.find_passed_size(size, call);
            self.translate_call(call, Wanted::Text(target, size))?;
            return Ok(());
        }
        let pieces = self.translate_pieces(value)?;
        self.write_pieces(&pieces, target, size, start);
        Ok(())
    }

    /// Find the size that a function gets for its text.
    ///
    /// The type of its result is a promise: from `str[10] wrap()` come at most
    /// 9 characters, wherever they go. So the smaller size travels:
    ///
    /// ```text
    /// line = wrap();      call wrap(&line, 10)
    /// text = wrap();      t1 = 10
    ///                     if text.size < 10 go to then, else end
    ///                     then:  t1 = text.size
    ///                     end:   call wrap(text, t1)
    /// ```
    ///
    /// # Arguments
    /// * `size` - How many bytes the place has.
    /// * `call` - The call.
    ///
    /// # Returns
    /// The smaller one of this and the size of the result type.
    fn find_passed_size(&mut self, size: Value, call: &Typed) -> Value {
        let most = self.checker.get_size(&call.known.kind);
        let limit = Value::Constant(most);
        match size {
            Value::Constant(bytes) => return Value::Constant(bytes.min(most)),
            // This function has got no more than its own type says.
            Value::Variable(variable)
                if self.result_size == Some(variable)
                    && self.checker.get_size(self.source.result) <= most =>
            {
                return size;
            }
            _ => {}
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

    /// Calculate the pieces of a text, from left to right.
    ///
    /// # Arguments
    /// * `value` - The text.
    ///
    /// # Returns
    /// The pieces.
    ///
    /// # Errors
    /// Fails at a gap.
    fn translate_pieces<'b>(
        &mut self,
        value: &'b Typed,
    ) -> Result<Vec<Piece<'b>>, Gap> {
        let values = list_pieces(value);
        let mut pieces = Vec::new();
        for (index, piece) in values.iter().enumerate() {
            let mut found = match (&piece.kind, &piece.known.kind) {
                (TypedKind::Text(text), _) => {
                    pieces.push(Piece::Constant(text));
                    continue;
                }
                (TypedKind::Formatted(call), kind) => {
                    self.translate_hidden_text(call, kind)?
                }
                (_, KnownKind::Text(_)) => {
                    self.translate_address(piece, false)?
                }
                _ => self.translate_value(piece)?,
            };
            for later in &values[index + 1..] {
                found = self.save_value(found, later);
            }
            pieces.push(match &piece.kind {
                TypedKind::Formatted(_) => Piece::Formatted(found),
                _ if piece.known.kind == KnownKind::Char => {
                    Piece::Character(found)
                }
                _ => Piece::Text(found),
            });
        }
        Ok(pieces)
    }

    /// Write a text to a hidden place.
    ///
    /// # Arguments
    /// * `value` - The text.
    /// * `kind` - Its type, with a size.
    ///
    /// # Returns
    /// The address of the place.
    ///
    /// # Errors
    /// Fails at a gap. The checker has reported a type without a size.
    pub(super) fn translate_hidden_text(
        &mut self,
        value: &Typed,
        kind: &KnownKind,
    ) -> Result<Value, Gap> {
        let bytes = self.checker.get_size(kind);
        if bytes == 0 {
            return Err(self.build_gap(WRITTEN_TEXTS));
        }
        let target = self.add_temporary_item(bytes);
        let size = Value::Constant(bytes);
        self.translate_text(value, target, size, TextStart::New)?;
        Ok(target)
    }

    /// Compare the characters of two texts.
    ///
    /// # Arguments
    /// * `left` - The first text, as an address.
    /// * `right` - The second one.
    /// * `target` - The variable that gets the result, if there is one.
    ///
    /// # Returns
    /// The variable with 1 if they are equal, else 0.
    ///
    /// # Errors
    /// Fails at a gap.
    pub(super) fn translate_text_comparison(
        &mut self,
        left: &Typed,
        right: &Typed,
        target: Option<usize>,
    ) -> Result<Value, Gap> {
        let (_, left, right) = self.translate_sides(left, right)?;
        let target =
            target.unwrap_or_else(|| self.add_temporary(NumberType::U8));
        self.add_step_kind(StepKind::Text(
            TextOperation::Compare,
            vec![left, right],
            vec![Some(target)],
        ));
        Ok(Value::Variable(target))
    }

    /// Write pieces if nothing follows them.
    ///
    /// # Arguments
    /// * `pieces` - The pieces.
    /// * `target` - The address of the place.
    /// * `size` - How many bytes are there.
    /// * `start` - Where the first piece goes.
    fn write_pieces(
        &mut self,
        pieces: &[Piece],
        target: Value,
        size: Value,
        start: TextStart,
    ) {
        self.write_pieces_for(pieces, target, size, start, false);
    }

    /// Write pieces one behind the other.
    ///
    /// # Arguments
    /// * `pieces` - The pieces.
    /// * `target` - The address of the place.
    /// * `size` - How many bytes are there.
    /// * `start` - Where the first piece goes.
    /// * `is_left_needed` - Whether something follows that needs to know where
    ///   the text ends.
    ///
    /// # Returns
    /// How many bytes are left from the 0 on. If this is not needed, it means
    /// nothing.
    fn write_pieces_for(
        &mut self,
        pieces: &[Piece],
        target: Value,
        size: Value,
        start: TextStart,
        is_left_needed: bool,
    ) -> Value {
        // An empty text adds nothing.
        let pieces = pieces.iter();
        let mut pieces: Vec<_> = pieces
            .filter(|piece| !matches!(piece, Piece::Constant([])))
            .collect();
        let (mut position, mut left) = (target, size);
        let mut is_behind = start == TextStart::Behind;
        if pieces.is_empty() {
            if !is_behind {
                self.add_step_kind(StepKind::Clear(1, target));
            }
            return size;
        }
        if !is_behind {
            match (pieces[0], size) {
                (Piece::Constant(text), Value::Constant(bytes))
                    if (text.len() as i64) < bytes =>
                {
                    let count = text.len() as i64;
                    let is_last = pieces.len() == 1;
                    if let ([character], false) = (text, is_last) {
                        let character = Value::Constant((*character).into());
                        self.store_value(NumberType::U8, target, character);
                    } else {
                        let source = self.add_text(text);
                        // The last piece brings the 0.
                        let count = count + i64::from(is_last);
                        let kind = StepKind::Copy(count, target, source);
                        self.add_step_kind(kind);
                    }
                    left = Value::Constant(bytes - text.len() as i64);
                    if is_last {
                        return left;
                    }
                    position = self.add_distance(target, count);
                    pieces.remove(0);
                }
                (Piece::Text(source), _) if *source == target => {
                    pieces.remove(0);
                    if pieces.is_empty() {
                        return size;
                    }
                    is_behind = true;
                }
                _ => {}
            }
        }
        if is_behind {
            let values = vec![position, left];
            (position, left) =
                self.add_text_step(TextOperation::FindEnd, values);
        }
        let last = pieces.pop();
        for piece in pieces {
            let (operation, value) = self.find_piece_step(piece);
            let values = vec![position, left, value];
            (position, left) = self.add_text_step(operation, values);
        }
        if let Some(piece) = last {
            let (operation, value) = self.find_piece_step(piece);
            let values = vec![position, left, value];
            let mut results = vec![None, None];
            if is_left_needed {
                let variable = self.add_temporary(NumberType::U8);
                results[1] = Some(variable);
                left = Value::Variable(variable);
            }
            self.add_step_kind(StepKind::Text(operation, values, results));
        }
        left
    }

    /// Find the step that writes a piece.
    ///
    /// # Arguments
    /// * `piece` - The piece.
    ///
    /// # Returns
    /// What the step does, and its last value.
    fn find_piece_step(&mut self, piece: &Piece) -> (TextOperation, Value) {
        match piece {
            // This is shorter than a text with one character.
            Piece::Constant([character]) => {
                let character = Value::Constant((*character).into());
                (TextOperation::AppendCharacter, character)
            }
            Piece::Constant(text) => {
                (TextOperation::Append, self.add_text(text))
            }
            Piece::Text(address) => (TextOperation::Append, *address),
            Piece::Formatted(address) => (TextOperation::AppendValue, *address),
            Piece::Character(value) => (TextOperation::AppendCharacter, *value),
        }
    }

    /// Add a step for a text behind which another one goes on.
    ///
    /// # Arguments
    /// * `operation` - What the step does.
    /// * `values` - Its values.
    ///
    /// # Returns
    /// Where the 0 is, and how many bytes are left from there.
    fn add_text_step(
        &mut self,
        operation: TextOperation,
        values: Vec<Value>,
    ) -> (Value, Value) {
        let position = self.add_temporary(ADDRESS_TYPE);
        let left = self.add_temporary(NumberType::U8);
        let results = vec![Some(position), Some(left)];
        self.add_step_kind(StepKind::Text(operation, values, results));
        (Value::Variable(position), Value::Variable(left))
    }
}

#[cfg(test)]
#[path = "../../tests/unit/lowering/test_texts.rs"]
mod tests;
