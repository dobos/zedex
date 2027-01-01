//! A string that is given piece by piece, without a buffer.
//!
//! `print($"{name}: {n}!")` only gets the address of a function, and asks it
//! for piece 0, piece 1 and so on. There are two parts.
//!
//! **A block in the frame of the caller** has all that is not known when
//! compiling. It is filled from left to right before the call, and exists until
//! the statement ends. With the code for the Z80:
//!
//! ```text
//! +0   LD HL,block            the code that is called, 6 bytes
//!      JP print_line.1.pieces
//! +6   address of name        a string: its address
//! +8   n                      a number: its value
//! +10  6 bytes                one place for all pieces that are written
//! ```
//!
//! **A hidden function** gets the block and the number of the piece. In ZC, it
//! would be this:
//!
//! ```text
//! bool pieces(Block* block, u8 number, out const char* text) {
//!     switch (number) {
//!         case 0: text = block->name; return true;
//!         case 1: text = ": "; return true;
//!         case 2: block->place = $"{block->n}"; text = block->place;
//!                 return true;
//!         case 3: text = "!"; return true;
//!         default: text = 0; return false;
//!     }
//! }
//! ```
//!
//! So a number only becomes characters when somebody asks for it. They stay
//! until somebody asks for the next one. The place is as large as the longest
//! result, so all fits, and there are only stars if a width is too small.
//!
//! **How it is made.** `store_piece` goes through a piece. It stores each value
//! in the block and builds the same piece with a pointer into the block instead
//! of the value: `{n,5}` becomes `{*(u16*)(block + 8),5}`. The hidden function
//! is the usual translation of these pieces. So nothing here knows about widths
//! and stars.
//!
//! | In the string | In the block |
//! |---|---|
//! | a constant, or a string or struct outside of functions | nothing |
//! | a number, `bool` or character | its value; a character alone also a 0 |
//! | a string or struct in a variable | its address |
//! | a `Copy` of one, or the result of a function | all its bytes |
//!
//! If the block has nothing but its code, there is none. The hidden function
//! only gets the number then, and `print` calls it directly.
//!
//! In GCC, the code in the block is known as a *trampoline*. It leads to nested
//! functions there, and to a hidden one here.

use super::addresses::MemoryUse;
use super::{Gap, Translator};
use crate::checker::checked::CheckedFunction;
use crate::checker::scopes::Local;
use crate::checker::strings::interpolation::find_overflow;
use crate::checker::typed::{Typed, TypedKind};
use crate::checker::types::{KnownKind, KnownType};
use crate::intermediate::{
    ADDRESS_TYPE, Convention, End, Function, NumberType, Parameter, Route,
    StepKind, Value,
};
use crate::messages::Place;
use crate::target::CALLBACK_SIZE;
use crate::tree::UnaryOperation;

/// The parameters of each hidden function: the address of the block, the number
/// of the piece, and the address of its characters.
const PARAMETERS: [&str; 3] = ["block", "number", "text"];

