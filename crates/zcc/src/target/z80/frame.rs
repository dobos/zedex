//! The stack frame: where the variables of a function are.
//!
//! Each call of a function gets some bytes on the stack, and `IX` has their
//! address while the function runs. For `u8 f(u16 value)` with a local
//! `u8 count`:
//!
//! ```text
//! IX+4       arguments that did not fit into registers
//! IX+2       the return address
//! IX+0       IX of the caller
//! IX-2       value, which came in HL
//! IX-3       count     <- SP
//! ```
//!
//! Arguments come in registers (D38), or on the stack with one word for each;
//! `convention` knows where. A struct that is passed by value is always on the
//! stack, with all its bytes. The function uses it there.
//!
//! A function begins with pushing these registers, so they are the first
//! variables of the frame. `A` can only be pushed together with the flags,
//! which costs one byte that nobody uses.
//!
//! Instructions reach only 128 bytes, and a long calculation has many temporary
//! values. Most of them are needed only for a moment, so those that are never
//! needed at the same time share a place. Variables of the source have places
//! of their own, so that the debugger can show them.

use super::convention::{Slot, assign_slots, get_pair};
use super::copies::compute_padded_size;
use super::instructions::{Operand, RegisterName};
use crate::intermediate::{ADDRESS_TYPE, Function, Parameter, Route};
use crate::liveness::find_conflicts;

/// Where the first argument on the stack is.
const FIRST_STACK_ARGUMENT: i64 = 4;

/// How far a variable can be from `IX`. An instruction has one byte with a
/// sign for the distance.
const REACH: std::ops::RangeInclusive<i64> = -128..=127;

/// A frame says where all variables of a function are, as distances from `IX`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Frame {
    /// The lowest byte of each variable.
    pub variables: Vec<i64>,
    /// The first byte of each item, or nothing if it is not in the frame.
    pub items: Vec<Option<i64>>,
    /// Where each argument is when the function begins: in a register, or in
    /// two bytes on the stack.
    pub arguments: Vec<(usize, Operand)>,
    /// The registers with arguments, in the order in which they are pushed.
    pub pushed: Vec<RegisterName>,
    /// How many bytes there are below them.
    pub reserved: i64,
}

impl Frame {
    /// Build the frame of a function.
    ///
    /// # Arguments
    /// * `function` - The function.
    ///
    /// # Returns
    /// The frame. Nothing if a variable would be too far away.
    pub fn build(function: &Function) -> Option<Self> {
        let mut places = vec![None; function.variables.len()];
        let mut arguments = Vec::new();
        let mut pushed = Vec::new();
        let mut above = FIRST_STACK_ARGUMENT;
        let mut below = 0;
        let mut copies = vec![None; function.items.len()];
        let inputs = function.parameters.iter();
        let inputs = inputs.filter(|p| !matches!(p, Parameter::Output(_)));
        let routes = inputs.clone().zip(&function.convention.arguments);
        let (sizes, routes): (Vec<_>, Vec<_>) = routes
            .map(|(parameter, route)| match find_input(parameter) {
                Some(variable) => {
                    (function.variables[variable].kind.get_size(), *route)
                }
                None => (ADDRESS_TYPE.get_size(), Route::Stack),
            })
            .unzip();
        let slots = assign_slots(&sizes, &routes);
        let slots = slots.expect("the checker only allows usual registers");
        for (parameter, slot) in inputs.zip(slots) {
            if let Parameter::Bytes(item) = *parameter {
                copies[item] = Some(above);
                above += compute_padded_size(function.items[item].size);
                continue;
            }
            let variable = find_input(parameter).expect("it has a value");
            let Slot::Register(register) = slot else {
                arguments.push((variable, Operand::Frame(above)));
                places[variable] = Some(above);
                above += 2;
                continue;
            };
            arguments.push((variable, register.into()));
            let pair = get_pair(register);
            let index = pushed.iter().position(|other| *other == pair);
            // Both halves of a pair can have a value of their own.
            let index = index.unwrap_or_else(|| {
                pushed.push(pair);
                below -= 2;
                pushed.len() - 1
            });
            let is_upper = {
                use RegisterName as R;
                matches!(register, R::A | R::B | R::D | R::H)
            };
            let place = -2 * (index as i64 + 1) + i64::from(is_upper);
            places[variable] = Some(place);
        }
        let end = below;
        for (place, variable) in places.iter_mut().zip(&function.variables) {
            if place.is_none() && !variable.is_temporary {
                below -= variable.kind.get_size();
                *place = Some(below);
            }
        }
        assign_places(function, below, &mut places);
        let variables: Vec<i64> = places.into_iter().flatten().collect();
        below = variables.iter().copied().fold(below, i64::min);
        let last = variables.iter().copied().fold(0, i64::max) + 1;
        if !REACH.contains(&below) || !REACH.contains(&last) {
            return None;
        }
        // Their addresses are calculated, so they can be far away.
        let mut items = copies;
        for (place, item) in items.iter_mut().zip(&function.items) {
            if place.is_none() && item.is_local && !item.is_temporary {
                below -= item.size;
                *place = Some(below);
            }
        }
        below = assign_temporary_items(function, below, &mut items);
        Some(Self {
            variables,
            items,
            arguments,
            pushed,
            reserved: end - below,
        })
    }

