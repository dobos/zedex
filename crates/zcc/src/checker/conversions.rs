//! From one type to another.
//!
//! **Silent** conversions keep every value (D136):
//!
//! | From | To |
//! |---|---|
//! | a number | a number type that has all values of the old one |
//! | a constant | any number type that has this value |
//! | `char` | the same as `u8` |
//! | a value of an `enum` | `char`, if it is 0 to 255. No other number does |
//! | `u8*` | `const u8*`, `void*` |
//! | a constant from 0 to 65535 | any address, `u8* screen = 0x4000;` |
//! | an array, a string | the address of its first element |
//! | a `str`, a constant string | `const str` |
//! | a function, a function pointer | a pointer type with the same signature |
//! | a number | a struct such as `f5`, if there is a function for it |
//!
//! **Casts** can also lose something: numbers keep their lower bits, any
//! address becomes any other, and a struct becomes a number if there is a
//! function for it. The functions have fixed names, `convert_u16_to_f5`. A
//! number is widened if that helps to find one.
//!
//! **Lists** have no type of their own. In `Ball[2] balls = {{1, 2}, {3}}`, the
//! type comes from the left side: the outer list is for the array, each inner
//! one for a `Ball`, and each number for a field.

use super::Checker;
use super::function_types::describe_missing_call;
use super::operators::{TYPES, has_values};
use super::strings::{
    convert_array_for, convert_string, describe_string_cast, is_string,
};
use super::typed::{Typed, TypedKind};
use super::types::{KnownKind, KnownType};
use super::values::calculate_cast;
use crate::messages::{MessageKind, Place};
use crate::tree::{Expression, ExpressionKind};

