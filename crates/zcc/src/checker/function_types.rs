//! Function pointers and their types.
//!
//! ```text
//! function void key_callback(u8 key);      the type
//! key_callback handler = on_key;           the address of a function
//! handler(5);                         a call through the pointer
//! ```
//!
//! A pointer remembers how its function is called, so the types of both have
//! to say the same: the same types in the same order, the same `in` and `out`,
//! and the same places if attributes name some. Names do not count. So a
//! pointer also fits another type with the same content, as in C.
//!
//! The name of a function has a type of its own, which has the name of the
//! function. So it is never lost what is known about it.
//!
//! Two attributes are promises to the caller, and a function can promise more
//! than its type, but not less:
//!
//! | Type | Function | Possible? |
//! |---|---|---|
//! | `[changes(AF, BC)]` | `[changes(AF)]` | yes |
//! | `[changes(AF)]` | without `[changes]` | no, it can change anything |
//! | without `[changes]` | `[changes(AF, BC)]` | yes |
//! | without `[changes]` | `[changes(IX)]` | no, the caller relies on `IX` |
//! | `[noreturn]` | without `[noreturn]` | no, it can come back |
//! | without `[noreturn]` | `[noreturn]` | yes |

use super::Checker;
use super::attributes::find_attribute;
use super::functions::KnownParameter;
use super::names::SymbolKind;
use super::registers::find_name;
use super::typed::{Typed, TypedKind};
use super::types::{KnownKind, KnownType};
use crate::messages::{MessageKind, Place};
use crate::target::{KEPT_REGISTERS, RESULT_REGISTERS, find_register};
use crate::tree::{
    Attribute, BinaryOperation, ExpressionKind, Function, Parameter,
};

