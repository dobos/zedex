//! Addresses: pointers, arrays and everything else that is in memory.
//!
//! Arrays and pointers disappear here. What is left are calculations with
//! addresses, and two steps that use one: *load* and *store*.
//!
//! ```text
//! u8[4][10] table;            t1 = y * 10
//! value = table[y][x];        t2 = &table + t1
//!                             t3 = t2 + x
//!                             value = load u8 at t3
//! ```
//!
//! Each index is multiplied by the size of what it counts: a row of `table`
//! has 10 bytes, and an element has 1, which needs no step. A constant index
//! needs no step either, if it is added to a constant address: the assembler
//! can calculate `&table + 23`. The multiplication is written as it is, also
//! for 8 or 16. How to do it best is not decided here (D218).
//!
//! **Small arrays:** in one with at most 256 bytes, each distance fits into 8
//! bits, and the Z80 calculates faster with them (D220). So the distance is
//! calculated first, and only the last sum has 16 bits. The example above
//! really becomes:
//!
//! ```text
//! t1 = y * 10                 8 bits
//! t2 = t1 + x                 8 bits
//! t3 = (u16)t2
//! t4 = &table + t3
//! value = load u8 at t4
//! ```
//!
//! What is lost above 8 bits on the way does not matter, as only the last
//! distance has to be right.
//!
//! **Which variables are in memory?** All that are global or `static`, all
//! arrays, and local numbers whose address is taken with `&`. All others are
//! variables of the intermediate code, which can be in registers later.
//!
//! What is in memory can change through a pointer without its name in sight.
//! So it is read at once when its turn has come, never later. The same goes
//! for addresses: in `a[i++] += 2`, the address is calculated once, and then
//! used for reading and for writing.

use std::collections::{BTreeMap, BTreeSet};

use super::calls::Wanted;
use super::structures::is_known;
use super::{FRACTIONS, Gap, Translator, name_local};
use crate::checker::checked::{
    CheckedFunction, CheckedKind, CheckedStatement, NewVariable,
};
use crate::checker::scopes::Local;
use crate::checker::typed::{Typed, TypedKind};
use crate::checker::types::KnownKind;
use crate::intermediate::{
    ADDRESS_TYPE, CONSTANT_PRODUCER, Calculation, Data, DataKind, DataPart,
    Item, NumberType, STRING_PRODUCER, StepKind, Value,
};
use crate::target::{CALLBACK_HEAD_SIZE, CALLBACK_SIZE};
use crate::tree::{BinaryOperation, UnaryOperation};

/// How many bytes a small array can have.
const SMALL_SIZE: i64 = 0x100;

/// A memory use says which locals of a function are in memory, although they
/// are no arrays.
#[derive(Default)]
pub(super) struct MemoryUse {
    /// Those whose address is taken.
    located: BTreeSet<usize>,
    /// Those that are always there, with the names of their data. They are
    /// `static`, or a `const` array or struct with a known start value.
    pub statics: BTreeMap<usize, String>,
}

impl MemoryUse {
    /// Find out which locals of a function have to be in memory.
    ///
    /// # Arguments
    /// * `source` - The function.
    ///
    /// # Returns
    /// The locals.
    pub fn find(source: &CheckedFunction) -> Self {
        let mut found = Self::default();
        found.add_statements(source, source.statements);
        found
    }

