//! Calls: arguments, results, and structs on their way.
//!
//! The arguments are calculated from left to right, then one step calls the
//! function:
//!
//! ```text
//! x = mix(a + 1, b) * 2;      t1 = a + 1
//!                             t2 = call mix(t1, b)
//!                             x = t2 * 2
//! ```
//!
//! What travels follows from the parameter alone (D139, D140):
//!
//! | Parameter | What travels |
//! |---|---|
//! | number or pointer, also with `in` | its value |
//! | `out` | nothing goes in, a value comes back |
//! | struct | a copy of its bytes |
//! | `in` with a struct, or an array | its address |
//! | `str`, also with `out` | its address, then its size |
//!
//! **Results:** `value, rest = call divide(a, 10)`. The step writes variables
//! directly. For something in memory, the address is calculated before the
//! call, and a `store` follows behind it. If several results go to the same
//! variable, the last one counts, and that of the function itself comes last:
//! an assignment happens after the call.
//!
//! **A struct as result** goes to an address that the caller passes. In
//! `a = turn(a)`, the function reads and writes the same bytes. This needs no
//! second place, because of one rule: *a function reads all that it needs
//! before it writes its result.* `structures` takes care of that for each
//! `return`, and from `extern` and `[naked]` functions the same is expected
//! (D228). The checker warns where this matters, and with `[careful]` the
//! result goes to a place of its own first. The same if an `out` value is
//! stored in memory behind the call: in `a = split(out a.x)`, `a` has to be
//! the last.
//!
//! **A string as result** goes to an address, too, and the size of the place is
//! the second argument. The caller always says which place that is:
//!
//! | Call | Place |
//! |---|---|
//! | `line = describe(5)` | `line`, with its size |
//! | `return describe(5)` | that of the own result: both arguments go on |
//! | `show(describe(5))` | a hidden one with the size from the result type |
//! | `describe(5);`, and `out` alone | a hidden one with 1 byte, for the 0 |
//! | `line = describe(line)` | a hidden one as large as `line`, then a copy |
//!
//! The checker finds the last case, see its module `results`.
//!
//! **`[atreturnaddress]`:** such an argument is a part of the program. It does
//! not go in, but stands behind the call, as in
//! `call calculate(), then u8 4, 56`.
//!
//! **A function pointer** is a value, and the name of a function is one, too:
//! `handler = on_key` is `handler = &on_key`, and `handler(5)` becomes
//! `call *handler(5)`. The pointer is calculated before the arguments. Nobody
//! knows which function it is, so a struct as result is always copied, as with
//! `[careful]`.
//!
//! **Operators between structs** are calls, too. Only their order is special:
//! `a > b` is `is_less(b, a)`, but `a` is calculated first (D147).

use super::addresses::Destination;
use super::structures::is_known;
use super::{ADDRESS_TYPE, FRACTIONS, Gap, Translator};
use crate::checker::functions::KnownParameter;
use crate::checker::typed::{CallForm, Typed, TypedKind};
use crate::checker::types::KnownKind;
use crate::intermediate::{
    Calculation, Call, CallArgument, Called, End, Item, NumberType, StepKind,
    Value,
};
use crate::tree::Direction;

/// A wanted says what becomes of the result of a call.
#[derive(Clone, Copy)]
pub(super) enum Wanted {
    /// Nobody needs it, or there is none.
    Nothing,
    /// This variable gets it, or a new one.
    Number(Option<usize>),
    /// It is a struct and goes to this address.
    Bytes(Value),
    /// It is a string and goes to this address, where so many bytes are. The
    /// variables get where it ends, and how many bytes are left there.
    String(Value, Value, [Option<usize>; 2]),
}

/// Check whether a struct is the result of a call, or a part of one.
///
/// # Arguments
/// * `value` - The struct.
///
/// # Returns
/// True if it has a place of its own, which nothing else can change.
fn is_result(value: &Typed) -> bool {
    match &value.kind {
        TypedKind::Call(..) => true,
        TypedKind::Field(inner, _) => is_result(inner),
        TypedKind::Element(inner, _) => {
            !inner.known.is_pointer() && is_result(inner)
        }
        _ => false,
    }
}