impl<'a> Checker<'a> {
    /// Get the declaration of a function, or of the type of one.
    ///
    /// # Arguments
    /// * `index` - The symbol.
    ///
    /// # Returns
    /// The declaration, or nothing if it is something else.
    pub(super) fn get_function(&self, index: usize) -> Option<&'a Function> {
        match self.symbols[index].kind {
            SymbolKind::Function(function)
            | SymbolKind::FunctionType(function) => Some(function),
            _ => None,
        }
    }

    /// Convert the address of a function to another type.
    ///
    /// # Arguments
    /// * `value` - The address.
    /// * `wanted` - The name of the type.
    ///
    /// # Returns
    /// The address with this type. Nothing if such a function is called in
    /// another way, which is reported.
    pub(super) fn convert_function(
        &mut self,
        value: Typed,
        wanted: &str,
    ) -> Option<Typed> {
        let KnownKind::Function(name) = &value.known.kind else {
            return None;
        };
        if name == wanted {
            return Some(value);
        }
        if let Some(difference) = self.find_difference(name, wanted) {
            let text = format!("{name} does not fit {wanted}: {difference}");
            self.report(value.place, MessageKind::WrongType, text);
            return None;
        }
        let known = KnownType::new(KnownKind::Function(wanted.to_string()));
        let place = value.place;
        let kind = TypedKind::Convert(Box::new(value));
        Some(Typed::new(kind, known, place))
    }

    /// Give two addresses of functions the same type.
    ///
    /// # Arguments
    /// * `first` - One address.
    /// * `second` - The other one.
    /// * `place` - Where they are combined.
    ///
    /// # Returns
    /// Both addresses and their type, or nothing after a mistake.
    pub(super) fn combine_functions(
        &mut self,
        first: Typed,
        second: Typed,
        place: Place,
    ) -> Option<(Typed, Typed, KnownKind)> {
        let kinds = (first.known.kind.clone(), second.known.kind.clone());
        let (KnownKind::Function(left), KnownKind::Function(right)) = &kinds
        else {
            return None;
        };
        let Some(difference) = self.find_difference(right, left) else {
            let second = self.convert_function(second, left)?;
            return Some((first, second, kinds.0));
        };
        if self.find_difference(left, right).is_none() {
            let first = self.convert_function(first, right)?;
            return Some((first, second, kinds.1));
        }
        let text = format!("{right} does not fit {left}: {difference}");
        self.report(place, MessageKind::WrongType, text);
        None
    }

    /// Build a comparison with the address of a function.
    ///
    /// # Arguments
    /// * `operation` - The operation. Only `==` and `!=` are possible.
    /// * `left` - The value in front of its sign.
    /// * `right` - The value behind it.
    /// * `place` - Where the sign is.
    ///
    /// # Returns
    /// The comparison, or nothing after a mistake.
    pub(super) fn build_function_comparison(
        &mut self,
        operation: BinaryOperation,
        left: Typed,
        right: Typed,
        place: Place,
    ) -> Option<Typed> {
        let is_possible = matches!(
            operation,
            BinaryOperation::Equal | BinaryOperation::NotEqual
        );
        if is_possible {
            let (left, right) = self.convert_compared(left, right)?;
            if let (KnownKind::Function(_), KnownKind::Function(_)) =
                (&left.known.kind, &right.known.kind)
            {
                let (left, right, _) =
                    self.combine_functions(left, right, place)?;
                let kind = TypedKind::Binary(
                    operation,
                    Box::new(left),
                    Box::new(right),
                );
                let known = KnownType::new(KnownKind::Bool);
                return Some(Typed::new(kind, known, place));
            }
            self.report_operands(operation, &left, &right, place);
            return None;
        }
        self.report_operands(operation, &left, &right, place);
        None
    }

    /// Find why a pointer cannot lead to a function.
    ///
    /// # Arguments
    /// * `name` - The function, or the type of another pointer.
    /// * `wanted` - The type of the pointer.
    ///
    /// # Returns
    /// The first difference that matters. Nothing if it is possible, or if one
    /// of them has a mistake, which is reported at another place.
    fn find_difference(&mut self, name: &str, wanted: &str) -> Option<String> {
        if name == wanted {
            return None;
        }
        let (own, _) = self.find_symbol(name)?;
        let (other, _) = self.find_symbol(wanted)?;
        if self.has_attribute(own, "interrupt") {
            let text = "it is an interrupt function, only the hardware calls \
                        it";
            return Some(text.to_string());
        }
        self.find_call_difference(own, other)
            .or_else(|| self.find_change_difference(own, other))
    }

    /// Find why a function cannot be called in the same way as another one.
    /// Which registers it changes is not compared.
    ///
    /// # Arguments
    /// * `own` - The symbol of the function, or of the type of one.
    /// * `other` - That of the other one, for which the calls are written.
    ///
    /// # Returns
    /// The first difference that matters. Nothing if it is possible, or if one
    /// of them has a mistake, which is reported at another place.
    pub(super) fn find_call_difference(
        &mut self,
        own: usize,
        other: usize,
    ) -> Option<String> {
        let functions = (self.get_function(own)?, self.get_function(other)?);
        let own_signature = self.find_signature(own)?;
        let signature = self.find_signature(other)?;
        let count = own_signature.parameters.len();
        let expected = signature.parameters.len();
        if count != expected {
            let unit = if count == 1 { "" } else { "s" };
            let text =
                format!("it has {count} parameter{unit}, not {expected}");
            return Some(text);
        }
        let own_parts = own_signature.parameters.iter();
        let own_parts = own_parts.zip(&functions.0.parameters);
        let parts = signature.parameters.iter();
        let parts = parts.zip(&functions.1.parameters);
        for (number, (own, part)) in (1..).zip(own_parts.zip(parts)) {
            let found = describe_parameter(own.0, own.1)?;
            let needed = describe_parameter(part.0, part.1)?;
            if found != needed {
                return Some(format!(
                    "its parameter {number} is {found}, not {needed}"
                ));
            }
        }
        let result = own_signature.result?.kind;
        let needed = signature.result?.kind;
        if result != needed {
            return Some(format!("its result is {result}, not {needed}"));
        }
        let attributes = (&functions.0.attributes, &functions.1.attributes);
        find_attribute_difference(attributes.0, attributes.1)
    }

    /// Find a register that a function changes, but not another one.
    ///
    /// # Arguments
    /// * `own` - The symbol of the function, or of the type of one.
    /// * `other` - That of the other one.
    ///
    /// # Returns
    /// Words that describe the first difference. Nothing if all that the
    /// function changes is also changed by the other one.
    pub(super) fn find_change_difference(
        &self,
        own: usize,
        other: usize,
    ) -> Option<String> {
        let own = &self.get_function(own)?.attributes;
        find_extra_change(own, &self.get_function(other)?.attributes)
    }
}