    /// Add what statements need.
    ///
    /// # Arguments
    /// * `source` - The function.
    /// * `statements` - Some of its statements.
    fn add_statements<'a>(
        &mut self,
        source: &CheckedFunction,
        statements: impl IntoIterator<Item = &'a CheckedStatement>,
    ) {
        for statement in statements {
            if let CheckedKind::Variables(variables) = &statement.kind {
                let variables = variables.iter();
                for new in variables.filter(|n| is_static(n, source.locals)) {
                    let name = name_local(source.locals, new.local);
                    let name = format!("{}.{name}", source.name);
                    self.statics.insert(new.local, name);
                }
            }
            let (statements, values) = statement.kind.list_parts();
            self.add_statements(source, statements);
            for value in values {
                self.add_located(value);
            }
        }
    }

    /// List the variables in statements that are always there.
    ///
    /// # Arguments
    /// * `statements` - The statements.
    ///
    /// # Returns
    /// The variables in the order of the source.
    pub fn list_statics<'a>(
        &self,
        statements: impl IntoIterator<Item = &'a CheckedStatement>,
    ) -> Vec<&'a NewVariable> {
        let mut found = Vec::new();
        for statement in statements {
            if let CheckedKind::Variables(variables) = &statement.kind {
                let variables = variables.iter();
                found.extend(
                    variables.filter(|n| self.statics.contains_key(&n.local)),
                );
            }
            found.extend(self.list_statics(statement.kind.list_parts().0));
        }
        found
    }

    /// Add the locals whose address an expression takes.
    ///
    /// # Arguments
    /// * `value` - The expression.
    fn add_located(&mut self, value: &Typed) {
        if let TypedKind::Unary(UnaryOperation::Locate, place) = &value.kind
            && let TypedKind::Name(_, Some(local)) = place.kind
        {
            self.located.insert(local);
        }
        for part in value.list_parts() {
            self.add_located(part);
        }
    }

    /// Find the data for a local that is always there.
    ///
    /// # Arguments
    /// * `local` - Its place among the locals.
    ///
    /// # Returns
    /// Their name, or nothing if it only exists while the function runs.
    pub fn find_static(&self, local: usize) -> Option<&str> {
        self.statics.get(&local).map(|name| &**name)
    }

    /// Check whether a local is in memory.
    ///
    /// # Arguments
    /// * `local` - Its place among the locals.
    /// * `kind` - Its type.
    ///
    /// # Returns
    /// False if it can be in a register.
    pub fn has_local(&self, local: usize, kind: Option<&KnownKind>) -> bool {
        self.located.contains(&local)
            || self.statics.contains_key(&local)
            || kind.is_some_and(|kind| {
                kind.is_array() || matches!(kind, KnownKind::Structure(_))
            })
    }
}

/// A distance is one step on the way to a part of an array or struct.
enum Distance<'a> {
    /// So many elements, and how many bytes one has.
    Elements(&'a Typed, i64),
    /// So many bytes.
    Bytes(i64),
}

impl Distance<'_> {
    /// Check whether it can be negative.
    ///
    /// # Returns
    /// True for an index of a type with a sign, or a constant below 0.
    fn has_sign(&self) -> bool {
        let Self::Elements(index, _) = self else {
            return false;
        };
        if let Some(number) = index.get_value() {
            return number < 0;
        }
        let known = match &index.kind {
            TypedKind::Convert(inner) if inner.known.has_8_bits() => {
                &inner.known
            }
            _ => &index.known,
        };
        known.get_range().is_none_or(|(least, _)| least < 0)
    }
}

/// Check whether a variable of a function is always there.
///
/// # Arguments
/// * `new` - The variable.
/// * `locals` - All locals of the function.
///
/// # Returns
/// True if it is `static`, or if it would get the same value each time and
/// never changes.
fn is_static(new: &NewVariable, locals: &[Local]) -> bool {
    let known = locals[new.local].known.as_ref();
    new.is_static
        || (known.is_some_and(|known| known.is_read_only())
            && new.value.as_ref().is_some_and(is_known))
}

/// A destination is where an assignment stores its value.
#[derive(Clone, Copy)]
pub(super) enum Destination {
    /// A variable of the intermediate code.
    Variable(usize),
    /// Memory, with the type of what is there and its address.
    Memory(NumberType, Value),
}