impl Translator<'_> {
    /// Translate a string that is given in its pieces.
    ///
    /// # Arguments
    /// * `pieces` - The pieces.
    ///
    /// # Returns
    /// The address of the callback.
    ///
    /// # Errors
    /// Fails at a gap.
    pub(super) fn translate_split_string(
        &mut self,
        pieces: &[Typed],
    ) -> Result<Value, Gap> {
        let previous = self.last_temporary_item;
        let block = self.add_temporary_item(CALLBACK_SIZE);
        let mut stored = Vec::new();
        for piece in pieces {
            stored.push(match piece.known.kind {
                KnownKind::Char => self.store_character(piece, block)?,
                _ => self.store_piece(piece, block)?,
            });
        }
        // It is the last one, so its size does not matter to the others.
        let sizes = stored.iter().map(|piece| self.find_written_size(piece));
        let size = sizes.max().unwrap_or(0);
        let place = self.add_bytes(block, size);
        // Without a value, the function does not need the block.
        let has_block = place + size > CALLBACK_SIZE;
        // No name of the source has a number behind the first point.
        let count = self.hidden.len() + 1;
        let name = format!("{}.{count}.pieces", self.source.name);
        let function =
            self.build_hidden_function(&name, &stored, place, has_block)?;
        self.hidden.push(function);
        if !has_block {
            // Usually, it is the last one, and nobody has seen it.
            if let Value::Address(item, _) = block
                && item + 1 == self.items.len()
            {
                self.items.pop();
                self.last_temporary_item = previous;
            }
            return Ok(Value::Address(self.find_item(&name, 0, false), 0));
        }
        self.add_step_kind(StepKind::Callback(name, block, block));
        Ok(block)
    }

    /// Store a single character with a 0 behind it, so that it is a string.
    ///
    /// # Arguments
    /// * `piece` - The character.
    /// * `block` - The address of the block.
    ///
    /// # Returns
    /// The string. A constant needs nothing in the block.
    ///
    /// # Errors
    /// Fails at a gap.
    fn store_character(
        &mut self,
        piece: &Typed,
        block: Value,
    ) -> Result<Typed, Gap> {
        let known = KnownType::new(KnownKind::String(Some(2)));
        if let Some(character) = piece.get_value() {
            let kind = TypedKind::StringConstant(vec![character as u8]);
            return Ok(Typed::new(kind, known, piece.place));
        }
        let value = self.translate_value(piece)?;
        let offset = self.store_in_block(block, NumberType::U8, value);
        self.store_in_block(block, NumberType::U8, Value::Constant(0));
        Ok(build_stored(offset, known, piece.place))
    }

    /// Store what a hidden function needs for a piece.
    ///
    /// # Arguments
    /// * `piece` - The piece, or a part of it.
    /// * `block` - The address of the block.
    ///
    /// # Returns
    /// The same piece as the hidden function finds it.
    ///
    /// # Errors
    /// Fails at a gap.
    fn store_piece(
        &mut self,
        piece: &Typed,
        block: Value,
    ) -> Result<Typed, Gap> {
        let kind = match &piece.kind {
            TypedKind::StringConstant(_) | TypedKind::Constant(_) => {
                return Ok(piece.clone());
            }
            TypedKind::Concatenation(pieces) => {
                let pieces = pieces.iter().map(|p| self.store_piece(p, block));
                TypedKind::Concatenation(pieces.collect::<Result<_, _>>()?)
            }
            TypedKind::AlignedString(inner, width) => {
                let inner = self.store_piece(inner, block)?;
                TypedKind::AlignedString(Box::new(inner), *width)
            }
            TypedKind::FormattedValue(inner, overflow) => {
                let mut inner = inner.clone();
                // A function gets the value, and constants for the format.
                if let TypedKind::Call(_, values, _) = &mut inner.kind {
                    values[0] = self.store_piece(&values[0], block)?;
                }
                TypedKind::FormattedValue(inner, *overflow)
            }
            _ => {
                let part = self.store_part(piece, block)?;
                // Behind a `?`, there can be a value that becomes stars.
                let Some(overflow) = find_overflow(piece) else {
                    return Ok(part);
                };
                TypedKind::FormattedValue(Box::new(part), overflow)
            }
        };
        Ok(Typed {
            kind,
            ..piece.clone()
        })
    }

    /// Store a value, or where it is.
    ///
    /// # Arguments
    /// * `value` - A number, an address, a string or a struct.
    /// * `block` - The address of the block.
    ///
    /// # Returns
    /// The value as the hidden function finds it.
    ///
    /// # Errors
    /// Fails at a gap.
    fn store_part(
        &mut self,
        value: &Typed,
        block: Value,
    ) -> Result<Typed, Gap> {
        let (known, place) = (&value.known, value.place);
        let is_large = matches!(
            known.kind,
            KnownKind::String(_) | KnownKind::Structure(_)
        );
        if (is_large || known.is_read_only())
            && let Some(fixed) = self.find_fixed(value)
        {
            return Ok(fixed);
        }
        if !is_large {
            let kind = self.find_type(&known.kind)?;
            let found = self.translate_value(value)?;
            let offset = self.store_in_block(block, kind, found);
            return Ok(build_stored(offset, known.clone(), place));
        }
        if value.is_in_memory() {
            let address = self.translate_address(value, false)?;
            let offset = self.store_in_block(block, ADDRESS_TYPE, address);
            let pointer = KnownKind::Pointer(Box::new(known.clone()));
            let pointer = build_stored(offset, KnownType::new(pointer), place);
            return Ok(build_followed(pointer, known.clone()));
        }
        let source = match &value.kind {
            TypedKind::Copy(inner) => inner,
            _ => value,
        };
        let size = self.checker.get_size(&known.kind);
        let offset = self.add_bytes(block, size);
        if let Value::Address(item, _) = block {
            let target = Value::Address(item, offset);
            self.translate_start(source, &known.kind, target, size)?;
        }
        Ok(build_stored(offset, known.clone(), place))
    }

    /// Find something that is always at the same address.
    ///
    /// # Arguments
    /// * `value` - Something in memory.
    ///
    /// # Returns
    /// The same with names that all functions know, or nothing if its address
    /// depends on something.
    fn find_fixed(&self, value: &Typed) -> Option<Typed> {
        let kind = match &value.kind {
            TypedKind::Name(name, None) => TypedKind::Name(name.clone(), None),
            TypedKind::Name(_, Some(local)) => {
                let name = self.memory.find_static(*local)?;
                TypedKind::Name(name.to_string(), None)
            }
            TypedKind::Field(structure, name) => {
                let structure = self.find_fixed(structure)?;
                TypedKind::Field(Box::new(structure), name.clone())
            }
            TypedKind::Element(array, index)
                if array.known.kind.is_array()
                    && index.get_value().is_some() =>
            {
                let array = self.find_fixed(array)?;
                TypedKind::Element(Box::new(array), index.clone())
            }
            _ => return None,
        };
        Some(Typed {
            kind,
            ..value.clone()
        })
    }

    /// Find how many bytes a piece needs in the common place.
    ///
    /// # Arguments
    /// * `piece` - The piece.
    ///
    /// # Returns
    /// The number with the 0 at the end. 0 if the characters are somewhere
    /// already.
    fn find_written_size(&self, piece: &Typed) -> i64 {
        match is_written(piece) {
            true => self.checker.get_size(&piece.known.kind),
            false => 0,
        }
    }

    /// Store a value behind all that is in a block.
    ///
    /// # Arguments
    /// * `block` - The address of the block.
    /// * `kind` - The type of the value.
    /// * `value` - The value.
    ///
    /// # Returns
    /// How many bytes are in front of it.
    fn store_in_block(
        &mut self,
        block: Value,
        kind: NumberType,
        value: Value,
    ) -> i64 {
        let offset = self.add_bytes(block, kind.get_size());
        if let Value::Address(item, _) = block {
            self.store_value(kind, Value::Address(item, offset), value);
        }
        offset
    }

    /// Make a block larger.
    ///
    /// # Arguments
    /// * `block` - The address of the block.
    /// * `size` - How many bytes it gets.
    ///
    /// # Returns
    /// How many bytes are in front of the new ones.
    fn add_bytes(&mut self, block: Value, size: i64) -> i64 {
        let Value::Address(item, _) = block else {
            return 0;
        };
        let offset = self.items[item].size;
        self.items[item].size += size;
        offset
    }

    /// Build the function that finds the pieces of a string.
    ///
    /// # Arguments
    /// * `name` - Its name.
    /// * `pieces` - The pieces as it finds them.
    /// * `place` - How many bytes of the block are in front of the common
    ///   place.
    /// * `has_block` - Whether it gets the address of a block. Without one, it
    ///   has the same parameters as each function that gives pieces.
    ///
    /// # Returns
    /// The function.
    ///
    /// # Errors
    /// Fails at a gap.
    fn build_hidden_function(
        &mut self,
        name: &str,
        pieces: &[Typed],
        place: i64,
        has_block: bool,
    ) -> Result<Function, Gap> {
        let kinds = [build_byte_pointer(), KnownKind::U8, build_byte_pointer()];
        let parameters = PARAMETERS.iter().zip(kinds);
        let parameters = parameters.skip(usize::from(!has_block));
        let locals = parameters.map(|(name, kind)| Local {
            name: (*name).to_string(),
            place: self.place,
            word: "",
            known: Some(KnownType::new(kind)),
            value: None,
            is_static: false,
            depth: 0,
        });
        let locals: Vec<_> = locals.collect();
        let source = CheckedFunction {
            name,
            // It goes where the constants of the function go.
            location: self.locate_constant(),
            constants: self.source.constants.clone(),
            parameters: locals.len(),
            result: &KnownKind::Bool,
            is_naked: false,
            is_inline: false,
            is_interrupt: false,
            convention: Convention {
                arguments: vec![Route::Usual; locals.len() - 1],
                results: vec![Route::Usual; 2],
                changes: None,
            },
            changes: None,
            locals: &locals,
            statements: &[],
        };
        let memory = MemoryUse::default();
        let translator =
            Translator::new(self.checker, &source, &memory, self.data);
        translator.translate_pieces(pieces, place)
    }

    /// Translate the function that finds the pieces of a string.
    ///
    /// # Arguments
    /// * `pieces` - The pieces as it finds them.
    /// * `place` - How many bytes of the block are in front of the common
    ///   place.
    ///
    /// # Returns
    /// Its steps.
    ///
    /// # Errors
    /// Fails at a gap.
    fn translate_pieces(
        self,
        pieces: &[Typed],
        place: i64,
    ) -> Result<Function, Gap> {
        let mut translator = self;
        let mut variables = Vec::new();
        for local in 0..translator.source.parameters {
            variables.push(translator.find_variable(local)?);
        }
        let others = translator.blocks.add_label("none");
        let labels =
            pieces.iter().map(|_| translator.blocks.add_label("piece"));
        let labels: Vec<_> = labels.collect();
        let cases = (0..).zip(labels.iter().copied()).collect();
        let text = variables.pop().expect("it has a result");
        let number = Value::Variable(variables[variables.len() - 1]);
        translator.end_block(End::Switch(number, cases, others));
        for (label, piece) in labels.into_iter().zip(pieces) {
            translator.begin_block(label);
            translator.begin_statement(translator.place);
            let address = translator.translate_stored(piece, place)?;
            let values = vec![Value::Constant(1), address];
            translator.end_block(End::Return(values));
        }
        translator.begin_block(others);
        translator.end_block(End::Return(vec![Value::Constant(0); 2]));
        let parameters = variables.into_iter().map(Parameter::Input);
        let parameters = parameters.chain([Parameter::Output(text)]).collect();
        Ok(translator
            .finish_function(vec![NumberType::U8], parameters)
            .0)
    }

    /// Translate a piece in its hidden function.
    ///
    /// # Arguments
    /// * `piece` - The piece as this function finds it.
    /// * `place` - How many bytes of the block are in front of the common
    ///   place.
    ///
    /// # Returns
    /// The address of its characters.
    ///
    /// # Errors
    /// Fails at a gap.
    fn translate_stored(
        &mut self,
        piece: &Typed,
        place: i64,
    ) -> Result<Value, Gap> {
        if is_written(piece) {
            let known = piece.known.clone();
            let target = build_stored(place, known, piece.place);
            let target = self.translate_address(&target, false)?;
            let size = self.checker.get_size(&piece.known.kind);
            self.translate_string(piece, target, Value::Constant(size))?;
            return Ok(target);
        }
        let piece = match &piece.kind {
            TypedKind::FormattedValue(inner, _) => inner,
            _ => piece,
        };
        match piece.known.kind {
            KnownKind::StringAddress => self.translate_value(piece),
            _ => self.translate_address(piece, false),
        }
    }
}