impl Checker<'_> {
    /// Find the types of an expression whose value has to have a certain one.
    ///
    /// # Arguments
    /// * `expression` - The expression, or a list of values.
    /// * `wanted` - The type.
    ///
    /// # Returns
    /// The expression with this type, or nothing after a mistake.
    pub(super) fn type_for(
        &mut self,
        expression: &Expression,
        wanted: &KnownType,
    ) -> Option<Typed> {
        match (&expression.kind, &wanted.kind) {
            (
                ExpressionKind::List(values),
                KnownKind::Array(..) | KnownKind::Structure(_),
            ) => self.type_list(values, wanted, expression.place),
            (
                ExpressionKind::StringConstant(characters),
                KnownKind::Array(element, count),
            ) if element.kind == KnownKind::Char => {
                let size = characters.len() as i64 + 1;
                self.verify_count(size, *count, expression.place)?;
                let mut typed = self.type_expression(expression)?;
                typed.known = KnownType::new(wanted.kind.clone());
                Some(typed)
            }
            _ => {
                let value = self.type_expression(expression)?;
                self.convert(value, wanted)
            }
        }
    }

    /// Find the types in a list of values.
    ///
    /// # Arguments
    /// * `values` - The values.
    /// * `wanted` - The type of the array or struct.
    /// * `place` - Where the list is.
    ///
    /// # Returns
    /// The list, or nothing after a mistake.
    fn type_list(
        &mut self,
        values: &[Expression],
        wanted: &KnownType,
        place: Place,
    ) -> Option<Typed> {
        let size = values.len() as i64;
        let (kinds, count, kind) = match &wanted.kind {
            KnownKind::Array(element, count) => {
                // The parameter of a call can be open. The list closes it.
                let kind = KnownKind::Array(
                    element.clone(),
                    Some(count.unwrap_or(size)),
                );
                (vec![(**element).clone(); values.len()], *count, kind)
            }
            KnownKind::Structure(name) => {
                let (index, _) = self.find_symbol(name)?;
                let Some(layout) = self.find_layout(index) else {
                    for value in values {
                        self.type_lost_expression(value);
                    }
                    return None;
                };
                let fields = layout.fields.into_iter();
                let kinds: Vec<_> = fields.map(|field| field.known).collect();
                let count = Some(kinds.len() as i64);
                (kinds, count, wanted.kind.clone())
            }
            _ => return None,
        };
        let is_right = self.verify_count(size, count, place).is_some();
        let mut parts = Vec::new();
        for (value, known) in values.iter().zip(&kinds) {
            parts.push(self.type_for(value, known));
        }
        let parts: Option<Vec<_>> = parts.into_iter().collect();
        let list = TypedKind::List(parts.filter(|_| is_right)?);
        Some(Typed::new(list, KnownType::new(kind), place))
    }

    /// Verify that there are not too many values. Fewer are possible, the
    /// others are 0.
    ///
    /// # Arguments
    /// * `size` - How many there are.
    /// * `count` - How many are possible, or nothing if any number is.
    /// * `place` - Where they are.
    ///
    /// # Returns
    /// Nothing if there are too many, which is reported.
    fn verify_count(
        &mut self,
        size: i64,
        count: Option<i64>,
        place: Place,
    ) -> Option<()> {
        let count = count.filter(|count| *count < size);
        let Some(count) = count else {
            return Some(());
        };
        let text = format!(
            "these are {size} values, but only {count} are possible; a string \
             has a 0 at its end, too"
        );
        self.report(place, MessageKind::WrongSize, text);
        None
    }

    /// Check whether one type becomes another one silently, except for
    /// numbers.
    ///
    /// # Arguments
    /// * `known` - The type.
    /// * `wanted` - The other one.
    ///
    /// # Returns
    /// True if nothing is lost.
    pub(super) fn can_become(
        &self,
        known: &KnownType,
        wanted: &KnownType,
    ) -> bool {
        match (&known.kind, &wanted.kind) {
            (KnownKind::StringAddress, KnownKind::Pointer(to)) => {
                to.is_constant
                    && matches!(to.kind, KnownKind::Char | KnownKind::Void)
            }
            (KnownKind::Pointer(from), KnownKind::Pointer(to)) => {
                let is_same = from == to || from.to_constant() == **to;
                let is_kept = to.is_read_only() || !from.is_read_only();
                is_same || (to.kind == KnownKind::Void && is_kept)
            }
            (from, KnownKind::Structure(name)) => {
                from == &wanted.kind
                    || ((known.is_number() || *from == KnownKind::Fraction)
                        && self.has_constants(name))
            }
            (KnownKind::Fraction, _) => false,
            (from, to) => from == to,
        }
    }

    /// Check whether the compiler can make a struct from a constant number.
    ///
    /// # Arguments
    /// * `name` - The struct.
    ///
    /// # Returns
    /// True if a function makes one from a number. So it stands for a number,
    /// and constants are possible, too.
    fn has_constants(&self, name: &str) -> bool {
        let structure = KnownKind::Structure(name.to_string());
        let mut names = TYPES.iter().map(|k| name_conversion(k, &structure));
        names.any(|name| self.find_symbol(&name).is_some())
    }

    /// Convert a value without a cast.
    ///
    /// # Arguments
    /// * `value` - The value.
    /// * `wanted` - The type that is needed.
    ///
    /// # Returns
    /// The value with this type, or nothing after a mistake.
    pub(super) fn convert(
        &mut self,
        value: Typed,
        wanted: &KnownType,
    ) -> Option<Typed> {
        self.verify_value(&value)?;
        if let KnownKind::String(size) = wanted.kind
            && is_string(&value)
        {
            return self.convert_to_buffer(value, size);
        }
        if let KnownKind::StringAddress | KnownKind::Pointer(_) = wanted.kind {
            self.verify_string_place(&value)?;
        }
        if wanted.kind.is_string() && is_string(&value) {
            return Some(convert_string(value));
        }
        let value = convert_array_for(value, wanted);
        let is_number = value.known.is_number();
        match &wanted.kind {
            KnownKind::Structure(name)
                if is_number || value.known.kind == KnownKind::Fraction =>
            {
                let name = name.clone();
                self.convert_to_structure(value, &name)
            }
            KnownKind::Char if value.known.kind == KnownKind::Char => {
                Some(store(value))
            }
            KnownKind::Char if value.is_enum_value => {
                self.convert_number(value, &KnownKind::Char)
            }
            KnownKind::U8 | KnownKind::I8 | KnownKind::U16 | KnownKind::I16
                if is_number =>
            {
                self.convert_number(value, &wanted.kind)
            }
            KnownKind::Function(name)
                if matches!(value.known.kind, KnownKind::Function(_)) =>
            {
                self.convert_function(value, name)
            }
            KnownKind::Pointer(_) | KnownKind::Function(_)
                if value.is_address_constant() =>
            {
                let place = value.place;
                let value = self.convert_number(value, &KnownKind::U16)?;
                let known = KnownType::new(wanted.kind.clone());
                let kind = TypedKind::Convert(Box::new(value));
                Some(Typed::new(kind, known, place))
            }
            _ if self.can_become(&value.known, wanted) => {
                if value.known.kind == wanted.kind {
                    return Some(store(value));
                }
                let known = KnownType::new(wanted.kind.clone());
                let place = value.place;
                let kind = TypedKind::Convert(Box::new(value));
                Some(Typed::new(kind, known, place))
            }
            _ => {
                self.report_conversion(&value, wanted);
                None
            }
        }
    }

    /// Convert a number to another number type without a cast.
    ///
    /// # Arguments
    /// * `value` - The number.
    /// * `kind` - The type.
    ///
    /// # Returns
    /// The number, or nothing if not all its values fit.
    pub(super) fn convert_number(
        &mut self,
        value: Typed,
        kind: &KnownKind,
    ) -> Option<Typed> {
        if let Some(number) = value.get_value()
            && !has_values(kind, (number, number))
        {
            let known = KnownType::new(kind.clone());
            let (least, largest) = known.get_range()?;
            let text = format!(
                "{number} does not fit into {kind}, which has {least} to \
                 {largest}; a cast, ({kind}), would keep only the lower bits"
            );
            self.report(value.place, MessageKind::ValueTooLarge, text);
            return None;
        }
        if value.get_value().is_none()
            && !has_values(kind, value.get_wanted_range())
        {
            self.report_conversion(&value, &KnownType::new(kind.clone()));
            return None;
        }
        let value = self.widen(value, kind);
        Some(store(value))
    }

    /// Report that a value has the wrong type.
    ///
    /// # Arguments
    /// * `value` - The value.
    /// * `wanted` - The type that is needed.
    fn report_conversion(&mut self, value: &Typed, wanted: &KnownType) {
        if let Some(text) = self.describe_missing_pieces(value, &wanted.kind) {
            self.report(value.place, MessageKind::WrongType, text);
            return;
        }
        let known = &value.known;
        let name = KnownType::new(wanted.kind.clone());
        let is_simple =
            |known: &KnownType| known.is_number() || known.is_condition();
        let (kind, text) = if wanted.is_condition() && known.is_number() {
            let text = format!(
                "a bool is needed here, not {known}; for a number write x != 0"
            );
            (MessageKind::MissingCast, text)
        } else if known.is_number() && wanted.kind == KnownKind::Char {
            let text = format!(
                "{known} is a number, no character; the cast (char) makes one"
            );
            (MessageKind::MissingCast, text)
        } else if known.is_number() && wanted.is_number() {
            let text = format!(
                "{name} does not have all values of {known}; the cast \
                 ({name}) keeps only the lower bits"
            );
            (MessageKind::MissingCast, text)
        } else if (is_simple(known) && is_simple(wanted))
            || (known.is_address() && wanted.is_address())
            || (known.is_number() && wanted.is_address())
            || (known.is_address() && has_address(&wanted.kind))
        {
            let hint = describe_string_cast(value, wanted);
            let text = format!("{known} only becomes {name} with a cast{hint}");
            (MessageKind::MissingCast, text)
        } else if let KnownKind::Structure(structure) = &known.kind
            && wanted.is_number()
            && self.find_conversion_back(structure, &wanted.kind).is_some()
        {
            let text = format!(
                "{known} can have values that {name} does not have; the cast \
                 ({name}) rounds them"
            );
            (MessageKind::MissingCast, text)
        } else {
            let call = describe_missing_call(value);
            let hint = describe_string_cast(value, wanted);
            let text =
                format!("{name} is needed here, not {known}{call}{hint}");
            (MessageKind::WrongType, text)
        };
        self.report(value.place, kind, text);
    }

    /// Convert a value with a cast.
    ///
    /// # Arguments
    /// * `value` - The value.
    /// * `wanted` - The type in the brackets.
    /// * `place` - Where the cast is.
    ///
    /// # Returns
    /// The value with this type, or nothing after a mistake.
    pub(super) fn build_cast(
        &mut self,
        value: Typed,
        wanted: &KnownType,
        place: Place,
    ) -> Option<Typed> {
        self.verify_value(&value)?;
        if let KnownKind::String(size) = wanted.kind {
            return self.build_string_cast(value, size, place);
        }
        self.verify_string_place(&value)?;
        if wanted.kind == KnownKind::StringAddress && is_string(&value) {
            return Some(convert_string(value));
        }
        let mut value = convert_array_for(value, wanted);
        let mut is_known = value.known.is_number();
        if let KnownKind::Structure(name) = &value.known.kind
            && wanted.is_number()
        {
            // Rounded to a whole number first, then as any other number.
            let name = name.clone();
            if let Some(kind) = self.find_conversion_back(&name, &wanted.kind) {
                value = self.build_conversion(value, &kind, place)?;
                is_known = true;
            }
        }
        let known = KnownType::new(wanted.kind.clone());
        let is_simple = known.is_number() || known.is_condition();
        if is_simple && (is_known || value.known.is_condition()) {
            return Some(self.cast_number(value, known, place));
        }
        let is_possible = match (&value.known.kind, &known.kind) {
            _ if value.known.is_address() && known.is_address() => true,
            (_, kind) if value.known.is_address() && has_address(kind) => true,
            _ if known.is_address() && value.known.is_number() => {
                value = self.widen_index(value)?;
                true
            }
            (KnownKind::Structure(from), KnownKind::Structure(to))
                if from != to =>
            {
                let function = name_conversion(&value.known.kind, &known.kind);
                if self.find_symbol(&function).is_some() {
                    return self.build_conversion(value, &known.kind, place);
                }
                false
            }
            _ if self.can_become(&value.known, &known) => {
                return self.convert(value, &known);
            }
            _ => false,
        };
        if !is_possible {
            let text = format!("{} cannot become {known}", value.known);
            self.report(place, MessageKind::WrongType, text);
            return None;
        }
        Some(Typed::new(
            TypedKind::Convert(Box::new(value)),
            known,
            place,
        ))
    }

    /// Convert a number or condition with a cast to another one.
    ///
    /// # Arguments
    /// * `value` - The value.
    /// * `known` - The type.
    /// * `place` - Where the cast is.
    ///
    /// # Returns
    /// The value with this type. It is not flexible any more.
    fn cast_number(
        &mut self,
        value: Typed,
        known: KnownType,
        place: Place,
    ) -> Typed {
        if let Some(number) = value.get_value() {
            let number = calculate_cast(number, &known.kind);
            let mut typed = Typed::from_value(number, known.kind, place);
            typed.is_flexible = false;
            return typed;
        }
        // The lower 8 bits are right in any case.
        if !known.has_8_bits() || known.is_condition() {
            self.warn_lost_bits(&value);
        }
        let range = value.range;
        let fits = has_values(&known.kind, range);
        let kind = TypedKind::Convert(Box::new(value));
        let mut typed = Typed::new(kind, known, place);
        if fits {
            typed.range = range;
        }
        typed
    }

    /// Make a struct such as `f5` from a number.
    ///
    /// # Arguments
    /// * `value` - The number.
    /// * `name` - The struct.
    ///
    /// # Returns
    /// The struct, or nothing after a mistake. The bytes of a constant are
    /// calculated by the compiler, for all else a function is called.
    fn convert_to_structure(
        &mut self,
        value: Typed,
        name: &str,
    ) -> Option<Typed> {
        let structure = KnownKind::Structure(name.to_string());
        let place = value.place;
        let is_constant = value.get_value().is_some()
            || matches!(value.kind, TypedKind::Fraction(_));
        if is_constant {
            if self.has_constants(name) {
                let kind = TypedKind::Convert(Box::new(value));
                return Some(Typed::new(
                    kind,
                    KnownType::new(structure),
                    place,
                ));
            }
            self.report_conversion(&value, &KnownType::new(structure));
            return None;
        }
        let range = value.get_wanted_range();
        let own = [value.known.kind.clone()];
        let wider = TYPES.into_iter().filter(|kind| has_values(kind, range));
        let kinds: Vec<_> = own.into_iter().chain(wider).collect();
        for kind in kinds {
            let function = name_conversion(&kind, &structure);
            if self.find_symbol(&function).is_some() {
                self.warn_lost_bits(&value);
                let value = if value.known.kind == kind {
                    value
                } else {
                    self.widen(value, &kind)
                };
                return self.build_conversion(value, &structure, place);
            }
        }
        let text = format!(
            "{} does not become {name}; there is no function {}",
            value.known,
            name_conversion(&value.known.kind, &structure)
        );
        self.report(place, MessageKind::WrongType, text);
        None
    }

    /// Find the function that makes a number from a struct.
    ///
    /// # Arguments
    /// * `name` - The struct.
    /// * `wanted` - The type of the number.
    ///
    /// # Returns
    /// The type of its result: the wanted one, or another one that has all its
    /// values. Nothing if there is no function.
    fn find_conversion_back(
        &self,
        name: &str,
        wanted: &KnownKind,
    ) -> Option<KnownKind> {
        let structure = KnownKind::Structure(name.to_string());
        let range = KnownType::new(wanted.clone()).get_range()?;
        let own = [wanted.clone()].into_iter();
        let wider = TYPES.into_iter().filter(|kind| has_values(kind, range));
        own.chain(wider).find(|kind| {
            let function = name_conversion(&structure, kind);
            self.find_symbol(&function).is_some()
        })
    }
}

/// Get the name of the function that converts one type to another.
///
/// # Arguments
/// * `from` - The type.
/// * `to` - The other one.
///
/// # Returns
/// A name such as `convert_u16_to_f5`.
pub(super) fn name_conversion(from: &KnownKind, to: &KnownKind) -> String {
    format!("convert_{from}_to_{to}")
}

/// Check whether a number type can hold an address.
///
/// # Arguments
/// * `kind` - The type.
///
/// # Returns
/// True if it has 16 bits.
fn has_address(kind: &KnownKind) -> bool {
    matches!(kind, KnownKind::U16 | KnownKind::I16)
}

/// Mark a value as stored: what was special about its calculation is over.
///
/// # Arguments
/// * `value` - The value.
///
/// # Returns
/// The value, neither flexible nor cut.
fn store(value: Typed) -> Typed {
    Typed {
        is_flexible: false,
        is_enum_value: false,
        is_cut: false,
        ..value
    }
}

#[cfg(test)]
#[path = "../../tests/unit/checker/test_conversions.rs"]
mod tests;
