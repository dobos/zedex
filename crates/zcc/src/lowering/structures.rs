//! Structs as a whole, and start values with several parts.
//!
//! A field is only an address and a distance, as in `addresses`. What is new
//! here are values that are larger than a number. No variable of the
//! intermediate code can have one, so a struct is always in memory, and its
//! *address* stands for it:
//!
//! ```text
//! first = second;             copy 6 bytes from &second to &first
//! ```
//!
//! This stays one step, as the target knows best how to copy (as D216 for
//! `switch`).
//!
//! **Start values of arrays and structs in a function** are needed each time
//! the function comes by. There are three ways:
//!
//! | Start value | What happens |
//! |---|---|
//! | Known, and the variable is `const` | It is data, like a `static` one |
//! | Known, but the variable can change | It is data, and copied from there |
//! | Calculated, as `{ x, x + 1 }` | Each part is stored on its own |
//!
//! What is missing in a list is 0. That is one step, too: `clear 5 bytes`.
//!
//! **Read first, then write:** in `a = { a.y, a.x };`, the second part must not
//! see what the first one has stored. So all parts are calculated before the
//! first is stored. If one of them is a struct, the whole is put together at
//! another place and then copied. The same goes for `return { a.y, a.x };`, as
//! the result can go to the place of `a`. A new variable needs none of this.

use super::calls::Wanted;
use super::{Gap, Translator, WRITTEN_TEXTS};
use crate::checker::texts::get_text_call;
use crate::checker::typed::{Typed, TypedKind};
use crate::checker::types::KnownKind;
use crate::intermediate::{
    ADDRESS_TYPE, Calculation, Data, DataKind, DataPart, End, NumberType,
    StepKind, Value,
};
use crate::tree::BinaryOperation;

/// Check whether a start value is known when compiling.
///
/// # Arguments
/// * `value` - The value.
///
/// # Returns
/// True for numbers, texts, addresses of texts and functions, and lists of
/// them. Addresses
/// of variables do not count here, they only cost one step.
pub(super) fn is_known(value: &Typed) -> bool {
    match &value.kind {
        TypedKind::Constant(_)
        | TypedKind::Text(_)
        | TypedKind::Function(_) => true,
        TypedKind::Convert(inner) => {
            matches!(inner.kind, TypedKind::Text(_) | TypedKind::Function(_))
        }
        TypedKind::List(values) => values.iter().all(is_known),
        _ => false,
    }
}

/// A number part is a piece of a list that has only numbers.
enum NumberPart<'a> {
    /// How many bytes are in front of it, its type, and the number.
    Number(i64, NumberType, &'a Typed),
    /// How many bytes are in front of it, and how many there are. All are 0.
    Zeros(i64, i64),
}

