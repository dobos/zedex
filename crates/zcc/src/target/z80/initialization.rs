//! What `init()` does: the start values of variables that are not stored.
//!
//! A variable in an `extern` section only has an address. What is there after
//! the computer was switched on is random. `init()` clears all that begin with
//! 0 and copies the values of the others. To do both with one `LDIR` each, all
//! of the same kind stand behind each other:
//!
//! ```text
//! [section(RAM)] u8 lives = 3;     section RAM, ..., extern
//! [section(RAM)] u16 score;        score:             } cleared
//! [section(RAM)] u8[100] field;    field:             }
//! [section(RAM)] u8 level = 1;     lives:             } copied
//!                                  level:             }
//! ```
//!
//! The values are where the function with the call is, so they are stored with
//! the program:
//!
//! ```text
//! macro inline_init                init_lives:
//!     LD HL,score                      byte 3
//!     LD DE,score+1                    byte 1
//!     LD BC,101
//!     LD (HL),0
//!     LDIR
//!     LD HL,(init_lives)           2 bytes need no LDIR
//!     LD (lives),HL
//! end macro
//! ```
//!
//! A variable with a fixed address is a block of its own.
//!
//! The instructions take the place of the call. So there is no return address,
//! and a program can use `init()` before it has looked for its memory.

use super::instructions::{Code, INSERTION_START, Line};
use super::writer::Writer;
use crate::intermediate::{
    Data, DataKind, Function, Location, Placement, Section,
};
use crate::target::INITIALIZER_NAME;

/// An initialization is what `init()` does in a program.
pub(super) struct Initialization<'a> {
    /// Where the first function with a call is. The values are in the same
    /// section.
    pub location: Location,
    /// What is set, in the order of the sections.
    blocks: Vec<Block<'a>>,
}

/// A block is a part of an `extern` section that is set at once.
pub(super) struct Block<'a> {
    /// The section.
    section: &'a str,
    /// Its variables, one behind the other. There is at least one.
    pub data: Vec<&'a Data>,
    /// Whether the values are copied. Otherwise, all bytes are 0.
    is_copied: bool,
}

impl Block<'_> {
    /// Count the bytes of a block.
    ///
    /// # Returns
    /// How many it has.
    fn get_size(&self) -> i64 {
        self.data.iter().map(|data| data.size).sum()
    }
}

impl<'a> Initialization<'a> {
    /// Find out what `init()` has to do.
    ///
    /// # Arguments
    /// * `sections` - All sections.
    /// * `codes` - The functions of the program with their instructions.
    /// * `data` - All data.
    ///
    /// # Returns
    /// What it does. Nothing if no function calls it, or if the program has
    /// one of its own.
    pub fn find(
        sections: &'a [Section],
        codes: &[(&Function, Code)],
        data: &[&'a Data],
    ) -> Option<Self> {
        let mut functions = codes.iter();
        if functions.any(|(function, _)| function.name == INITIALIZER_NAME) {
            return None;
        }
        let is_call = |line: &Line| match line {
            Line::Insertion(name) => name == INITIALIZER_NAME,
            _ => false,
        };
        let mut functions = codes.iter();
        let caller = functions.find(|(_, code)| code.lines.iter().any(is_call));
        let (caller, _) = caller?;
        let mut blocks = vec![];
        for section in sections.iter().filter(|section| section.is_external) {
            let (free, fixed): (Vec<_>, Vec<_>) = data
                .iter()
                .copied()
                .filter(|data| {
                    data.kind == DataKind::Variable
                        && data.location.get_section() == Some(&section.name)
                })
                .partition(|data| data.location.get_address().is_none());
            let (copied, cleared): (Vec<_>, Vec<_>) =
                free.into_iter().partition(|data| data.has_start_value());
            let parts = [cleared, copied].into_iter();
            let parts = parts.chain(fixed.into_iter().map(|data| vec![data]));
            let parts = parts.filter(|part| !part.is_empty());
            blocks.extend(parts.map(|data| Block {
                section: &section.name,
                is_copied: data[0].has_start_value(),
                data,
            }));
        }
        // Only the section counts. The address is that of the function.
        let section = caller.location.get_section()?;
        let placement = Some(Placement::Section(section.to_string()));
        let location = Location {
            placement,
            ..caller.location
        };
        Some(Self { location, blocks })
    }

    /// List the blocks of a section.
    ///
    /// # Arguments
    /// * `section` - Its name.
    ///
    /// # Returns
    /// The blocks. All variables of the section are in them.
    pub fn list_blocks(
        &self,
        section: &str,
    ) -> impl Iterator<Item = &Block<'a>> {
        self.blocks.iter().filter(move |b| b.section == section)
    }
}