impl Translator<'_> {
    /// Find where an assignment stores its value.
    ///
    /// # Arguments
    /// * `changed` - What stands in front of the `=`.
    /// * `next` - What is calculated before the value is stored, if there is
    ///   something. It can change a pointer in the address, which is saved
    ///   then.
    ///
    /// # Returns
    /// The destination. Its address is calculated.
    ///
    /// # Errors
    /// Fails at a gap.
    pub(super) fn find_destination(
        &mut self,
        changed: &Typed,
        next: Option<&Typed>,
    ) -> Result<Destination, Gap> {
        if let TypedKind::Name(_, Some(local)) = changed.kind
            && !self.is_in_memory(local)
        {
            return self.find_variable(local).map(Destination::Variable);
        }
        let kind = self.find_type(&changed.known.kind)?;
        let mut address = self.translate_address(changed, false)?;
        if let Some(next) = next {
            address = self.save_value(address, next);
        }
        Ok(Destination::Memory(kind, address))
    }

    /// Check whether a local is in memory.
    ///
    /// # Arguments
    /// * `local` - Its place among the locals.
    ///
    /// # Returns
    /// False if it is a variable of the intermediate code.
    pub(super) fn is_in_memory(&self, local: usize) -> bool {
        let known = self.source.locals[local].known.as_ref();
        self.memory.has_local(local, known.map(|known| &known.kind))
    }

    /// Translate the address of something in memory.
    ///
    /// # Arguments
    /// * `value` - What is there.
    /// * `is_located` - Whether only the address is wanted. It can be the one
    ///   behind the last element then.
    ///
    /// # Returns
    /// The address. A pointer of the source can still change.
    ///
    /// # Errors
    /// Fails at a gap.
    pub(super) fn translate_address(
        &mut self,
        value: &Typed,
        is_located: bool,
    ) -> Result<Value, Gap> {
        match &value.kind {
            // The parameter is the address itself, and never changes.
            TypedKind::Name(_, Some(local))
                if self.is_address_parameter(*local) =>
            {
                self.find_variable(*local).map(Value::Variable)
            }
            TypedKind::Name(_, Some(local)) => {
                Ok(Value::Address(self.find_local_item(*local), 0))
            }
            TypedKind::Name(name, None) => {
                let size = self.checker.get_size(&value.known.kind);
                Ok(Value::Address(self.find_item(name, size, false), 0))
            }
            TypedKind::StringConstant(characters) => {
                Ok(self.add_string(characters))
            }
            TypedKind::Unary(UnaryOperation::Follow, address) => {
                self.translate_value(address)
            }
            TypedKind::Element(array, index) => {
                let found = self.translate_small(value, is_located)?;
                if let Some(address) = found {
                    return Ok(address);
                }
                let base = match array.known.kind {
                    KnownKind::Pointer(_) => self.translate_value(array)?,
                    _ => self.translate_address(array, is_located)?,
                };
                let base = self.save_value(base, index);
                let index = self.translate_value(index)?;
                let size = self.checker.get_size(&value.known.kind);
                let add = BinaryOperation::Add;
                let sum = self.build_sum(add, base, index, size);
                Ok(self.add_calculation(ADDRESS_TYPE, sum))
            }
            TypedKind::Field(structure, name) => {
                let found = self.translate_small(value, is_located)?;
                if let Some(address) = found {
                    return Ok(address);
                }
                let base = self.translate_address(structure, is_located)?;
                let kind = &structure.known.kind;
                let offset = self.checker.get_offset(kind, name);
                Ok(self.add_distance(base, offset))
            }
            // A struct is a value, too. Its address stands for it.
            TypedKind::Assign(operation, changed, new) => {
                self.translate_copy(*operation, changed, new)
            }
            TypedKind::Concatenation(_) => {
                self.translate_hidden_string(value, &value.known.kind)
            }
            TypedKind::Copy(text) => {
                self.translate_hidden_string(text, &value.known.kind)
            }
            TypedKind::Conditional(condition, yes, no) => {
                self.translate_structure_choice(condition, yes, no)
            }
            TypedKind::Call(..) => {
                let size = self.checker.get_size(&value.known.kind);
                let address = self.add_temporary_item(size);
                let wanted = match value.known.kind {
                    KnownKind::String(_) => Wanted::String(
                        address,
                        Value::Constant(size),
                        [None; 2],
                    ),
                    _ => Wanted::Bytes(address),
                };
                self.translate_call(value, wanted)
            }
            _ => Err(self.build_gap(FRACTIONS)),
        }
    }

    /// Check whether a local is a parameter that comes as an address.
    ///
    /// # Arguments
    /// * `local` - Its place among the locals.
    ///
    /// # Returns
    /// True for an array, and for a struct with `in`.
    pub(super) fn is_address_parameter(&self, local: usize) -> bool {
        let found = &self.source.locals[local];
        let known = found.known.as_ref();
        local < self.source.parameters
            && (known.is_some_and(|k| k.kind.is_array())
                || (found.word == "in" && self.is_structure(local)))
    }

    /// Check whether a local is a buffer for a string.
    ///
    /// # Arguments
    /// * `local` - Its place among the locals.
    ///
    /// # Returns
    /// True for a `str`. For a parameter, a second one has its size.
    pub(super) fn is_string(&self, local: usize) -> bool {
        let known = self.source.locals[local].known.as_ref();
        known.is_some_and(|k| matches!(k.kind, KnownKind::String(_)))
    }

    /// Check whether a local is a struct.
    ///
    /// # Arguments
    /// * `local` - Its place among the locals.
    ///
    /// # Returns
    /// True if it is.
    pub(super) fn is_structure(&self, local: usize) -> bool {
        let known = self.source.locals[local].known.as_ref();
        known.is_some_and(|k| matches!(k.kind, KnownKind::Structure(_)))
    }

    /// Get the type of what is at a destination.
    ///
    /// # Arguments
    /// * `destination` - The destination.
    ///
    /// # Returns
    /// Its type.
    pub(super) fn get_destination_type(
        &self,
        destination: Destination,
    ) -> NumberType {
        match destination {
            Destination::Variable(variable) => self.variables[variable].kind,
            Destination::Memory(kind, _) => kind,
        }
    }

    /// Translate the address of an element in a small array.
    ///
    /// # Arguments
    /// * `value` - The element, or a row of a larger array.
    /// * `is_located` - Whether only the address is wanted.
    ///
    /// # Returns
    /// The address. Nothing if the array is too large, or if there is nothing
    /// to calculate but the last sum.
    ///
    /// # Errors
    /// Fails at a gap.
    fn translate_small(
        &mut self,
        value: &Typed,
        is_located: bool,
    ) -> Result<Option<Value>, Gap> {
        // The distance behind the last element has to fit, too, if needed.
        let limit = SMALL_SIZE - i64::from(is_located);
        let Some((whole, parts)) = self.list_distances(value, limit) else {
            return Ok(None);
        };
        let variables = parts.iter().filter_map(|part| match part {
            Distance::Elements(index, size) => {
                index.get_value().is_none().then_some(*size)
            }
            Distance::Bytes(_) => None,
        });
        let is_simple = match variables.clone().count() {
            0 => true,
            1 => variables.clone().all(|size| size == 1),
            _ => false,
        };
        if is_simple {
            return Ok(None);
        }
        let mut base = self.translate_address(whole, is_located)?;
        // Without signs, no part of the distance is larger than all of it. So
        // the constant ones can go to a constant address.
        let is_folded = !matches!(base, Value::Variable(_))
            && parts.iter().all(|part| !part.has_sign());
        let mut distance = Value::Constant(0);
        for part in parts {
            let (index, size) = match part {
                Distance::Elements(index, size) => match index.get_value() {
                    Some(number) => (Err(number), size),
                    None => (Ok(index), size),
                },
                Distance::Bytes(number) => (Err(number), 1),
            };
            let index = match index {
                Err(number) if is_folded => {
                    base = self.add_distance(base, number * size);
                    continue;
                }
                Err(number) => {
                    Value::Constant(NumberType::U8.convert_value(number))
                }
                Ok(index) => {
                    base = self.save_value(base, index);
                    distance = self.save_value(distance, index);
                    self.translate_byte(index)?
                }
            };
            let part = self.build_byte(BinaryOperation::Multiply, index, size);
            distance = match distance {
                Value::Constant(number) => {
                    self.build_byte(BinaryOperation::Add, part, number)
                }
                _ => match part {
                    Value::Constant(number) => {
                        self.build_byte(BinaryOperation::Add, distance, number)
                    }
                    _ => {
                        let sum = Calculation::Binary(
                            NumberType::U8,
                            BinaryOperation::Add,
                            distance,
                            part,
                        );
                        self.add_calculation(NumberType::U8, sum)
                    }
                },
            };
        }
        if !matches!(distance, Value::Constant(_)) {
            let wide = Calculation::Convert(distance);
            distance = self.add_calculation(ADDRESS_TYPE, wide);
        }
        let sum = self.build_sum(BinaryOperation::Add, base, distance, 1);
        Ok(Some(self.add_calculation(ADDRESS_TYPE, sum)))
    }

    /// List how to get from the beginning of something small to a part of it.
    ///
    /// # Arguments
    /// * `value` - The part, such as `balls[i].speed[1]`.
    /// * `limit` - How many bytes the whole can have.
    ///
    /// # Returns
    /// The largest array or struct around the part that is small enough,
    /// here `balls` or else `balls[i].speed`, and the distances from there on.
    /// Nothing if there is none.
    ///
    /// # Details
    /// A row of a larger array is never taken alone: `rows[y][x - 1]` can be in
    /// the row before.
    fn list_distances<'b>(
        &self,
        value: &'b Typed,
        limit: i64,
    ) -> Option<(&'b Typed, Vec<Distance<'b>>)> {
        let mut whole = value;
        let mut parts = Vec::new();
        let mut found = None;
        loop {
            let is_row = match &whole.kind {
                TypedKind::Element(outer, index)
                    if outer.known.kind.is_array() =>
                {
                    let size = self.checker.get_size(&whole.known.kind);
                    parts.push(Distance::Elements(index, size));
                    whole = outer;
                    matches!(&whole.kind, TypedKind::Element(outer, _)
                        if outer.known.kind.is_array())
                }
                TypedKind::Field(outer, name) => {
                    let kind = &outer.known.kind;
                    let offset = self.checker.get_offset(kind, name);
                    parts.push(Distance::Bytes(offset));
                    whole = outer;
                    false
                }
                _ => break,
            };
            let size = self.checker.get_size(&whole.known.kind);
            if size > limit || size == 0 {
                break;
            }
            if !is_row {
                found = Some((whole, parts.len()));
            }
        }
        let (whole, count) = found?;
        parts.truncate(count);
        parts.reverse();
        Some((whole, parts))
    }

    /// Translate the lower 8 bits of an index.
    ///
    /// # Arguments
    /// * `index` - The index. The checker has made 16 bits of it.
    ///
    /// # Returns
    /// The value. If it had 8 bits before, nothing is converted.
    ///
    /// # Errors
    /// Fails at a gap.
    fn translate_byte(&mut self, index: &Typed) -> Result<Value, Gap> {
        if let TypedKind::Convert(inner) = &index.kind
            && inner.known.has_8_bits()
        {
            return self.translate_value(inner);
        }
        Ok(match self.translate_value(index)? {
            Value::Constant(number) => {
                Value::Constant(NumberType::U8.convert_value(number))
            }
            value => {
                let byte = Calculation::Convert(value);
                self.add_calculation(NumberType::U8, byte)
            }
        })
    }

    /// Build a sum or product with 8 bits, if it needs a step.
    ///
    /// # Arguments
    /// * `operation` - `+` or `*`.
    /// * `value` - The first value.
    /// * `number` - The second one.
    ///
    /// # Returns
    /// The result.
    fn build_byte(
        &mut self,
        operation: BinaryOperation,
        value: Value,
        number: i64,
    ) -> Value {
        let is_sum = operation == BinaryOperation::Add;
        if number == i64::from(!is_sum) {
            return value;
        }
        let kind = NumberType::U8;
        if let Value::Constant(first) = value {
            let result = if is_sum {
                first + number
            } else {
                first * number
            };
            return Value::Constant(kind.convert_value(result));
        }
        let number = Value::Constant(kind.convert_value(number));
        let result = Calculation::Binary(kind, operation, value, number);
        self.add_calculation(kind, result)
    }

    /// Build the sum of an address and a number of elements.
    ///
    /// # Arguments
    /// * `operation` - `+` or `-`.
    /// * `base` - The address.
    /// * `index` - How many elements to go on.
    /// * `size` - How many bytes one has.
    ///
    /// # Returns
    /// The last operation. A multiplication before it has a step already.
    ///
    /// # Details
    /// An index can have a sign. The lower 16 bits of a sum or product are the
    /// same with and without one, so it is not converted.
    pub(super) fn build_sum(
        &mut self,
        operation: BinaryOperation,
        base: Value,
        index: Value,
        size: i64,
    ) -> Calculation {
        let Value::Constant(number) = index else {
            let mut distance = index;
            if size != 1 {
                let size = Value::Constant(size);
                let product = Calculation::Binary(
                    ADDRESS_TYPE,
                    BinaryOperation::Multiply,
                    index,
                    size,
                );
                distance = self.add_calculation(ADDRESS_TYPE, product);
            }
            return Calculation::Binary(
                ADDRESS_TYPE,
                operation,
                base,
                distance,
            );
        };
        let distance = if operation == BinaryOperation::Subtract {
            -number * size
        } else {
            number * size
        };
        match base {
            _ if distance == 0 => Calculation::Copy(base),
            Value::Constant(address) => {
                let address = ADDRESS_TYPE.convert_value(address + distance);
                Calculation::Copy(Value::Constant(address))
            }
            Value::Address(item, first) => {
                Calculation::Copy(Value::Address(item, first + distance))
            }
            Value::Variable(_) => {
                let sign = if distance < 0 {
                    BinaryOperation::Subtract
                } else {
                    BinaryOperation::Add
                };
                let distance = ADDRESS_TYPE.convert_value(distance.abs());
                let distance = Value::Constant(distance);
                Calculation::Binary(ADDRESS_TYPE, sign, base, distance)
            }
        }
    }

    /// Translate `+` or `-` with at least one address.
    ///
    /// # Arguments
    /// * `operation` - The operation.
    /// * `left` - The first side.
    /// * `right` - The second side.
    ///
    /// # Returns
    /// The last operation.
    ///
    /// # Errors
    /// Fails at a gap.
    pub(super) fn translate_pointer_sum(
        &mut self,
        operation: BinaryOperation,
        left: &Typed,
        right: &Typed,
    ) -> Result<Calculation, Gap> {
        let (_, first, second) = self.translate_sides(left, right)?;
        let size = self.get_step_size(left).or(self.get_step_size(right));
        let size = size.unwrap_or(1);
        if !left.known.is_pointer() {
            return Ok(self.build_sum(operation, second, first, size));
        }
        if !right.known.is_pointer() {
            return Ok(self.build_sum(operation, first, second, size));
        }
        // How many elements are between two addresses?
        let kind = NumberType::I16;
        let bytes = Calculation::Binary(kind, operation, first, second);
        if size == 1 {
            return Ok(bytes);
        }
        let bytes = self.add_calculation(kind, bytes);
        // Nothing is left over, so bits can go away without rounding.
        let (operation, number) = if size.count_ones() == 1 {
            let bits = i64::from(size.trailing_zeros());
            (BinaryOperation::ShiftRight, bits)
        } else {
            (BinaryOperation::Divide, size)
        };
        let number = Value::Constant(number);
        Ok(Calculation::Binary(kind, operation, bytes, number))
    }

    /// Get how far a pointer moves if it is changed by 1.
    ///
    /// # Arguments
    /// * `value` - The pointer.
    ///
    /// # Returns
    /// The size of what it points to, or nothing if it is no pointer.
    pub(super) fn get_step_size(&self, value: &Typed) -> Option<i64> {
        match &value.known.kind {
            KnownKind::Pointer(target) => {
                Some(self.checker.get_size(&target.kind))
            }
            _ => None,
        }
    }

    /// Add a new variable with the result of a calculation.
    ///
    /// # Arguments
    /// * `kind` - Its type.
    /// * `calculation` - The calculation.
    ///
    /// # Returns
    /// Where the result is. If it is known already, no variable is needed.
    pub(super) fn add_calculation(
        &mut self,
        kind: NumberType,
        calculation: Calculation,
    ) -> Value {
        if let Calculation::Copy(value) = calculation {
            return value;
        }
        let result = self.add_temporary(kind);
        self.add_step(result, calculation);
        Value::Variable(result)
    }

    /// Store a value in memory.
    ///
    /// # Arguments
    /// * `kind` - Its type.
    /// * `address` - Where to store it.
    /// * `value` - The value.
    pub(super) fn store_value(
        &mut self,
        kind: NumberType,
        address: Value,
        value: Value,
    ) {
        self.add_step_kind(StepKind::Store(kind, address, value));
    }

    /// Find the item for a local that is in memory.
    ///
    /// # Arguments
    /// * `local` - Its place among the locals.
    ///
    /// # Returns
    /// The item.
    pub(super) fn find_local_item(&mut self, local: usize) -> usize {
        let known = self.source.locals[local].known.as_ref();
        let size = known.map_or(0, |known| self.checker.get_size(&known.kind));
        match self.memory.statics.get(&local) {
            Some(name) => self.find_item(name, size, false),
            None => {
                let name = name_local(self.source.locals, local);
                self.find_item(&name, size, true)
            }
        }
    }

    /// Find an item of the function, or add it.
    ///
    /// # Arguments
    /// * `name` - Its name.
    /// * `size` - How many bytes it has.
    /// * `is_local` - Whether it only exists while the function runs. A local
    ///   one can have the name of a global one.
    ///
    /// # Returns
    /// The item.
    pub(super) fn find_item(
        &mut self,
        name: &str,
        size: i64,
        is_local: bool,
    ) -> usize {
        let mut items = self.items.iter();
        let found = items
            .position(|item| item.name == name && item.is_local == is_local);
        found.unwrap_or_else(|| {
            self.items.push(Item {
                name: name.to_string(),
                size,
                is_local,
                is_temporary: false,
                previous: None,
            });
            self.items.len() - 1
        })
    }

    /// Add data for a string.
    ///
    /// # Arguments
    /// * `characters` - Its characters, without the 0 at the end.
    ///
    /// # Returns
    /// Its address.
    pub(super) fn add_string(&mut self, characters: &[u8]) -> Value {
        self.add_string_behind(characters, None)
    }

    /// Add data for a string that a function can ask for.
    ///
    /// # Arguments
    /// * `characters` - Its characters, without the 0 at the end.
    ///
    /// # Returns
    /// The address of the code in front of the characters.
    pub(super) fn add_string_callback(&mut self, characters: &[u8]) -> Value {
        let head = DataPart::Callback(CONSTANT_PRODUCER.to_string());
        self.add_string_behind(characters, Some(head))
    }

    /// Add a callback for a string that is always at the same address, or find
    /// the one that is there already.
    ///
    /// # Arguments
    /// * `name` - The data with the string.
    /// * `distance` - How many bytes are in front of it there.
    ///
    /// # Returns
    /// The address of the callback.
    pub(super) fn add_fixed_callback(
        &mut self,
        name: &str,
        distance: i64,
    ) -> Value {
        let function = STRING_PRODUCER.to_string();
        let part = DataPart::Jump(function, name.to_string(), distance);
        let parts = Some(vec![part]);
        let location = self.locate_constant();
        let data = self.data.iter().flatten();
        let found = data.clone().find(|data| {
            data.parts == parts && data.location.placement == location.placement
        });
        let name = match found {
            Some(data) => data.name.clone(),
            None => {
                // No name of the source has a number behind a point here.
                let found = data.filter(|d| d.name.starts_with("callback."));
                let name = format!("callback.{}", found.count() + 1);
                self.data.push(Ok(Data {
                    name: name.clone(),
                    size: CALLBACK_SIZE,
                    location,
                    kind: DataKind::Constant,
                    parts,
                }));
                name
            }
        };
        Value::Address(self.find_item(&name, CALLBACK_SIZE, false), 0)
    }

    /// Add data for a string, with or without something in front of it.
    ///
    /// # Arguments
    /// * `characters` - Its characters, without the 0 at the end.
    /// * `head` - The code in front of them, if there is some.
    ///
    /// # Returns
    /// The address of the first byte.
    fn add_string_behind(
        &mut self,
        characters: &[u8],
        head: Option<DataPart>,
    ) -> Value {
        // No name of the source ends with a number behind a point, except for
        // a second static variable with the same name.
        let count = self.data.iter().flatten();
        let count = count.filter(|data| data.name.starts_with("string."));
        let name = format!("string.{}", count.count() + 1);
        let mut size = characters.len() as i64 + 1;
        if head.is_some() {
            size += CALLBACK_HEAD_SIZE;
        }
        let mut parts: Vec<_> = head.into_iter().collect();
        parts.push(DataPart::String(characters.to_vec()));
        parts.push(DataPart::Zeros(1));
        let location = self.locate_constant();
        self.data.push(Ok(Data {
            name: name.clone(),
            size,
            location,
            kind: DataKind::Constant,
            parts: Some(parts),
        }));
        Value::Address(self.find_item(&name, size, false), 0)
    }
}

#[cfg(test)]
#[path = "../../tests/unit/lowering/test_addresses.rs"]
mod tests;
