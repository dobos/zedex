//! Files that tell the debugger about names and source lines.
//!
//! The debugger reads them in `zemu::debug::symbols`. One fact per
//! line; addresses and sizes are hexadecimal, values and line numbers
//! decimal. A name or path is always last, because paths can have spaces:
//!
//! ```text
//! zasm-debug 1
//! area 8000 17 code            start, size, section (can be missing)
//! shared C000 2000             memory of several parts loaded in turn
//! label 8010 main.next         address, name
//! proc 8000 15 main            address, size, name
//! external 0010 rom_print      address, name
//! constant 24 LIMIT            value, name
//! file 1 hello.asm             number, path
//! code 8000 2 1 5              address, size, file, line
//! origin 8000 2 2 12           the same for the source of a compiler
//! used 8010 C 1 77             all code of one use of a macro, and its line
//! type 1 u8                    number, description
//! type 2 pointer 1             the numbers in it are those of other types
//! variable 8010 C 1 frame -3 count
//!                              address, size, type, place, name
//! ```
//!
//! `code` gives the line inside of the macro. A `used` for a macro in a macro
//! follows that of the outer one. Older files have no `used`. If a compiler
//! has written the use, its file and line are those of the compiled source.
//!
//! The last two are from a compiler. The descriptions of types are:
//!
//! ```text
//! u8, i8, u16, i16, bool, char, void, function
//! pointer 1                    to type 1
//! array 1 20                   20 of type 1, or 0 if nobody knows how many
//! string 1 20                  a string in 20 of type 1, the last one for the
//!                              0 at its end; or 0 if its size travels with it
//! string_address 1             the address of a string that can only be read
//! struct 3 Ball 0:1:x 1:4:y    size, name, then offset, type and name of
//!                              each field
//! ```
//!
//! If the size of the string `line` travels with it, the variable `line.size`
//! has it. No name of the source has a point, so debuggers can hide it.
//!
//! A variable is at its place while the code in the range runs. The place is
//! `address 8010`, `frame -3` for a distance from `IX`, or `reference -3` if
//! only the address of the variable is there. A variable can have several
//! ranges. For one that the whole program knows, it is all memory.
//!
//! The text that a compiler wrote may not exist as a file. Then its code only
//! has the `origin`.

use std::iter;
use std::ops::Range;
use std::path::Path;
use std::rc::Rc;

use crate::names::NameKind;
use crate::program::{DebugFact, MacroUse, Program, VariableHome};

/// A file list gives each source file a number.
#[derive(Default)]
struct FileList<'a> {
    files: Vec<&'a Path>,
}

impl<'a> FileList<'a> {
    /// Find the number of a file, or give it one.
    ///
    /// # Arguments
    /// * `path` - The file.
    /// * `text` - Receives a line about the file if it is new.
    ///
    /// # Returns
    /// The number, counted from 1.
    fn find_number(&mut self, path: &'a Path, text: &mut String) -> usize {
        let known = self.files.iter().position(|other| *other == path);
        if let Some(index) = known {
            return index + 1;
        }
        self.files.push(path);
        let number = self.files.len();
        *text += &format!("file {number} {}\n", path.display());
        number
    }
}

/// A macro range is code that one use of a macro has inserted.
struct MacroRange<'a> {
    macro_use: &'a Rc<MacroUse>,
    addresses: Range<i32>,
    /// True if there are instructions and not only data.
    has_code: bool,
}

/// Build a debug file.
///
/// # Arguments
/// * `program` - The program.
/// * `has_text` - Whether the source of the assembler can be read. If not,
///   only the lines of the compiler are useful.
///
/// # Returns
/// Contents of the file.
pub fn build_debug_file(program: &Program, has_text: bool) -> String {
    let mut text = String::from("zasm-debug 1\n");
    for area in &program.areas {
        let size = area.end - area.start;
        let line = format!("area {:04X} {size:X} {}", area.start, area.name);
        text += line.trim_end();
        text.push('\n');
    }
    for (index, part) in program.parts.iter().enumerate() {
        let others = program.parts[index + 1..].iter();
        let images = others.map(|part| &part.image).chain(&program.image);
        for other in images {
            if let Some((start, end)) = part.image.find_overlap(other) {
                text += &format!("shared {start:04X} {:X}\n", end - start);
            }
        }
    }
    for (name, symbol) in &program.names {
        let value = symbol.value;
        text += &match symbol.kind {
            NameKind::Label => format!("label {value:04X} {name}\n"),
            NameKind::Routine => {
                let size = symbol.size.unwrap_or(0);
                format!("proc {value:04X} {size:X} {name}\n")
            }
            NameKind::External => format!("external {value:04X} {name}\n"),
            NameKind::Constant | NameKind::Field => {
                format!("constant {value} {name}\n")
            }
            // These have no value.
            NameKind::Struct | NameKind::Section => String::new(),
        };
    }
    text + &build_source_lines(program, has_text) + &build_facts(program)
}