impl Writer<'_> {
    /// Write what `init()` does.
    ///
    /// # Arguments
    /// * `initialization` - What it is.
    ///
    /// # Returns
    /// A macro. It is empty if there are no variables to set.
    pub(super) fn write_initialization(
        &self,
        initialization: &Initialization,
    ) -> String {
        let blocks = initialization.blocks.iter();
        let blocks = blocks.map(|block| {
            let first = &self.names[&*block.data[0].name];
            let size = block.get_size();
            let lines = if block.is_copied {
                list_copy_lines(first, &self.name_values(block), size)
            } else {
                list_clear_lines(first, size)
            };
            let lines = lines.iter().map(|line| format!("    {line}\n"));
            lines.collect::<String>()
        });
        format!(
            "\nmacro {INSERTION_START}{INITIALIZER_NAME}\n{}end macro\n",
            blocks.collect::<String>()
        )
    }

    /// Write the values that `init()` copies.
    ///
    /// # Arguments
    /// * `initialization` - What it does.
    ///
    /// # Returns
    /// The values of each block with a name, and where they belong.
    pub(super) fn write_start_values<'b>(
        &self,
        initialization: &'b Initialization,
    ) -> Vec<(&'b Location, String)> {
        let blocks = initialization.blocks.iter();
        let blocks = blocks.filter(|block| block.is_copied);
        let blocks = blocks.map(|block| {
            let name = self.name_values(block);
            let values = block.data.iter().map(|data| self.write_bytes(data));
            let values: String = values.collect();
            (&initialization.location, format!("\n{name}:\n{values}"))
        });
        blocks.collect()
    }

    /// Name the values of a block.
    ///
    /// # Arguments
    /// * `block` - The block.
    ///
    /// # Returns
    /// A name that nothing else in the text has.
    fn name_values(&self, block: &Block) -> String {
        let first = &self.names[&*block.data[0].name];
        let mut name = format!("{INITIALIZER_NAME}_{first}");
        let mut used = self.names.values().chain(self.sections.values());
        while used.any(|other| *other == name) {
            name.push('_');
            used = self.names.values().chain(self.sections.values());
        }
        name
    }
}

/// List the instructions that set a block to 0.
///
/// # Arguments
/// * `first` - The name of its first byte.
/// * `size` - How many bytes it has, at least 1.
///
/// # Returns
/// The instructions.
///
/// # Details
/// `LDIR` copies each byte to the one behind it, and the first one is 0. For
/// 1 byte, it would copy nothing, and 0 in `BC` stands for 65536.
fn list_clear_lines(first: &str, size: i64) -> Vec<String> {
    match size {
        1 => vec!["XOR A".to_string(), format!("LD ({first}),A")],
        2 => vec!["LD HL,0".to_string(), format!("LD ({first}),HL")],
        _ => vec![
            format!("LD HL,{first}"),
            format!("LD DE,{first}+1"),
            format!("LD BC,{}", size - 1),
            "LD (HL),0".to_string(),
            "LDIR".to_string(),
        ],
    }
}

/// List the instructions that copy the values of a block.
///
/// # Arguments
/// * `first` - The name of its first byte.
/// * `values` - The name of the values.
/// * `size` - How many bytes it has, at least 1.
///
/// # Returns
/// The instructions.
fn list_copy_lines(first: &str, values: &str, size: i64) -> Vec<String> {
    match size {
        1 => vec![format!("LD A,({values})"), format!("LD ({first}),A")],
        2 => vec![format!("LD HL,({values})"), format!("LD ({first}),HL")],
        _ => vec![
            format!("LD HL,{values}"),
            format!("LD DE,{first}"),
            format!("LD BC,{size}"),
            "LDIR".to_string(),
        ],
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/target/z80/test_initialization.rs"]
mod tests;
