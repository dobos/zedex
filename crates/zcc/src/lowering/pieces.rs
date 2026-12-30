//! A string that is given piece by piece, without a buffer.
//!
//! `print($"{name}: {n}!")` only gets the address of a function, and asks it
//! for piece 0, piece 1 and so on. The checker has decided that this is
//! possible (`checker::strings::pieces`). There are two parts.
//!
//! **A block in the frame of the caller** has all that is not known when
//! compiling. It is filled from left to right before the call, and exists until
//! the statement ends:
//!
//! ```text
//! +0   LD HL,block            the code that is called, 6 bytes
//!      JP print_line.1.pieces
//! +6   address of name        a string: its address
//! +8   n                      a number: its value
//! +10  6 bytes                one place for the characters of all numbers
//! ```
//!
//! A single character has a 0 behind it, so it is a string in the block. A
//! constant, or a variable outside of functions, has an address that never
//! changes. It needs nothing here.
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
//! result, so a number always fits, and there are never stars.
//!
//! In GCC, the code in the block is known as a *trampoline*. It leads to nested
//! functions there, and to a hidden one here.

use super::blocks::Blocks;
use super::{Gap, Translator};
use crate::checker::typed::{Typed, TypedKind};
use crate::checker::types::KnownKind;
use crate::intermediate::{
    ADDRESS_TYPE, Calculation, Call, CallArgument, Called, Convention, End,
    Function, Item, Location, NumberType, Parameter, Route, Step, StepKind,
    Value, Variable,
};
use crate::messages::Place;
use crate::target::CALLBACK_SIZE;
use crate::tree::BinaryOperation;

/// The variables that each hidden function begins with: the address of the
/// block, the number of the piece, and the address of its characters.
const PARAMETERS: [(&str, NumberType); 3] = [
    ("block", ADDRESS_TYPE),
    ("number", NumberType::U8),
    ("text", ADDRESS_TYPE),
];

/// The variable with the address of the block.
const BLOCK: Value = Value::Variable(0);
/// The variable with the number of the piece.
const NUMBER: Value = Value::Variable(1);

/// A source says where a hidden function finds the characters of a piece.
enum Source {
    /// At this place, with a distance in bytes. It is outside of all frames.
    Fixed(Item, i64),
    /// The block has their address here.
    Address(i64),
    /// The block has the characters here.
    Characters(i64),
    /// A function makes them of a number.
    Number(Number),
}