/// Build the part of a debug file that connects code with the source.
///
/// # Arguments
/// * `program` - The program.
/// * `has_text` - Whether the source of the assembler can be read.
///
/// # Returns
/// The files, the line of each instruction and the uses of macros.
fn build_source_lines(program: &Program, has_text: bool) -> String {
    let mut text = String::new();
    let mut files = FileList::default();
    for line in &program.lines {
        let (Some(address), Some(_)) = (line.address, line.time) else {
            continue;
        };
        let own_place = ("code", &line.path, line.number);
        let origin = line.origin.as_ref();
        let origin = origin.map(|(path, number)| ("origin", path, *number));
        let own_place = (has_text || origin.is_none()).then_some(own_place);
        for (kind, path, number) in [own_place, origin].iter().flatten() {
            let file = files.find_number(path, &mut text);
            let size = line.bytes.len();
            text += &format!("{kind} {address:04X} {size:X} {file} {number}\n");
        }
    }
    for range in collect_macro_ranges(program) {
        if !range.has_code {
            continue;
        }
        let MacroUse {
            path, line, origin, ..
        } = &**range.macro_use;
        let (path, line) = match origin {
            Some((path, line)) => (path, line),
            None => (path, line),
        };
        let file = files.find_number(path, &mut text);
        let Range { start, end } = range.addresses;
        text += &format!("used {start:04X} {:X} {file} {line}\n", end - start);
    }
    text
}

/// Build the part of a debug file about the variables of a compiler.
///
/// # Arguments
/// * `program` - The program.
///
/// # Returns
/// The types and the variables.
fn build_facts(program: &Program) -> String {
    let facts = program.lines.iter();
    let facts: Vec<_> = facts.filter_map(|l| l.debug_fact.as_ref()).collect();
    let mut text = String::new();
    for (index, fact) in facts.iter().enumerate() {
        let variable = match fact {
            DebugFact::Type(number, description) => {
                text += &format!("type {number} {description}\n");
                continue;
            }
            DebugFact::Variable(variable) => variable,
        };
        let value = variable.value;
        let place = match variable.home {
            VariableHome::Address => format!("address {value:04X}"),
            VariableHome::Frame => format!("frame {value}"),
            VariableHome::Reference => format!("reference {value}"),
            VariableHome::Nowhere => continue,
        };
        let (start, end) = match &variable.routine {
            None => (0, 0x10000),
            Some(routine) => {
                let mut later = facts[index + 1..].iter();
                let next = later.find_map(|fact| match fact {
                    DebugFact::Variable(next)
                        if next.name == variable.name
                            && next.routine == variable.routine =>
                    {
                        Some(next.start)
                    }
                    _ => None,
                });
                let get_end = || {
                    let symbol = program.names.get(routine)?;
                    Some(symbol.value + symbol.size?)
                };
                let end = next.or_else(get_end).unwrap_or(variable.start);
                (variable.start, end)
            }
        };
        if start < end {
            let size = end - start;
            let (kind, name) = (variable.kind, &variable.name);
            text += &format!(
                "variable {start:04X} {size:X} {kind} {place} {name}\n"
            );
        }
    }
    text
}

/// Collect the code that each use of a macro has inserted.
///
/// # Arguments
/// * `program` - The program.
///
/// # Returns
/// The ranges, those of an outer macro before those in it. A use has several
/// ranges if its lines are in several sections.
fn collect_macro_ranges(program: &Program) -> Vec<MacroRange<'_>> {
    let mut ranges: Vec<MacroRange> = Vec::new();
    for line in &program.lines {
        let Some(address) = line.address.filter(|_| !line.bytes.is_empty())
        else {
            continue;
        };
        let end = address + line.bytes.len() as i32;
        let uses: Vec<_> = iter::successors(line.macro_use.as_ref(), |inner| {
            inner.outer.as_ref()
        })
        .collect();
        for macro_use in uses.into_iter().rev() {
            // Those that can go on are among the last ones.
            let known = ranges.iter_mut().rev().find(|range| {
                Rc::ptr_eq(range.macro_use, macro_use)
                    && range.addresses.end == address
            });
            match known {
                Some(range) => {
                    range.addresses.end = end;
                    range.has_code |= line.time.is_some();
                }
                None => ranges.push(MacroRange {
                    macro_use,
                    addresses: address..end,
                    has_code: line.time.is_some(),
                }),
            }
        }
    }
    ranges
}