/// Check whether a piece is written when somebody asks for it.
///
/// # Arguments
/// * `piece` - The piece.
///
/// # Returns
/// True for the call that makes a string of a value, and for a string with a
/// width.
fn is_written(piece: &Typed) -> bool {
    match &piece.kind {
        TypedKind::AlignedString(..) => true,
        TypedKind::FormattedValue(inner, _) => {
            matches!(inner.kind, TypedKind::Call(..))
        }
        _ => false,
    }
}

/// Build the type of an address of bytes.
///
/// # Returns
/// `u8*`.
fn build_byte_pointer() -> KnownKind {
    KnownKind::Pointer(Box::new(KnownType::new(KnownKind::U8)))
}

/// Build something that is in the block.
///
/// # Arguments
/// * `offset` - How many bytes are in front of it.
/// * `known` - Its type.
/// * `place` - Where it is in the source.
///
/// # Returns
/// `*(TYPE*)&block[offset]`, for the hidden function.
fn build_stored(offset: i64, known: KnownType, place: Place) -> Typed {
    let block = TypedKind::Name(PARAMETERS[0].to_string(), Some(0));
    let block = Typed::new(block, KnownType::new(build_byte_pointer()), place);
    let index = Typed::from_value(offset, KnownKind::U16, place);
    let byte = TypedKind::Element(Box::new(block), Box::new(index));
    let byte = Typed::new(byte, KnownType::new(KnownKind::U8), place);
    let address = TypedKind::Unary(UnaryOperation::Locate, Box::new(byte));
    let pointer = KnownKind::Pointer(Box::new(known.clone()));
    let address = Typed::new(address, KnownType::new(pointer), place);
    build_followed(address, known)
}

/// Build what an address leads to.
///
/// # Arguments
/// * `address` - The address.
/// * `known` - The type of what is there.
///
/// # Returns
/// `*address`.
fn build_followed(address: Typed, known: KnownType) -> Typed {
    let place = address.place;
    let kind = TypedKind::Unary(UnaryOperation::Follow, Box::new(address));
    Typed::new(kind, known, place)
}

#[cfg(test)]
#[path = "../../tests/unit/lowering/test_pieces.rs"]
mod tests;
