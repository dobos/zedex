//! Finding and loading the debug files that belong to programs.

use std::fs;
use std::path::{Path, PathBuf};

use emulator::debugger::Debugger;
use emulator::debugger::symbols::SymbolTable;

use crate::running::read_file;

/// Ending of the names of debug files.
const DEBUG_FILE_ENDING: &str = "dbg";

/// Load the names in a debug file.
///
/// # Arguments
/// * `debugger` - The debugger that receives them.
/// * `path` - The debug file.
///
/// # Returns
/// The number of names.
///
/// # Errors
/// Fails if the file cannot be read or is no debug file.
pub fn load_symbols(
    debugger: &mut Debugger,
    path: &str,
) -> Result<usize, String> {
    let table = read_table(Path::new(path))?;
    let count = table.count_names();
    debugger.symbols.add_table(path, table);
    Ok(count)
}

/// Load the names that belong to a program, if there are any.
///
/// # Arguments
/// * `debugger` - The debugger that receives them.
/// * `program` - File of the program. The debug file has the same name with
///   the ending `dbg`.
/// * `address` - Where the program was loaded, if the user chose it.
///
/// # Returns
/// Text to show; empty if there is no debug file.
///
/// # Details
/// A problem with the names is only reported, because the program itself
/// works without them.
pub fn load_matching_symbols(
    debugger: &mut Debugger,
    program: &Path,
    address: Option<u16>,
) -> String {
    let path = get_debug_path(program);
    if path == program || !path.exists() {
        return String::new();
    }
    let name = path.display().to_string();
    let table = match read_table(&path) {
        Ok(table) => table,
        Err(error) => return format!("no names loaded: {error}\n"),
    };
    if address.is_some_and(|address| !table.has_address(address)) {
        return format!(
            "no names loaded: {name} belongs to a program at another address\n"
        );
    }
    let count = table.count_names();
    debugger.symbols.add_table(&name, table);
    let warning = if is_older(&path, program) {
        "careful, the names are older than the program\n"
    } else {
        ""
    };
    format!("{count} names loaded from {name} (decimal)\n{warning}")
}

/// Get the path of the debug file that belongs to a program.
///
/// # Arguments
/// * `program` - File of the program.
///
/// # Returns
/// The path. The file may not exist.
pub fn get_debug_path(program: &Path) -> PathBuf {
    program.with_extension(DEBUG_FILE_ENDING)
}

/// Read a debug file.
///
/// # Arguments
/// * `path` - The file.
///
/// # Returns
/// The names.
///
/// # Errors
/// Fails if the file cannot be read or is no debug file.
fn read_table(path: &Path) -> Result<SymbolTable, String> {
    let bytes = read_file(path)?;
    SymbolTable::from_text(&String::from_utf8_lossy(&bytes))
        .map_err(|error| format!("{}: {error}", path.display()))
}

/// Check whether a file is older than another one.
///
/// # Arguments
/// * `path` - The file.
/// * `other` - The other file.
///
/// # Returns
/// True if it was written before the other one. The assembler writes the
/// debug file last.
fn is_older(path: &Path, other: &Path) -> bool {
    let get_time = |path: &Path| fs::metadata(path)?.modified();
    match (get_time(path), get_time(other)) {
        (Ok(first), Ok(second)) => first < second,
        _ => false,
    }
}
