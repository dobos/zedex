//! Finding and loading the debug files that belong to programs.

use emulator::debugger::Debugger;
use emulator::debugger::symbols::SymbolTable;

use crate::files::{FileAccess, UserFile};

/// Load the names in a debug file.
///
/// # Arguments
/// * `debugger` - The debugger that receives them.
/// * `files` - Access to the files of the user.
/// * `file` - The debug file.
///
/// # Returns
/// The number of names.
///
/// # Errors
/// Fails if the file cannot be read or is no debug file.
pub fn load_symbols(
    debugger: &mut Debugger,
    files: &FileAccess,
    file: &UserFile,
) -> Result<usize, String> {
    let table = read_table(files, file)?;
    let count = table.count_names();
    debugger.symbols.add_table(&files.describe(file), table);
    Ok(count)
}

/// Load the names that belong to a program, if there are any.
///
/// # Arguments
/// * `debugger` - The debugger that receives them.
/// * `files` - Access to the files of the user.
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
    files: &FileAccess,
    program: &UserFile,
    address: Option<u16>,
) -> String {
    let file = program.get_debug_file();
    if file == *program {
        return String::new();
    }
    let time = match files.check(&file) {
        Ok(Some(time)) => time,
        Ok(None) => return String::new(),
        Err(error) => return format!("no names loaded: {error}\n"),
    };
    let name = files.describe(&file);
    let table = match read_table(files, &file) {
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
    // The assembler writes the debug file last.
    let program_time = files.check(program).unwrap_or(None);
    let warning = if program_time.is_some_and(|other| time < other) {
        "careful, the names are older than the program\n"
    } else {
        ""
    };
    format!("{count} names loaded from {name} (decimal)\n{warning}")
}

/// Read a debug file.
///
/// # Arguments
/// * `files` - Access to the files of the user.
/// * `file` - The file.
///
/// # Returns
/// The names.
///
/// # Errors
/// Fails if the file cannot be read or is no debug file.
fn read_table(
    files: &FileAccess,
    file: &UserFile,
) -> Result<SymbolTable, String> {
    let bytes = files.read(file)?;
    SymbolTable::from_text(&String::from_utf8_lossy(&bytes))
        .map_err(|error| format!("{}: {error}", files.describe(file)))
}
