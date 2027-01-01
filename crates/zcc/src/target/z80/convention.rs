//! Where arguments and results travel.
//!
//! What the source says comes first: `[register(BC)]`, `[returns(DE)]`,
//! `[stack]`. All others use what is left, by a fixed rule. The first byte goes
//! to `A`. The rest goes to `HL`, `DE` and `BC`, in this order, a byte in the
//! lower half. What is left then goes to the stack, one word for each.
//!
//! | Parameters | Slots |
//! |---|---|
//! | `u16 x, u8 c, u8 d` | `HL`, `A`, `E` |
//! | `u16 x, [register(L)] u8 c, u8 d` | `DE`, `L`, `A` |
//!
//! In the second line, `L` is taken, so `x` cannot be in `HL`.
//!
//! Results use the same rule: first that of the function, then those of
//! `out`. For them, there is no stack.
//!
//! The second set and the flags are only used if the source names them.
//!
//! The function that calls and the one that is called both ask here, so they
//! always agree.

use zasm::target::z80::effects::{CARRY, PARITY, SECOND, SIGN, ZERO};

use super::find_register;
use super::instructions::{Condition, RegisterName};
use crate::intermediate::Route;
use crate::target::Register;

/// All registers of the first set that can have a value on its way. The halves
/// of `IX` and `IY` are missing.
const TRAVELING: [RegisterName; 12] = {
    use RegisterName as R;
    [
        R::A,
        R::B,
        R::C,
        R::D,
        R::E,
        R::H,
        R::L,
        R::BC,
        R::DE,
        R::HL,
        R::IX,
        R::IY,
    ]
};

/// The flags with the condition that is met if they are set. A `bool` that is
/// true sets its flag.
const FLAGS: [(u64, Condition); 4] = [
    (CARRY, Condition::Carry),
    (ZERO, Condition::Zero),
    (SIGN, Condition::Sign),
    (PARITY, Condition::ParityEven),
];

/// A slot is where a value travels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    /// In a register.
    Register(RegisterName),
    /// In the flag that this condition asks.
    Flag(Condition),
    /// In this register of the second set, such as `BC'`.
    SecondRegister(RegisterName),
    /// In this flag of the second set.
    SecondFlag(Condition),
    /// In a word on the stack.
    Stack,
}

impl Slot {
    /// Find the slot with the same name in the first set.
    ///
    /// # Returns
    /// `BC` for `BC'`. Nothing if it is not in the second set.
    pub fn find_first(self) -> Option<Self> {
        match self {
            Self::SecondRegister(register) => Some(Self::Register(register)),
            Self::SecondFlag(condition) => Some(Self::Flag(condition)),
            Self::Register(_) | Self::Flag(_) | Self::Stack => None,
        }
    }
}

/// Assign slots to values.
///
/// # Arguments
/// * `sizes` - How many bytes each value has, 1 or 2.
/// * `routes` - What the source says about each.
///
/// # Returns
/// The slot for each value.
///
/// # Errors
/// Fails with a register that is not possible yet.
pub fn assign_slots(
    sizes: &[i64],
    routes: &[Route],
) -> Result<Vec<Slot>, &'static str> {
    use RegisterName as R;
    assert_eq!(sizes.len(), routes.len());
    let named = routes.iter().filter_map(|route| match route {
        Route::Register(register) => Some(register.parts),
        Route::Usual | Route::Stack => None,
    });
    let taken = named.fold(0, |all, parts| all | parts);
    let is_free = |register: RegisterName| get_parts(register) & taken == 0;
    let mut byte = Some(R::A).filter(|register| is_free(*register));
    let words = [(R::HL, R::L), (R::DE, R::E), (R::BC, R::C)].into_iter();
    let mut words = words.filter(|(word, _)| is_free(*word));
    let mut slots = Vec::new();
    for (size, route) in sizes.iter().zip(routes) {
        let register = match route {
            Route::Register(register) => {
                slots.push(find_slot(register)?);
                continue;
            }
            Route::Stack => None,
            Route::Usual if *size == 1 && byte.is_some() => byte.take(),
            Route::Usual => words
                .next()
                .map(|(word, half)| if *size == 1 { half } else { word }),
        };
        slots.push(register.map_or(Slot::Stack, Slot::Register));
    }
    Ok(slots)
}

/// Find the slot for a register that the source names.
///
/// # Arguments
/// * `register` - The register.
///
/// # Returns
/// The slot.
///
/// # Errors
/// Fails if it is not possible yet.
fn find_slot(register: &Register) -> Result<Slot, &'static str> {
    let is_second = register.parts >> SECOND != 0;
    let parts = match is_second {
        true => register.parts >> SECOND,
        false => register.parts,
    };
    let mut flags = FLAGS.iter();
    if let Some((_, condition)) = flags.find(|(part, _)| *part == parts) {
        return Ok(match is_second {
            true => Slot::SecondFlag(*condition),
            false => Slot::Flag(*condition),
        });
    }
    let mut names = TRAVELING.into_iter();
    let name = names.find(|name| get_parts(*name) == parts);
    let name = name.ok_or("halves of IX and IY")?;
    Ok(match is_second {
        true => Slot::SecondRegister(name),
        false => Slot::Register(name),
    })
}

/// Get what a register consists of.
///
/// # Arguments
/// * `register` - The register.
///
/// # Returns
/// Its parts, as in the table of effects.
pub fn get_parts(register: RegisterName) -> u64 {
    let register = find_register(&format!("{register:?}"));
    register.expect("a name of the list").parts
}

/// Get the pair that a register belongs to, because the stack only takes
/// pairs.
///
/// # Arguments
/// * `register` - The register.
///
/// # Returns
/// The pair. One with 16 bits is its own.
pub fn get_pair(register: RegisterName) -> RegisterName {
    use RegisterName as R;
    match register {
        R::A => R::AF,
        R::B | R::C => R::BC,
        R::D | R::E => R::DE,
        R::H | R::L => R::HL,
        _ => register,
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/target/z80/test_convention.rs"]
mod tests;
