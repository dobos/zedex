//! Files that tell other programs what a program offers.

use std::path::Path;

use crate::messages::{MessageKind, Problem};
use crate::names::NameKind;
use crate::program::Program;

/// Build a header with all exported names.
///
/// # Arguments
/// * `program` - The program.
/// * `path` - Its main source file.
///
/// # Returns
/// Source lines for `include`: `extern` for addresses, `const` for numbers.
///
/// # Errors
/// Fails if nothing is exported.
pub fn build_header(program: &Program, path: &Path) -> Result<String, Problem> {
    let mut lines = String::new();
    for (name, symbol) in &program.names {
        if !symbol.is_exported {
            continue;
        }
        let value = symbol.value;
        lines += &match symbol.kind {
            NameKind::Constant | NameKind::Field => {
                format!("const {name} = {value}\n")
            }
            _ => {
                format!("extern {name} = 0x{value:04X}{}\n", symbol.interface)
            }
        };
    }
    if lines.is_empty() {
        return Err(MessageKind::MissingExport
            .describe("a header needs at least one export"));
    }
    Ok(format!(
        "; Made by zasm from {}. Do not change it by hand.\n\n{lines}",
        path.file_name().unwrap_or_default().to_string_lossy()
    ))
}
