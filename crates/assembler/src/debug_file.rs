//! Files that tell the debugger about names and source lines.
//!
//! The debugger reads them in `emulator::debugger::symbols`. One fact per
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
//! ```

use std::path::Path;

use crate::names::NameKind;
use crate::program::Program;

/// Build a debug file.
///
/// # Arguments
/// * `program` - The program.
///
/// # Returns
/// Contents of the file.
pub fn build_debug_file(program: &Program) -> String {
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
    text + &build_source_lines(program)
}

/// Build the part of a debug file that connects code with the source.
///
/// # Arguments
/// * `program` - The program.
///
/// # Returns
/// The files, and the line of each instruction.
fn build_source_lines(program: &Program) -> String {
    let mut text = String::new();
    let mut files: Vec<&Path> = Vec::new();
    for line in &program.lines {
        let (Some(address), Some(_)) = (line.address, line.time) else {
            continue;
        };
        let own_place = ("code", &line.path, line.number);
        let origin = line.origin.as_ref();
        let origin = origin.map(|(path, number)| ("origin", path, *number));
        for (kind, path, number) in [Some(own_place), origin].iter().flatten() {
            let known = files.iter().position(|other| other == path);
            let file = known.unwrap_or_else(|| {
                files.push(path);
                text += &format!("file {} {}\n", files.len(), path.display());
                files.len() - 1
            });
            text += &format!(
                "{kind} {address:04X} {:X} {} {number}\n",
                line.bytes.len(),
                file + 1
            );
        }
    }
    text
}