/// A number is a piece whose characters are not there yet.
struct Number {
    /// Where the block has it.
    offset: i64,
    /// Its type.
    kind: NumberType,
    /// The function that makes a string of it.
    function: String,
    /// What this gets behind the number: the values of its format.
    others: Vec<(Value, NumberType)>,
    /// How many bytes its result can have.
    size: i64,
    /// What the source says about its calls.
    convention: Convention,
}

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
        let block = self.add_temporary_item(CALLBACK_SIZE);
        let mut sources = Vec::new();
        for piece in pieces {
            sources.push(self.store_piece(piece, block)?);
        }
        let sizes = sources.iter().map(|source| match source {
            Source::Number(number) => number.size,
            _ => 0,
        });
        // It is the last one, so its size does not matter to the others.
        let size = sizes.max().unwrap_or(0);
        let place = self.add_bytes(block, size);
        // No name of the source has a number behind the first point.
        let count = self.hidden.len() + 1;
        let name = format!("{}.{count}.pieces", self.source.name);
        let location = self.locate_constant();
        let function = build_function(name.clone(), location, sources, place);
        self.hidden.push(function);
        self.add_step_kind(StepKind::Callback(name, block, block));
        Ok(block)
    }

    /// Store what a hidden function needs for a piece.
    ///
    /// # Arguments
    /// * `piece` - The piece.
    /// * `block` - The address of the block.
    ///
    /// # Returns
    /// Where the function finds it.
    ///
    /// # Errors
    /// Fails at a gap.
    fn store_piece(
        &mut self,
        piece: &Typed,
        block: Value,
    ) -> Result<Source, Gap> {
        let inner = match &piece.kind {
            TypedKind::FormattedValue(inner, _) => &**inner,
            _ => piece,
        };
        let address = match (&inner.kind, &inner.known.kind) {
            (TypedKind::StringConstant(characters), _) => {
                self.add_string(characters)
            }
            (TypedKind::Call(name, values, _), KnownKind::String(_)) => {
                return self.store_number(name, values, inner, block);
            }
            (_, KnownKind::Char) => {
                let value = self.translate_value(inner)?;
                let offset = self.store_in_block(block, NumberType::U8, value);
                let end = Value::Constant(0);
                self.store_in_block(block, NumberType::U8, end);
                return Ok(Source::Characters(offset));
            }
            (_, KnownKind::String(_)) => {
                self.translate_address(inner, false)?
            }
            _ => self.translate_value(inner)?,
        };
        if let Value::Address(item, distance) = address
            && !self.items[item].is_local
        {
            return Ok(Source::Fixed(self.items[item].clone(), distance));
        }
        let offset = self.store_in_block(block, ADDRESS_TYPE, address);
        Ok(Source::Address(offset))
    }

    /// Store a number that becomes a string later.
    ///
    /// # Arguments
    /// * `name` - The function that makes the string.
    /// * `values` - What it gets: the number, and constants for the format.
    /// * `call` - Its call.
    /// * `block` - The address of the block.
    ///
    /// # Returns
    /// Where the hidden function finds it.
    ///
    /// # Errors
    /// Fails at a gap.
    fn store_number(
        &mut self,
        name: &str,
        values: &[Typed],
        call: &Typed,
        block: Value,
    ) -> Result<Source, Gap> {
        let kind = self.find_type(&values[0].known.kind)?;
        let value = self.translate_value(&values[0])?;
        let offset = self.store_in_block(block, kind, value);
        let mut others = Vec::new();
        for other in &values[1..] {
            let kind = self.find_type(&other.known.kind)?;
            others.push((self.translate_value(other)?, kind));
        }
        Ok(Source::Number(Number {
            offset,
            kind,
            function: name.to_string(),
            others,
            size: self.checker.get_size(&call.known.kind),
            convention: self.checker.find_convention(name),
        }))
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
}

/// Build the function that finds the pieces of one string.
///
/// # Arguments
/// * `name` - Its name.
/// * `location` - Where it goes, and where the string is in the source.
/// * `sources` - Where it finds each piece.
/// * `place` - How many bytes of the block are in front of the place for
///   numbers.
///
/// # Returns
/// The function.
fn build_function(
    name: String,
    location: Location,
    sources: Vec<Source>,
    place: i64,
) -> Function {
    let mut writer = PieceWriter {
        place: location.place,
        variables: vec![],
        items: vec![],
        blocks: Blocks::new(),
    };
    for (name, kind) in PARAMETERS {
        writer.add_variable(name.to_string(), kind, false);
    }
    let others = writer.blocks.add_label("none");
    let labels: Vec<_> = sources
        .iter()
        .map(|_| writer.blocks.add_label("piece"))
        .collect();
    let cases = (0..).zip(labels.iter().copied()).collect();
    writer.end_block(End::Switch(NUMBER, cases, others));
    for (label, source) in labels.into_iter().zip(sources) {
        writer.blocks.begin_block(label, location.place);
        let address = writer.find_piece(source, place);
        writer.end_block(End::Return(vec![Value::Constant(1), address]));
    }
    writer.blocks.begin_block(others, location.place);
    writer.end_block(End::Return(vec![Value::Constant(0); 2]));
    Function {
        name,
        location,
        is_naked: false,
        is_interrupt: false,
        convention: Convention {
            arguments: vec![Route::Usual; 2],
            results: vec![Route::Usual; 2],
            changes: None,
        },
        results: vec![NumberType::U8],
        parameters: vec![
            Parameter::Input(0),
            Parameter::Input(1),
            Parameter::Output(2),
        ],
        variables: writer.variables,
        items: writer.items,
        blocks: writer.blocks.finish(),
        locals: vec![],
    }
}

/// A piece writer writes the steps of a hidden function.
struct PieceWriter {
    /// Where the string is in the source.
    place: Place,
    variables: Vec<Variable>,
    items: Vec<Item>,
    blocks: Blocks,
}

