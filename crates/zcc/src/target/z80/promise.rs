//! What a function or an `asm` block does to the registers.
//!
//! Two attributes promise something to the caller. Each has a list, or it
//! stands alone and means all registers:
//!
//! | Written as | After the call, these are not valid any more |
//! |---|---|
//! | nothing | all |
//! | `[destroys(AF, BC)]` | `AF` and `BC` |
//! | `[restores(BC, DE)]` | all but `BC` and `DE` |
//! | `[destroys(AF)] [restores(BC)]` | all but `BC` |
//! | `[destroys]` | all, the same as nothing |
//! | `[restores]` | none |
//!
//! So `restores` is always right about the registers that it names, and what
//! neither of them names is destroyed if there is a `restores`. A register with
//! a result has the result, whatever the lists say.
//!
//! `IX`, `IY` and `SP` do not take part, because every function keeps them.
//!
//! The general part of the compiler passes the names on and asks questions. It
//! never sees which registers a promise is about.

use std::fmt;

use super::registers::{
    Register, find_largest, find_register, get_promised_parts,
};

/// A promise is what the source says about the registers of a function or of
/// an `asm` block.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Promise {
    /// What `destroys` names. Empty if it stands alone, nothing if it is not
    /// there.
    destroys: Option<Vec<&'static Register>>,
    /// The same for `restores`.
    restores: Option<Vec<&'static Register>>,
}

impl Promise {
    /// Read the lists of both attributes.
    ///
    /// # Arguments
    /// * `destroys` - The names behind `destroys`. None if it stands alone,
    ///   nothing if it is not there.
    /// * `restores` - The same for `restores`.
    ///
    /// # Returns
    /// The promise, without names that are no registers.
    pub fn read(destroys: Option<&[&str]>, restores: Option<&[&str]>) -> Self {
        let find_list = |names: &[&str]| {
            names
                .iter()
                .filter_map(|name| find_register(name))
                .collect()
        };
        Self {
            destroys: destroys.map(find_list),
            restores: restores.map(find_list),
        }
    }

    /// Check whether the source says anything at all.
    ///
    /// # Returns
    /// True if there is at least one of the attributes.
    pub fn is_given(&self) -> bool {
        self.destroys.is_some() || self.restores.is_some()
    }

    /// Find out what is not valid any more, except for results.
    ///
    /// # Returns
    /// The parts of the processor, one bit for each.
    pub(super) fn find_destroyed(&self) -> u64 {
        match (&self.destroys, &self.restores) {
            (_, Some(restores)) => {
                get_promised_parts() & !combine_parts(restores)
            }
            (Some(destroys), None) => combine_parts(destroys),
            (None, None) => get_promised_parts(),
        }
    }

    /// Find a register that is in both lists.
    ///
    /// # Returns
    /// Its name, or words for all of them. Nothing if the lists fit together.
    pub fn find_conflict(&self) -> Option<&'static str> {
        let destroys = self.destroys.as_ref()?;
        let restores = self.restores.as_ref()?;
        let common = combine_parts(destroys) & combine_parts(restores);
        if common == 0 {
            return None;
        }
        let mut names = restores.iter().chain(destroys);
        let name = names.find(|register| register.parts & common != 0);
        Some(name.map_or("every register", |register| register.get_name()))
    }

    /// Find a register that this promise destroys, but not another one.
    ///
    /// # Arguments
    /// * `allowed` - The other promise.
    ///
    /// # Returns
    /// Words that describe it. Nothing if this one promises at least as much.
    pub fn find_excess(&self, allowed: &Self) -> Option<String> {
        let excess = self.find_destroyed() & !allowed.find_destroyed();
        if excess == 0 {
            return None;
        }
        if !self.is_given() {
            let text = "it promises nothing, so it can destroy every register";
            return Some(text.to_string());
        }
        let register = find_largest(excess)?;
        Some(format!("it can also destroy {}", register.get_name()))
    }
}

impl fmt::Display for Promise {
    /// Write the lists, such as `destroys AF, restores BC, DE`.
    ///
    /// # Arguments
    /// * `output` - Where the text goes.
    ///
    /// # Returns
    /// Whether it worked.
    ///
    /// # Errors
    /// Fails if nothing can be written there.
    fn fmt(&self, output: &mut fmt::Formatter<'_>) -> fmt::Result {
        let lists =
            [("destroys", &self.destroys), ("restores", &self.restores)];
        let lists = lists.iter().filter_map(|(word, list)| {
            let names =
                list.as_ref()?.iter().map(|register| register.get_name());
            let names = names.collect::<Vec<_>>().join(", ");
            let names = if names.is_empty() { "all" } else { &names };
            Some(format!("{word} {names}"))
        });
        write!(output, "{}", lists.collect::<Vec<_>>().join(", "))
    }
}

/// Combine the parts of the registers in a list.
///
/// # Arguments
/// * `registers` - The list. An empty one means all registers.
///
/// # Returns
/// The parts.
fn combine_parts(registers: &[&Register]) -> u64 {
    if registers.is_empty() {
        return get_promised_parts();
    }
    registers.iter().fold(0, |all, next| all | next.parts)
}

#[cfg(test)]
#[path = "../../../tests/unit/target/z80/test_promise.rs"]
mod tests;
