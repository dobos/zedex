//! Names in `asm` blocks.
//!
//! The target finds them, and here they get their meaning. The text becomes
//! pieces. In this block, `COUNT` is a constant, `border` a variable of the
//! whole program, and `pause` one of the function:
//!
//! ```text
//! LD   A,COUNT            "LD   A,5"
//! LD   (border),A         "LD   (", the address of border, "),A"
//! LD   B,(IX+pause)       "LD   B,(IX", the place of pause, ")"
//! ```
//!
//! A name that nobody knows stays as it is. It can be a label of another
//! block, and otherwise the assembler reports it.
//!
//! A variable of the function needs `IX`, since it has no address while
//! compiling. `LD A,(pause)` would be a wrong place in memory, and the
//! assembler could not find this mistake.

use super::Checker;
use super::checked::CheckedPart;
use super::names::SymbolKind;
use super::values::is_constant_number;
use crate::messages::{MessageKind, Place};
use crate::target::{AssemblyReading, describe_frame_operand, read_assembly};
use crate::tree::{AssemblyText, Storage};

impl Checker<'_> {
    /// Check the text of an `asm` block.
    ///
    /// # Arguments
    /// * `text` - The text.
    ///
    /// # Returns
    /// The text in pieces.
    pub(super) fn check_assembly(
        &mut self,
        text: &AssemblyText,
    ) -> Vec<CheckedPart> {
        let function = self.position.symbol;
        let is_naked = function.is_some_and(|index| self.is_naked(index));
        let reading = read_assembly(&text.bytes);
        self.warn_exits(text, &reading);
        for (word, position) in reading.returns.iter().filter(|_| !is_naked) {
            let message = format!(
                "{word} would take a variable from the stack as the address \
                 to go back to; write return behind the block, or make the \
                 function naked"
            );
            let place = text.find_place(*position);
            self.report(place, MessageKind::WrongAssembly, message);
        }
        let mut parts = Vec::new();
        let mut end = 0;
        for found in reading.names {
            let place = text.find_place(found.range.start);
            let is_framed = found.sign.is_some();
            let number = text.numbers.get(&found.name).copied();
            let part = match number {
                Some(number) => Some(CheckedPart::Text(number.to_string())),
                None => self.resolve_assembly_name(
                    &found.name,
                    place,
                    is_framed,
                    is_naked,
                ),
            };
            let Some(part) = part else {
                continue;
            };
            // The distance has a sign of its own.
            let start = match (&part, found.sign) {
                (CheckedPart::Local(_), Some(sign)) => sign,
                _ => found.range.start,
            };
            let before = String::from_utf8_lossy(&text.bytes[end..start]);
            parts.push(CheckedPart::Text(before.into_owned()));
            parts.push(part);
            end = found.range.end;
        }
        let rest = String::from_utf8_lossy(&text.bytes[end..]);
        parts.push(CheckedPart::Text(rest.into_owned()));
        parts
    }

    /// Warn if the block leaves a `naked inline` function. This would also
    /// leave the function that calls it, and nothing is changed about it.
    ///
    /// # Arguments
    /// * `text` - The text.
    /// * `reading` - What is in it.
    fn warn_exits(&mut self, text: &AssemblyText, reading: &AssemblyReading) {
        let Some(index) = self.position.symbol else {
            return;
        };
        let function = self.get_function(index);
        if !function.is_some_and(|found| found.is_inserted()) {
            return;
        }
        let name = self.symbols[index].name;
        for (word, position) in &reading.returns {
            let message = format!(
                "{name} is inline, so {word} goes back from the function \
                 that calls it; at the end of {name}, nothing is needed"
            );
            let place = text.find_place(*position);
            self.warn(place, MessageKind::EarlyExit, message);
        }
        // Who never comes back has to go somewhere.
        if self.has_attribute(index, "noreturn") {
            return;
        }
        for (word, position) in &reading.exits {
            let message = format!(
                "{name} is inline, so {word} leaves the function that calls \
                 it; only local labels such as .next are inside"
            );
            let place = text.find_place(*position);
            self.warn(place, MessageKind::EarlyExit, message);
        }
    }

    /// Find the meaning of a name in an `asm` block.
    ///
    /// # Arguments
    /// * `name` - The name.
    /// * `place` - Where it is.
    /// * `is_framed` - Whether a variable in the frame can be there.
    /// * `is_naked` - Whether the function is naked.
    ///
    /// # Returns
    /// What takes its place. Nothing if it stays, also after a mistake.
    fn resolve_assembly_name(
        &mut self,
        name: &str,
        place: Place,
        is_framed: bool,
        is_naked: bool,
    ) -> Option<CheckedPart> {
        if let Some((index, local)) = self.position.scopes.find_with_index(name)
        {
            // Without a type, there was a mistake in it.
            let known = local.known.as_ref()?;
            if is_constant_number(known) && local.word == "const" {
                return Some(CheckedPart::Text(local.value?.to_string()));
            }
            let text = match (is_naked, local.is_static) {
                (true, _) => format!(
                    "{name} is only in its register, because a naked function \
                     has no place for variables"
                ),
                (false, true) if is_framed => format!(
                    "{name} always has the same address, so it is written \
                     ({name})"
                ),
                (false, false) if !is_framed => format!(
                    "{name} belongs to the function and has no fixed address, \
                     so it is written {}",
                    describe_frame_operand(name)
                ),
                _ => return Some(CheckedPart::Local(index)),
            };
            self.report(place, MessageKind::WrongAssembly, text);
            return None;
        }
        let (index, symbol) = self.find_symbol(name)?;
        let is_number = match symbol.kind {
            SymbolKind::EnumValue(..) => true,
            SymbolKind::Function(function) if function.is_inline => {
                let text = format!(
                    "{name} is inline, so its address cannot be used, and \
                     assembly would need it"
                );
                self.report(place, MessageKind::InlineAddress, text);
                return None;
            }
            SymbolKind::Function(_) => false,
            SymbolKind::Variable(variables, _) => {
                let known = self.find_type(index)?;
                is_constant_number(&known)
                    && variables.storage != Storage::External
            }
            _ => return None,
        };
        Some(if is_number {
            CheckedPart::Text(self.find_symbol_value(index)?.to_string())
        } else {
            CheckedPart::Name(name.to_string())
        })
    }
}

#[cfg(test)]
#[path = "../../tests/unit/checker/test_assembly.rs"]
mod tests;