impl Translator<'_> {
    /// Translate a call whose result nobody needs.
    ///
    /// # Arguments
    /// * `call` - The call.
    ///
    /// # Errors
    /// Fails at a gap.
    pub(super) fn translate_call_action(
        &mut self,
        call: &Typed,
    ) -> Result<(), Gap> {
        if let KnownKind::Structure(_) = call.known.kind {
            // The function writes it, so it needs a place.
            self.translate_address(call, false)?;
        } else if let KnownKind::String(_) = call.known.kind {
            let address = self.add_temporary_item(1);
            let size = Value::Constant(1);
            let wanted = Wanted::String(address, size, [None; 2]);
            self.translate_call(call, wanted)?;
        } else {
            self.translate_call(call, Wanted::Nothing)?;
        }
        if let TypedKind::Call(name, ..) = &call.kind
            && self.checker.is_without_return(name)
        {
            self.end_block(End::Nowhere);
        }
        Ok(())
    }

    /// Translate a call.
    ///
    /// # Arguments
    /// * `call` - The call.
    /// * `wanted` - What becomes of its result.
    ///
    /// # Returns
    /// Where the result is: a variable, or the address of a struct or string.
    /// Without a result, this means nothing.
    ///
    /// # Errors
    /// Fails at a gap.
    pub(super) fn translate_call(
        &mut self,
        call: &Typed,
        wanted: Wanted,
    ) -> Result<Value, Gap> {
        let checker = self.checker;
        let TypedKind::Call(name, values, form) = &call.kind else {
            return Err(self.build_gap(FRACTIONS));
        };
        let parameters = checker.list_parameters(name);
        let mut called = Called::Function(name.clone());
        if let CallForm::Pointer(pointer) = form {
            // The pointer comes first, so the arguments must not change it.
            let mut address = self.translate_value(pointer)?;
            for value in values {
                address = self.save_value(address, value);
            }
            called = Called::Pointer(address);
        }
        let mut arguments = Vec::new();
        let mut argument_types = Vec::new();
        if let Wanted::Bytes(address) | Wanted::String(address, ..) = wanted {
            arguments.push(CallArgument::Value(address));
            argument_types.push(ADDRESS_TYPE);
        }
        if let Wanted::String(_, size, _) = wanted {
            arguments.push(CallArgument::Value(size));
            argument_types.push(NumberType::U8);
        }
        let first = arguments.len();
        let mut outputs = Vec::new();
        let mut trailing = Vec::new();
        let mut order: Vec<_> = values.iter().zip(parameters).collect();
        if *form == CallForm::SwappedOperator {
            order.reverse();
        }
        for (index, (value, parameter)) in order.iter().enumerate() {
            if parameter.is_buffer() {
                let later = order[index + 1..].iter().map(|(v, _)| *v);
                let (address, size) = self.translate_buffer(value, later)?;
                arguments.extend([address, size].map(CallArgument::Value));
                argument_types.extend([ADDRESS_TYPE, NumberType::U8]);
                continue;
            }
            if parameter.is_at_return_address {
                let kind = self.find_argument_type(value, parameter);
                trailing.extend(self.list_data(value, &kind)?);
            } else if parameter.direction != Direction::Out {
                let later: Vec<_> =
                    order[index + 1..].iter().map(|(v, _)| *v).collect();
                let is_operator = matches!(
                    form,
                    CallForm::Operator | CallForm::SwappedOperator
                );
                let found = self.translate_argument(
                    value,
                    parameter,
                    &later,
                    is_operator,
                )?;
                arguments.push(found);
                let kind = self.find_argument_type(value, parameter);
                argument_types.push(self.find_traveling_type(&kind));
            } else if let TypedKind::IgnoredResult = value.kind {
                outputs.push(None);
            } else {
                // Another result can be a pointer in this address, which is
                // that of before the call.
                outputs.push(Some(self.find_destination(value, Some(call))?));
            }
        }
        if *form == CallForm::SwappedOperator {
            arguments[first..].reverse();
            argument_types[first..].reverse();
        }
        let mut result_types = Vec::new();
        if !matches!(
            call.known.kind,
            KnownKind::Void | KnownKind::Structure(_) | KnownKind::String(_)
        ) {
            result_types.push(self.find_type(&call.known.kind)?);
        }
        if let Wanted::String(..) = wanted {
            result_types.extend([ADDRESS_TYPE, NumberType::U8]);
        }
        for parameter in parameters {
            if let (Direction::Out, Some(known)) =
                (parameter.direction, &parameter.known)
                && !parameter.is_buffer()
            {
                result_types.push(self.find_type(&known.kind)?);
            }
        }
        let mut results = Vec::new();
        // What the step cannot write itself is moved behind it.
        let mut moves = Vec::new();
        let mut found = Value::Constant(0);
        match wanted {
            Wanted::Bytes(address) => found = address,
            Wanted::String(address, _, end) => {
                found = address;
                results.extend(end);
            }
            Wanted::Nothing if call.known.kind == KnownKind::Void => {}
            Wanted::Nothing => results.push(None),
            Wanted::Number(target) => {
                let is_output = |target: usize| {
                    outputs.iter().flatten().any(|output| {
                        matches!(output, Destination::Variable(variable)
                            if *variable == target)
                    })
                };
                let result = match target {
                    Some(target) if !is_output(target) => target,
                    _ => {
                        let kind = self.find_type(&call.known.kind)?;
                        self.add_temporary(kind)
                    }
                };
                results.push(Some(result));
                found = Value::Variable(result);
            }
        }
        for output in outputs {
            let result = match output {
                Some(Destination::Variable(variable))
                    if !results.contains(&Some(variable)) =>
                {
                    Some(variable)
                }
                Some(destination) => {
                    let kind = self.get_destination_type(destination);
                    let result = self.add_temporary(kind);
                    moves.push((destination, Value::Variable(result)));
                    Some(result)
                }
                None => None,
            };
            results.push(result);
        }
        self.add_step_kind(StepKind::Call(Call {
            function: called,
            arguments,
            argument_types,
            results,
            result_types,
            convention: checker.find_convention(name),
            trailing,
        }));
        for (destination, result) in moves {
            match destination {
                Destination::Variable(variable) => {
                    self.add_step(variable, Calculation::Copy(result));
                }
                Destination::Memory(kind, address) => {
                    self.store_value(kind, address, result);
                }
            }
        }
        Ok(match wanted {
            Wanted::Number(target) => self.place_value(found, target),
            _ => found,
        })
    }

    /// Check whether the result of a call, a struct, needs a place of its own
    /// before it goes to one that the program can use.
    ///
    /// # Arguments
    /// * `name` - The function.
    /// * `values` - The arguments.
    /// * `form` - How the call is written.
    ///
    /// # Returns
    /// True if the function asks for it, if a pointer leads to it, so that
    /// nobody knows which one it is, or if something else is stored in memory
    /// behind the call.
    pub(super) fn is_place_needed(
        &self,
        name: &str,
        values: &[Typed],
        form: &CallForm,
    ) -> bool {
        let parameters = self.checker.list_parameters(name).iter();
        let is_stored = |value: &Typed| match value.kind {
            TypedKind::IgnoredResult => false,
            TypedKind::Name(_, Some(local)) => self.is_in_memory(local),
            _ => true,
        };
        matches!(form, CallForm::Pointer(_))
            || self.checker.is_careful(name)
            || parameters.zip(values).any(|(parameter, value)| {
                parameter.direction == Direction::Out && is_stored(value)
            })
    }

    /// Translate an argument for a parameter `str`.
    ///
    /// # Arguments
    /// * `value` - The string, or `out` alone.
    /// * `later` - The arguments that are calculated after it. If they change
    ///   its address, that is saved.
    ///
    /// # Returns
    /// The address of the string, and the size of the place there.
    ///
    /// # Errors
    /// Fails at a gap.
    fn translate_buffer<'b>(
        &mut self,
        value: &Typed,
        later: impl Iterator<Item = &'b Typed>,
    ) -> Result<(Value, Value), Gap> {
        if let TypedKind::IgnoredResult = value.kind {
            // There is only room for the 0.
            return Ok((self.add_temporary_item(1), Value::Constant(1)));
        }
        let mut address = self.translate_address(value, false)?;
        for next in later {
            address = self.save_value(address, next);
        }
        Ok((address, self.find_string_size(value)))
    }

    /// Find the size of a buffer.
    ///
    /// # Arguments
    /// * `string` - A `str`.
    ///
    /// # Returns
    /// The number of bytes, or the variable that has it for a parameter.
    pub(super) fn find_string_size(&self, string: &Typed) -> Value {
        match string.kind {
            TypedKind::Name(_, Some(local))
                if self.string_sizes.contains_key(&local) =>
            {
                Value::Variable(self.string_sizes[&local])
            }
            _ => Value::Constant(self.checker.get_size(&string.known.kind)),
        }
    }

    /// Translate an argument that goes into a function.
    ///
    /// # Arguments
    /// * `value` - The argument.
    /// * `parameter` - What the function wants.
    /// * `later` - The arguments that are calculated after it. If they change
    ///   it, it is saved.
    /// * `is_operator` - Whether this is an operator, whose sides are always
    ///   values. A named call with `in` passes the variable itself.
    ///
    /// # Returns
    /// What travels.
    ///
    /// # Errors
    /// Fails at a gap.
    fn translate_argument(
        &mut self,
        value: &Typed,
        parameter: &KnownParameter,
        later: &[&Typed],
        is_operator: bool,
    ) -> Result<CallArgument, Gap> {
        let is_kept = parameter.direction == Direction::In
            || parameter.known.as_ref().is_some_and(|k| k.is_read_only());
        let kind = &self.find_argument_type(value, parameter);
        let size = self.checker.get_size(kind);
        let is_copy = matches!(kind, KnownKind::Structure(_))
            && parameter.direction == Direction::Copy;
        let mut address = match (&value.kind, kind) {
            (TypedKind::List(_) | TypedKind::StringConstant(_), _)
                if is_known(value) && (is_copy || is_kept) =>
            {
                let parts = self.list_data(value, kind)?;
                self.add_constant(parts, size)
            }
            (TypedKind::List(_) | TypedKind::StringConstant(_), _) => {
                self.translate_own(value, kind, size)?
            }
            (_, KnownKind::Structure(_)) => {
                let is_own = is_result(value);
                let is_changed = (is_copy || is_operator)
                    && later.iter().any(|next| next.has_effect());
                // With in, a variable itself is passed. If the function
                // changes it, it sees that, but not for any other value.
                let is_value = !is_copy && !value.is_in_memory();
                if !is_own && (is_changed || is_value) {
                    self.translate_own(value, kind, size)?
                } else {
                    self.translate_address(value, false)?
                }
            }
            _ => self.translate_value(value)?,
        };
        for next in later {
            address = self.save_value(address, next);
        }
        Ok(if is_copy {
            CallArgument::Bytes(size, address)
        } else {
            CallArgument::Value(address)
        })
    }

    /// Find the type that an argument has in memory.
    ///
    /// # Arguments
    /// * `value` - The argument.
    /// * `parameter` - What the function wants.
    ///
    /// # Returns
    /// The type of the parameter. For `u8[]`, the argument says how many
    /// elements there are, and as everywhere, a 0 follows a string.
    fn find_argument_type(
        &self,
        value: &Typed,
        parameter: &KnownParameter,
    ) -> KnownKind {
        let kind = match &parameter.known {
            Some(known) if !matches!(known.kind, KnownKind::Array(_, None)) => {
                &known.kind
            }
            _ => &value.known.kind,
        };
        match (&value.kind, kind) {
            (
                TypedKind::StringConstant(characters),
                KnownKind::Array(element, None),
            ) => {
                let count = characters.len() as i64 + 1;
                KnownKind::Array(element.clone(), Some(count))
            }
            _ => kind.clone(),
        }
    }

    /// Find the type of what travels for an argument.
    ///
    /// # Arguments
    /// * `kind` - The type of the argument in memory.
    ///
    /// # Returns
    /// The type, that of an address for a struct or an array.
    fn find_traveling_type(&self, kind: &KnownKind) -> NumberType {
        self.find_type(kind).unwrap_or(ADDRESS_TYPE)
    }

    /// Store a value at a place of its own.
    ///
    /// # Arguments
    /// * `value` - The value.
    /// * `kind` - The type of the place.
    /// * `size` - How many bytes it has.
    ///
    /// # Returns
    /// The address of the place.
    ///
    /// # Errors
    /// Fails at a gap.
    pub(super) fn translate_own(
        &mut self,
        value: &Typed,
        kind: &KnownKind,
        size: i64,
    ) -> Result<Value, Gap> {
        let address = self.add_temporary_item(size);
        self.translate_start(value, kind, address, size)?;
        Ok(address)
    }

    /// Add a temporary place in memory. It exists until the statement ends.
    ///
    /// # Arguments
    /// * `size` - How many bytes it has.
    ///
    /// # Returns
    /// Its address.
    pub(super) fn add_temporary_item(&mut self, size: i64) -> Value {
        let name = self.name_temporary();
        self.items.push(Item {
            name,
            size,
            is_local: true,
            is_temporary: true,
            previous: self.last_temporary_item,
        });
        let item = self.items.len() - 1;
        self.last_temporary_item = Some(item);
        Value::Address(item, 0)
    }
}

#[cfg(test)]
#[path = "../../tests/unit/lowering/test_calls.rs"]
mod tests;