impl Translator<'_> {
    /// Translate an assignment of a whole struct or text.
    ///
    /// # Arguments
    /// * `changed` - What stands in front of the `=`.
    /// * `new` - What stands behind it.
    ///
    /// # Returns
    /// The address of what was changed, which now has the value.
    ///
    /// # Errors
    /// Fails at a gap.
    pub(super) fn translate_copy(
        &mut self,
        changed: &Typed,
        new: &Typed,
    ) -> Result<Value, Gap> {
        let target = self.translate_address(changed, false)?;
        let target = self.save_value(target, new);
        if let KnownKind::Text(_) = changed.known.kind {
            let size = self.find_text_size(changed);
            self.translate_whole_text(new, target, size)?;
        } else {
            self.translate_whole(new, &changed.known.kind, target)?;
        }
        Ok(target)
    }

    /// Write a text to a place.
    ///
    /// # Arguments
    /// * `value` - The text.
    /// * `target` - The address where it goes.
    /// * `size` - How many bytes are there.
    ///
    /// # Errors
    /// Fails for all but the result of a function, which writes it itself.
    pub(super) fn translate_text(
        &mut self,
        value: &Typed,
        target: Value,
        size: Value,
    ) -> Result<(), Gap> {
        let Some(call) = get_text_call(value) else {
            return Err(self.build_gap(WRITTEN_TEXTS));
        };
        self.translate_call(call, Wanted::Text(target, size))?;
        Ok(())
    }

    /// Write a text where something can be that it is made from.
    ///
    /// # Arguments
    /// * `value` - The text.
    /// * `target` - The address where it goes.
    /// * `size` - How many bytes are there.
    ///
    /// # Errors
    /// Fails at a gap, also if a hidden place is needed and its size is not
    /// known.
    fn translate_whole_text(
        &mut self,
        value: &Typed,
        target: Value,
        size: Value,
    ) -> Result<(), Gap> {
        let checker = self.checker;
        let file = self.source.location.source;
        let needs_place = get_text_call(value).is_some_and(|call| {
            checker.is_place_hidden(file, call.place)
                || matches!(&call.kind, TypedKind::Call(name, ..)
                    if checker.is_careful(name))
        });
        if !needs_place {
            return self.translate_text(value, target, size);
        }
        let Value::Constant(bytes) = size else {
            return Err(self.build_gap(WRITTEN_TEXTS));
        };
        // It has the size of the target, so the text is cut off as there.
        let source = self.add_temporary_item(bytes);
        self.translate_text(value, source, size)?;
        self.add_step_kind(StepKind::Copy(bytes, target, source));
        Ok(())
    }

    /// Translate a struct that is one of two.
    ///
    /// # Arguments
    /// * `condition` - The condition.
    /// * `yes` - The struct if it is true.
    /// * `no` - The struct if it is false.
    ///
    /// # Returns
    /// A variable with its address.
    ///
    /// # Errors
    /// Fails at a gap.
    pub(super) fn translate_structure_choice(
        &mut self,
        condition: &Typed,
        yes: &Typed,
        no: &Typed,
    ) -> Result<Value, Gap> {
        let target = self.add_temporary(ADDRESS_TYPE);
        let [first, second, end] =
            ["then", "else", "end"].map(|n| self.blocks.add_label(n));
        self.translate_condition(condition, first, second)?;
        for (label, value) in [(first, yes), (second, no)] {
            self.begin_block(label);
            let address = self.translate_address(value, false)?;
            self.add_step(target, Calculation::Copy(address));
            self.end_block(End::Jump(end));
        }
        self.begin_block(end);
        Ok(Value::Variable(target))
    }

    /// Store a value of any size, such as the start value of an array.
    ///
    /// # Arguments
    /// * `value` - The value.
    /// * `kind` - The type of what gets it.
    /// * `target` - The address where it goes.
    /// * `size` - How many bytes are there. What the value does not have is
    ///   set to 0.
    ///
    /// # Errors
    /// Fails at a gap.
    pub(super) fn translate_start(
        &mut self,
        value: &Typed,
        kind: &KnownKind,
        target: Value,
        size: i64,
    ) -> Result<(), Gap> {
        if matches!(value.kind, TypedKind::List(_) | TypedKind::Text(_))
            && is_known(value)
        {
            let parts = self.list_data(value, kind)?;
            if parts.iter().all(is_zero) {
                self.add_step_kind(StepKind::Clear(size, target));
            } else {
                let source = self.add_constant(parts, size);
                self.add_step_kind(StepKind::Copy(size, target, source));
            }
            return Ok(());
        }
        let TypedKind::List(values) = &value.kind else {
            if let KnownKind::Text(_) = kind {
                self.translate_text(value, target, Value::Constant(size))?;
            } else if let TypedKind::Call(..) = value.kind
                && let KnownKind::Structure(_) = kind
            {
                self.translate_call(value, Wanted::Bytes(target))?;
            } else if let KnownKind::Structure(_) = kind {
                let source = self.translate_address(value, false)?;
                self.add_step_kind(StepKind::Copy(size, target, source));
            } else {
                let kind = self.find_type(kind)?;
                let value = self.translate_value(value)?;
                self.store_value(kind, target, value);
            }
            return Ok(());
        };
        let mut distance = 0;
        for (value, kind) in values.iter().zip(self.list_parts(kind)) {
            let size = self.checker.get_size(&kind);
            let place = self.add_distance(target, distance);
            self.translate_start(value, &kind, place, size)?;
            distance += size;
        }
        if distance < size {
            let place = self.add_distance(target, distance);
            self.add_step_kind(StepKind::Clear(size - distance, place));
        }
        Ok(())
    }

    /// Store a whole struct where something can be that its value needs.
    ///
    /// # Arguments
    /// * `value` - The value.
    /// * `kind` - The type of the struct.
    /// * `target` - The address where it goes. Nothing is written there before
    ///   all is read.
    ///
    /// # Errors
    /// Fails at a gap.
    pub(super) fn translate_whole(
        &mut self,
        value: &Typed,
        kind: &KnownKind,
        target: Value,
    ) -> Result<(), Gap> {
        let size = self.checker.get_size(kind);
        let needs_place = match &value.kind {
            TypedKind::List(_) if !is_known(value) => {
                let mut parts = Vec::new();
                if self.list_numbers(value, kind, 0, &mut parts) {
                    return self.store_numbers(&parts, target);
                }
                true
            }
            TypedKind::Call(name, values, form) => {
                self.is_place_needed(name, values, form)
            }
            _ => false,
        };
        if needs_place {
            let source = self.translate_own(value, kind, size)?;
            self.add_step_kind(StepKind::Copy(size, target, source));
            return Ok(());
        }
        self.translate_start(value, kind, target, size)
    }

    /// List all numbers in a list, also in the lists inside of it.
    ///
    /// # Arguments
    /// * `value` - The list.
    /// * `kind` - The type of what gets it.
    /// * `distance` - How many bytes are in front of it.
    /// * `parts` - The parts so far. New ones are added.
    ///
    /// # Returns
    /// False if one of them is no number.
    fn list_numbers<'b>(
        &self,
        value: &'b Typed,
        kind: &KnownKind,
        distance: i64,
        parts: &mut Vec<NumberPart<'b>>,
    ) -> bool {
        let TypedKind::List(values) = &value.kind else {
            let kind = self.find_type(kind);
            parts.extend(
                kind.iter()
                    .map(|kind| NumberPart::Number(distance, *kind, value)),
            );
            return kind.is_ok();
        };
        let end = distance + self.checker.get_size(kind);
        let mut distance = distance;
        for (value, kind) in values.iter().zip(self.list_parts(kind)) {
            if !self.list_numbers(value, &kind, distance, parts) {
                return false;
            }
            distance += self.checker.get_size(&kind);
        }
        if distance < end {
            parts.push(NumberPart::Zeros(distance, end - distance));
        }
        true
    }

    /// Calculate numbers, and store them when all are known.
    ///
    /// # Arguments
    /// * `parts` - The numbers with their places.
    /// * `target` - The address in front of them.
    ///
    /// # Errors
    /// Fails at a gap.
    fn store_numbers(
        &mut self,
        parts: &[NumberPart],
        target: Value,
    ) -> Result<(), Gap> {
        let mut values = Vec::new();
        for (index, part) in parts.iter().enumerate() {
            let NumberPart::Number(distance, kind, value) = part else {
                continue;
            };
            let mut found = self.translate_value(value)?;
            for later in &parts[index + 1..] {
                if let NumberPart::Number(_, _, next) = later {
                    found = self.save_value(found, next);
                }
            }
            values.push((*distance, *kind, found));
        }
        for (distance, kind, value) in values {
            let place = self.add_distance(target, distance);
            self.store_value(kind, place, value);
        }
        for part in parts {
            if let NumberPart::Zeros(distance, size) = part {
                let place = self.add_distance(target, *distance);
                self.add_step_kind(StepKind::Clear(*size, place));
            }
        }
        Ok(())
    }

    /// List the types of the parts of something.
    ///
    /// # Arguments
    /// * `kind` - The type of an array or struct.
    ///
    /// # Returns
    /// One type for each element or field, in their order.
    pub(super) fn list_parts(&self, kind: &KnownKind) -> Vec<KnownKind> {
        match kind {
            KnownKind::Array(element, count) => {
                let count = usize::try_from(count.unwrap_or(0)).unwrap_or(0);
                vec![element.kind.clone(); count]
            }
            _ => self.checker.list_fields(kind),
        }
    }

    /// Go on by a number of bytes from an address.
    ///
    /// # Arguments
    /// * `address` - The address.
    /// * `distance` - How many bytes.
    ///
    /// # Returns
    /// The sum.
    pub(super) fn add_distance(
        &mut self,
        address: Value,
        distance: i64,
    ) -> Value {
        let add = BinaryOperation::Add;
        let sum = self.build_sum(add, address, Value::Constant(distance), 1);
        self.add_calculation(ADDRESS_TYPE, sum)
    }

    /// Add data that never change, and that no name of the source stands for.
    ///
    /// # Arguments
    /// * `parts` - What they have.
    /// * `size` - How many bytes this is.
    ///
    /// # Returns
    /// Their address.
    pub(super) fn add_constant(
        &mut self,
        parts: Vec<DataPart>,
        size: i64,
    ) -> Value {
        // No name of the source begins like this, except for a static
        // variable in a function with this name, and those have no number.
        let count = self.data.iter().flatten();
        let count = count.filter(|data| data.name.starts_with("value."));
        let name = format!("value.{}", count.count() + 1);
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

/// Check whether a part of a start value consists of zeros.
///
/// # Arguments
/// * `part` - The part.
///
/// # Returns
/// True if all its bytes are 0.
fn is_zero(part: &DataPart) -> bool {
    match part {
        DataPart::Number(_, number) => *number == 0,
        DataPart::Text(text) => text.iter().all(|byte| *byte == 0),
        DataPart::Address(..) => false,
        DataPart::Zeros(_) => true,
    }
}

#[cfg(test)]
#[path = "../../tests/unit/lowering/test_structures.rs"]
mod tests;