/// Describe all that a caller has to know about a parameter.
///
/// # Arguments
/// * `known` - What the checker knows about it.
/// * `parameter` - How it was declared.
///
/// # Returns
/// Words such as `[register(HL)] in ball`, or nothing if its type has a
/// mistake.
fn describe_parameter(
    known: &KnownParameter,
    parameter: &Parameter,
) -> Option<String> {
    let kind = &known.known.as_ref()?.kind;
    let attributes = &parameter.attributes;
    let place = if let Some(register) = get_register(attributes, "register") {
        format!("[register({register})] ")
    } else if known.is_at_return_address {
        "[atreturnaddress] ".to_string()
    } else if find_attribute(attributes, "stack").is_some() {
        "[stack] ".to_string()
    } else {
        String::new()
    };
    Some(format!("{place}{}{kind}", known.direction))
}

/// Get the register that an attribute names.
///
/// # Arguments
/// * `attributes` - All attributes of something.
/// * `name` - The name of the attribute.
///
/// # Returns
/// The name of the register, or nothing if the attribute is not there.
fn get_register<'a>(
    attributes: &'a [Attribute],
    name: &str,
) -> Option<&'a str> {
    match &find_name(attributes, name)?.kind {
        ExpressionKind::Name(register) => Some(register),
        _ => None,
    }
}

/// Find a difference between the attributes of a function and of a type, except
/// for the registers that change.
///
/// # Arguments
/// * `own` - Those of the function.
/// * `wanted` - Those of the type.
///
/// # Returns
/// The first difference that matters, or nothing.
fn find_attribute_difference(
    own: &[Attribute],
    wanted: &[Attribute],
) -> Option<String> {
    // Without the attribute, it is one of the usual registers.
    let find_result = |attributes| {
        get_register(attributes, "returns")
            .filter(|register| !RESULT_REGISTERS.contains(register))
    };
    let (found, needed) = (find_result(own), find_result(wanted));
    if found != needed {
        let describe = |register: Option<&str>| {
            register.map_or("the usual register".to_string(), str::to_string)
        };
        let (found, needed) = (describe(found), describe(needed));
        return Some(format!("its result is in {found}, not in {needed}"));
    }
    if find_attribute(wanted, "noreturn").is_some()
        && find_attribute(own, "noreturn").is_none()
    {
        return Some("it can come back, it is not noreturn".to_string());
    }
    None
}

/// Compare the registers that two functions change.
///
/// # Arguments
/// * `own` - The attributes of the function.
/// * `wanted` - Those of the other one, or of a type.
///
/// # Returns
/// The first register that only the function changes, in words. Nothing if
/// there is none.
fn find_extra_change(
    own: &[Attribute],
    wanted: &[Attribute],
) -> Option<String> {
    let allowed = find_attribute(wanted, "changes");
    let changes = find_attribute(own, "changes");
    if allowed.is_some() && changes.is_none() {
        let text = "it has no changes, so it can change anything";
        return Some(text.to_string());
    }
    let changes = changes?;
    let find_parts = |value: &ExpressionKind| match value {
        ExpressionKind::Name(name) => {
            find_register(name).map_or(0, |register| register.parts)
        }
        _ => 0,
    };
    let allowed = if let Some(allowed) = allowed {
        let allowed = allowed.values.iter();
        allowed.fold(0, |all, value| all | find_parts(&value.kind))
    } else {
        let kept = KEPT_REGISTERS.iter().filter_map(|name| find_register(name));
        !kept.fold(0, |all, register| all | register.parts)
    };
    let mut others = changes.values.iter().filter_map(|v| match &v.kind {
        ExpressionKind::Name(name) if find_parts(&v.kind) & !allowed != 0 => {
            Some(name)
        }
        _ => None,
    });
    others.next().map(|name| format!("it also changes {name}"))
}

/// Describe that somebody may have forgotten the brackets of a call.
///
/// # Arguments
/// * `value` - Something at the wrong place.
///
/// # Returns
/// The end of a message, which is empty if it is no function.
pub(super) fn describe_missing_call(value: &Typed) -> &'static str {
    match value.kind {
        TypedKind::Function(_) => {
            "; the name alone is the address of the function, a call has \
             brackets, even if they are empty"
        }
        _ => "",
    }
}

#[cfg(test)]
#[path = "../../tests/unit/checker/test_function_types.rs"]
mod tests;
