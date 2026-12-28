//! Where arguments and results travel, if the source does not say it.
//!
//! The first byte goes to `A`. All others go to `HL`, `DE` and `BC`, in this
//! order, a byte in the lower half. What is left goes to the stack, one word
//! for each. `f(u16 x, u8 c, u8 d)` gets `x` in `HL`, `c` in `A` and `d` in
//! `E`.
//!
//! Results use the same rule: first that of the function, then those of
//! `out`. For them, there is no stack.
//!
//! The function that calls and the one that is called both ask here, so they
//! always agree.

use super::instructions::RegisterName;

/// Assign registers to values.
///
/// # Arguments
/// * `sizes` - How many bytes each value has, 1 or 2.
///
/// # Returns
/// The register for each value. Nothing for one that is left.
pub fn assign_registers(sizes: &[i64]) -> Vec<Option<RegisterName>> {
    use RegisterName as R;
    let mut byte = Some(R::A);
    let mut words = [(R::HL, R::L), (R::DE, R::E), (R::BC, R::C)].into_iter();
    let registers = sizes.iter().map(|size| {
        if *size == 1 && byte.is_some() {
            return byte.take();
        }
        let (word, half) = words.next()?;
        Some(if *size == 1 { half } else { word })
    });
    registers.collect()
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