    /// Check whether the function needs no frame.
    ///
    /// # Returns
    /// True if it has no variables at all, also not on the stack.
    pub fn is_empty(&self) -> bool {
        self.variables.is_empty() && self.items.iter().all(Option::is_none)
    }

    /// Describe where all variables are.
    ///
    /// # Arguments
    /// * `function` - The function of this frame.
    ///
    /// # Returns
    /// The text, such as `value at IX-2, count at IX-3`.
    pub fn describe(&self, function: &Function) -> String {
        let variables = function.variables.iter().zip(&self.variables);
        let variables = variables.map(|(variable, place)| {
            format!("{} at IX{place:+}", variable.name)
        });
        let items = function.items.iter().zip(&self.items);
        // A parameter whose address is taken has both: it is copied there.
        let items = items.filter_map(|(item, place)| {
            place.map(|place| format!("{} in memory at IX{place:+}", item.name))
        });
        variables.chain(items).collect::<Vec<_>>().join(", ")
    }
}

/// Find the variable that has the value of a parameter at the start.
///
/// # Arguments
/// * `parameter` - The parameter.
///
/// # Returns
/// The variable. Nothing for a further result, or for a struct that is
/// passed as a copy.
fn find_input(parameter: &Parameter) -> Option<usize> {
    match *parameter {
        Parameter::Input(variable) | Parameter::ResultAddress(variable) => {
            Some(variable)
        }
        Parameter::Output(_) | Parameter::Bytes(_) => None,
    }
}

/// Give all variables a place that have none yet.
///
/// # Arguments
/// * `function` - The function.
/// * `top` - The places go downwards from here.
/// * `places` - The lowest byte of each variable.
///
/// # Details
/// Each variable gets the highest place in which nothing is that is needed at
/// the same time. This is not always the best possible way, but simple.
fn assign_places(function: &Function, top: i64, places: &mut [Option<i64>]) {
    let get_size = |index: usize| function.variables[index].kind.get_size();
    let conflicts = find_conflicts(function);
    for index in 0..places.len() {
        if places[index].is_some() {
            continue;
        }
        let size = get_size(index);
        let others = conflicts[index].iter();
        let taken: Vec<_> = others
            .filter_map(|other| {
                let place = places[*other]?;
                Some(place..place + get_size(*other))
            })
            .collect();
        let mut place = top - size;
        while let Some(other) = taken
            .iter()
            .find(|other| other.start < place + size && place < other.end)
        {
            place = other.start - size;
        }
        places[index] = Some(place);
    }
}

/// Give the items without a name their places.
///
/// # Arguments
/// * `function` - The function.
/// * `top` - The places go downwards from here.
/// * `places` - The lowest byte of each item.
///
/// # Returns
/// The lowest byte of all.
///
/// # Details
/// Each statement begins at the top again, because those of the statement
/// before it are not needed any more. So the largest statement decides how much
/// memory all of them need:
///
/// ```text
/// print($"n = {n}");           t1 (10)            top - 10
/// print($"{n}", $"{n}!");      t2 (6), t3 (7)     top - 6, top - 13
/// ```
fn assign_temporary_items(
    function: &Function,
    top: i64,
    places: &mut [Option<i64>],
) -> i64 {
    let mut lowest = top;
    for (index, item) in function.items.iter().enumerate() {
        if item.is_temporary {
            let above = item.previous.and_then(|other| places[other]);
            let place = above.unwrap_or(top) - item.size;
            places[index] = Some(place);
            lowest = lowest.min(place);
        }
    }
    lowest
}

#[cfg(test)]
#[path = "../../../tests/unit/target/z80/test_frame.rs"]
mod tests;