impl PieceWriter {
    /// Write the steps that find the characters of a piece.
    ///
    /// # Arguments
    /// * `source` - Where they are.
    /// * `place` - How many bytes of the block are in front of the place for
    ///   numbers.
    ///
    /// # Returns
    /// Their address.
    fn find_piece(&mut self, source: Source, place: i64) -> Value {
        match source {
            Source::Fixed(item, distance) => {
                let mut items = self.items.iter();
                let known = items.position(|other| other.name == item.name);
                let index = known.unwrap_or_else(|| {
                    self.items.push(item);
                    self.items.len() - 1
                });
                Value::Address(index, distance)
            }
            Source::Address(offset) => self.load_value(ADDRESS_TYPE, offset),
            Source::Characters(offset) => self.find_address(offset),
            Source::Number(number) => {
                let value = self.load_value(number.kind, number.offset);
                let address = self.find_address(place);
                self.call_function(number, value, address);
                address
            }
        }
    }

    /// Write the call that makes a string of a number.
    ///
    /// # Arguments
    /// * `number` - What is known about it.
    /// * `value` - Its value.
    /// * `address` - Where the string goes.
    fn call_function(&mut self, number: Number, value: Value, address: Value) {
        let mut values = vec![
            (address, ADDRESS_TYPE),
            (Value::Constant(number.size), NumberType::U8),
            (value, number.kind),
        ];
        values.extend(number.others);
        let (values, argument_types): (Vec<_>, Vec<_>) =
            values.into_iter().unzip();
        self.add_step(StepKind::Call(Call {
            function: Called::Function(number.function),
            arguments: values.into_iter().map(CallArgument::Value).collect(),
            argument_types,
            results: vec![None; 2],
            result_types: vec![ADDRESS_TYPE, NumberType::U8],
            convention: number.convention,
            trailing: vec![],
        }));
    }

    /// Write the step that finds a place in the block.
    ///
    /// # Arguments
    /// * `offset` - How many bytes are in front of it.
    ///
    /// # Returns
    /// The variable with its address.
    fn find_address(&mut self, offset: i64) -> Value {
        let add = BinaryOperation::Add;
        let offset = Value::Constant(offset);
        let sum = Calculation::Binary(ADDRESS_TYPE, add, BLOCK, offset);
        self.add_calculation(ADDRESS_TYPE, sum)
    }

    /// Write the steps that load a value from the block.
    ///
    /// # Arguments
    /// * `kind` - Its type.
    /// * `offset` - How many bytes are in front of it.
    ///
    /// # Returns
    /// The variable with the value.
    fn load_value(&mut self, kind: NumberType, offset: i64) -> Value {
        let address = self.find_address(offset);
        self.add_calculation(kind, Calculation::Load(address))
    }

    /// Write a calculation with a new variable for its result.
    ///
    /// # Arguments
    /// * `kind` - The type of the result.
    /// * `calculation` - The calculation.
    ///
    /// # Returns
    /// The variable.
    fn add_calculation(
        &mut self,
        kind: NumberType,
        calculation: Calculation,
    ) -> Value {
        let count = self.variables.len() - PARAMETERS.len() + 1;
        let result = self.add_variable(format!("t{count}"), kind, true);
        self.add_step(StepKind::Calculate(result, calculation));
        Value::Variable(result)
    }

    /// Add a variable.
    ///
    /// # Arguments
    /// * `name` - Its name.
    /// * `kind` - Its type.
    /// * `is_temporary` - Whether it is only the result of a step.
    ///
    /// # Returns
    /// Its place on the list.
    fn add_variable(
        &mut self,
        name: String,
        kind: NumberType,
        is_temporary: bool,
    ) -> usize {
        self.variables.push(Variable {
            name,
            kind,
            is_temporary,
        });
        self.variables.len() - 1
    }

    /// Add a step.
    ///
    /// # Arguments
    /// * `kind` - What it does.
    fn add_step(&mut self, kind: StepKind) {
        let place = self.place;
        self.blocks.add_step(Step { kind, place });
    }

    /// End the open block.
    ///
    /// # Arguments
    /// * `end` - How the function goes on.
    fn end_block(&mut self, end: End) {
        self.blocks.end_block(end, self.place);
    }
}

#[cfg(test)]
#[path = "../../tests/unit/lowering/test_pieces.rs"]
mod tests;
