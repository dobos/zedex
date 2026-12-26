//! A listing shows the source together with the machine code.

use std::io::{self, Write};
use std::path::Path;

use crate::program::{Program, ProgramLine};

/// How many bytes one row shows.
const ROW_SIZE: usize = 4;
/// How many rows a line of the source gets at most.
const ROW_LIMIT: usize = 4;

/// Write a listing.
///
/// # Arguments
/// * `program` - The program.
/// * `output` - Where the listing goes.
///
/// # Errors
/// Fails if the output does not accept it.
///
/// # Details
/// The source is copied byte by byte, because comments can have any encoding.
/// Lines that a macro or a repetition inserts have a `+` behind their number.
pub fn write_listing(
    program: &Program,
    output: &mut impl Write,
) -> io::Result<()> {
    let mut path: Option<&Path> = None;
    for line in &program.lines {
        if path != Some(&line.path) {
            path = Some(&line.path);
            writeln!(output, "; {}", line.path.display())?;
            writeln!(output, "; address, bytes, T-states, line, source")?;
        }
        write_line(line, output)?;
    }
    Ok(())
}

/// Write a line of the source with its machine code.
///
/// # Arguments
/// * `line` - The line.
/// * `output` - Where the listing goes.
///
/// # Errors
/// Fails if the output does not accept it.
fn write_line(line: &ProgramLine, output: &mut impl Write) -> io::Result<()> {
    let mut rows = line.bytes.chunks(ROW_SIZE).map(format_bytes);
    let address = match line.address {
        Some(address) => format!("{address:04X}"),
        None => String::new(),
    };
    let bytes = match line.value {
        Some(value) => format!("= {value}"),
        None => rows.next().unwrap_or_default(),
    };
    let time = line.time.map(|time| time.to_string()).unwrap_or_default();
    let mark = if line.is_inserted { '+' } else { ' ' };
    let number = line.number;
    let mut row =
        format!("{address:<4}  {bytes:<11}  {time:>5}  {number:>5}{mark} ")
            .into_bytes();
    row.extend(&line.text);
    output.write_all(row.trim_ascii_end())?;
    writeln!(output)?;
    for row in rows.take(ROW_LIMIT - 1) {
        writeln!(output, "      {row}")?;
    }
    if line.bytes.len() > ROW_SIZE * ROW_LIMIT {
        writeln!(output, "      ... {} bytes", line.bytes.len())?;
    }
    Ok(())
}

/// Format bytes as hexadecimal numbers.
///
/// # Arguments
/// * `bytes` - The bytes.
///
/// # Returns
/// The numbers with spaces between them.
fn format_bytes(bytes: &[u8]) -> String {
    let numbers: Vec<_> =
        bytes.iter().map(|byte| format!("{byte:02X}")).collect();
    numbers.join(" ")
}
