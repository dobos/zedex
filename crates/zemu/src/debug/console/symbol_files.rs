//! Finding and loading the debug files that belong to programs, together
//! with the sources that they name.

use std::time::SystemTime;

use crate::debug::Debugger;
use crate::debug::places::find_mapping;
use crate::debug::symbols::SymbolTable;
use crate::host::files::{FileAccess, UserFile};
use crate::memory::MemoryLayout;

/// Load the names in a debug file.
///
/// # Arguments
/// * `debugger` - The debugger that receives them.
/// * `files` - Access to the files of the user.
/// * `file` - The debug file.
/// * `memory` - Name of the memory in which the program is, or nothing if it
///   is where programs usually are.
///
/// # Returns
/// Text to show, with the number of names.
///
/// # Errors
/// Fails if the file cannot be read or is no debug file, or if the memory is
/// never where the program begins.
pub fn load_symbols(
    debugger: &mut Debugger,
    files: &FileAccess,
    file: &UserFile,
    memory: Option<&str>,
) -> Result<String, String> {
    let mut table = read_table(files, file)?;
    let mut layout = build_usual_layout(debugger);
    if let Some(name) = memory {
        let map = debugger.get_machine().get_memory_map();
        let memory = map
            .find_memory(name)
            .ok_or_else(|| format!("there is no memory {name}, see devices"))?;
        let areas = table.get_areas().iter();
        let start = areas.map(|area| area.start).min().unwrap_or(0) as u16;
        let mapping = find_mapping(map, memory, start).ok_or_else(|| {
            format!("the program begins at {start:04X}, where {name} is never")
        })?;
        if let Some(layout) = &mut layout {
            layout.insert(&mapping);
        }
    }
    let warnings = load_sources(files, file, &mut table);
    let count = table.count_names();
    debugger
        .symbols
        .add_table(&files.describe(file), table, layout);
    Ok(format!("{count} names loaded (decimal)\n{warnings}"))
}

/// Build the layout for a program that is where programs usually are.
///
/// # Arguments
/// * `debugger` - The debugger.
///
/// # Returns
/// The layout, or nothing if the machine has no memory banks.
fn build_usual_layout(debugger: &Debugger) -> Option<MemoryLayout> {
    let map = debugger.get_machine().get_memory_map();
    map.has_banks().then(|| map.build_program_layout())
}

/// Load the names that belong to a program, if there are any.
///
/// # Arguments
/// * `debugger` - The debugger that receives them.
/// * `files` - Access to the files of the user.
/// * `program` - File of the program. The debug file has the same name with
///   the ending `dbg`.
/// * `memory` - Name of the memory that holds the whole program, or nothing
///   if it is where programs usually are.
///
/// # Returns
/// Text to show; empty if there is no debug file.
pub fn load_matching_symbols(
    debugger: &mut Debugger,
    files: &FileAccess,
    program: &UserFile,
    memory: Option<&str>,
) -> String {
    let mut layout = build_usual_layout(debugger);
    let map = debugger.get_machine().get_memory_map();
    if let Some(layout) = &mut layout
        && let Some(memory) = memory.and_then(|name| map.find_memory(name))
    {
        for mapping in map.list_possible_mappings(memory) {
            layout.insert(&mapping);
        }
    }
    load_program_symbols(debugger, files, program, None, layout)
}

/// Load the names that belong to a program in certain memories.
///
/// # Arguments
/// * `debugger` - The debugger that receives them.
/// * `files` - Access to the files of the user.
/// * `program` - File of the program, as for `load_matching_symbols`.
/// * `address` - Where the program was loaded, if the user chose it.
/// * `layout` - In which memories it is, or nothing if the machine has no
///   memory banks.
///
/// # Returns
/// Text to show; empty if there is no debug file.
///
/// # Details
/// A problem with the names is only reported, because the program itself
/// works without them.
pub fn load_program_symbols(
    debugger: &mut Debugger,
    files: &FileAccess,
    program: &UserFile,
    address: Option<u16>,
    layout: Option<MemoryLayout>,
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
    let mut table = match read_table(files, &file) {
        Ok(table) => table,
        Err(error) => return format!("no names loaded: {error}\n"),
    };
    if address.is_some_and(|address| !table.has_address(address)) {
        return format!(
            "no names loaded: {name} belongs to a program at another address\n"
        );
    }
    let source_warnings = load_sources(files, &file, &mut table);
    let count = table.count_names();
    debugger.symbols.add_table(&name, table, layout);
    // The assembler writes the debug file last.
    let program_time = files.check(program).unwrap_or(None);
    let warning = if program_time.is_some_and(|other| time < other) {
        "careful, the names are older than the program\n"
    } else {
        ""
    };
    format!(
        "{count} names loaded from {name} (decimal)\n{warning}{source_warnings}"
    )
}

/// Load the source files of a program.
///
/// # Arguments
/// * `files` - Access to the files of the user.
/// * `debug_file` - The debug file.
/// * `table` - What it says. Receives the texts.
///
/// # Returns
/// Warnings for the user, or an empty text.
///
/// # Details
/// The texts are kept, so that they still fit the program when the user goes
/// on with writing.
fn load_sources(
    files: &FileAccess,
    debug_file: &UserFile,
    table: &mut SymbolTable,
) -> String {
    let mut warnings = String::new();
    let debug_time = files.check(debug_file).unwrap_or(None);
    let paths = table.list_source_paths();
    let paths: Vec<String> = paths.into_iter().map(String::from).collect();
    for path in paths {
        match read_source(files, debug_file, &path) {
            Ok((file, text, time)) => {
                if let Some(location) = file.get_own_path() {
                    table.set_source_location(&path, location);
                }
                table.set_source_text(&path, &text);
                if debug_time.is_some_and(|other| other < time) {
                    warnings += &format!(
                        "careful, {path} is newer than the debug file\n"
                    );
                }
            }
            Err(error) => {
                warnings += &format!("source not loaded: {error}\n");
            }
        }
    }
    warnings
}

/// Find and read a source file.
///
/// # Arguments
/// * `files` - Access to the files of the user.
/// * `debug_file` - The debug file that names it.
/// * `path` - Its path as in the debug file.
///
/// # Returns
/// The file, its text, and when it was changed.
///
/// # Errors
/// Fails if it is in none of the likely places or cannot be read.
fn read_source(
    files: &FileAccess,
    debug_file: &UserFile,
    path: &str,
) -> Result<(UserFile, String, SystemTime), String> {
    let mut problem = None;
    for file in debug_file.list_source_files(path) {
        let Some(time) = files.check(&file)? else {
            continue;
        };
        match files.read(&file) {
            Ok(bytes) => {
                let text = String::from_utf8_lossy(&bytes).into_owned();
                return Ok((file, text, time));
            }
            Err(error) => problem = problem.or(Some(error)),
        }
    }
    Err(problem.unwrap_or_else(|| format!("{path} was not found")))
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
