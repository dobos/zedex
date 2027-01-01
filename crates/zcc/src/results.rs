//! The files that the compiler writes.
//!
//! The writer makes one text of the whole program, and `zasm` makes everything
//! else of it: machine code, a tape, a listing. It is called as a library, so
//! the text does not have to become a file (D232):
//!
//! ```text
//! game.zc ─ steps ─ instructions ─ text ─ zasm ─ game.tap
//!                                   └─ --assembly game.asm
//! ```

use std::error::Error;
use std::path::{Path, PathBuf};

use zasm::assembler::assemble;
use zasm::messages::MessageKind;
use zasm::program::SourceMessage;
use zasm::results::{
    ResultFile, ResultPaths, build_results, describe_program, write_results,
};
use zasm::sizes::build_size_report;

use crate::lowering::Translation;
use crate::target::{
    Fault, find_assembly_source, find_line_source, find_start, write_program,
};

/// Result settings say what the compiler writes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResultSettings {
    /// The files from the assembler.
    pub paths: ResultPaths,
    /// The text for the assembler.
    pub assembly: Option<PathBuf>,
    /// Whether the size of each function is shown.
    pub has_sizes: bool,
}

/// A failure is a reason why nothing was written.
#[derive(Debug)]
pub enum Failure {
    /// Something in the program is wrong or not possible yet.
    Faults(Vec<Fault>),
    /// The assembler does not accept the text. If the message has a file of
    /// the program, this is about an `asm` block. Otherwise it is a mistake in
    /// the compiler, unless a section is too small.
    Assembler(Vec<SourceMessage>),
    /// A file is wrong or cannot be written.
    Files(Box<dyn Error>),
}

impl ResultSettings {
    /// Check whether the compiler has to write or show anything.
    ///
    /// # Returns
    /// False if it only looks for mistakes.
    pub fn is_wanted(&self) -> bool {
        *self != Self::default()
    }
}

/// Write all files that are wanted.
///
/// # Arguments
/// * `program` - The program.
/// * `settings` - What is wanted.
///
/// # Returns
/// What to show: the size and the place of the program, and with
/// `has_sizes` those of its functions.
///
/// # Errors
/// Fails if the program cannot be written yet or has a mistake, or if a file
/// cannot be written. Then all files are as before. Only the text for the
/// assembler is written if that finds a mistake in it, so that it can be read.
pub fn write_files(
    program: &Translation,
    settings: &ResultSettings,
) -> Result<String, Failure> {
    let start = settings.paths.tap.as_ref().and(find_start(program));
    if let Some(fault) = start {
        return Err(Failure::Faults(vec![fault]));
    }
    let has_variables = settings.paths.debug_file.is_some();
    let text =
        write_program(program, has_variables).map_err(Failure::Faults)?;
    let source = program.paths.first().cloned().unwrap_or_default();
    // Without --assembly, this path is only a name in messages and in the
    // debug file.
    let assembly = settings.assembly.clone();
    let path = assembly.unwrap_or_else(|| source.with_extension("asm"));
    let sources = program.paths.iter().cloned().collect();
    let mut results: Vec<ResultFile> = Vec::new();
    if settings.assembly.is_some() {
        results.push(ResultFile {
            path: path.clone(),
            contents: text.clone().into_bytes(),
        });
    }
    let read_file = |_: &Path| Ok(text.clone().into_bytes());
    let code = match assemble(&path, &read_file) {
        Ok(code) => code,
        Err(mut messages) => {
            for message in &mut messages {
                if let Some((file, line)) =
                    find_assembly_source(program, &text, message.line)
                {
                    message.path = file.to_path_buf();
                    message.line = line;
                }
                let problem = &mut message.problem;
                problem.text =
                    locate_insertion(program, &text, &path, &problem.text);
                // Without a fixed address, it is not the fault of a line.
                let is_placed = match problem.kind {
                    MessageKind::RepeatedAddress => true,
                    MessageKind::SectionFull => text.contains("\nplace 0x"),
                    _ => false,
                };
                if is_placed {
                    locate_placement(program, &text, &path, message);
                }
            }
            write_results(&results, &sources).map_err(Failure::Files)?;
            return Err(Failure::Assembler(messages));
        }
    };
    let built = build_results(
        &code,
        &source,
        &settings.paths,
        settings.assembly.is_some(),
    );
    results.extend(built.map_err(Failure::Files)?);
    write_results(&results, &sources).map_err(Failure::Files)?;
    let mut report = describe_program(&code);
    if settings.has_sizes {
        report += &build_size_report(&code);
    }
    Ok(report)
}

/// Put the line of the source into a message about a `naked inline` function.
///
/// # Arguments
/// * `program` - The program.
/// * `text` - Its text for the assembler.
/// * `path` - The path of this text.
/// * `message` - The message. At its end is where the macro was used, as
///   `(used in game.asm:53)`.
///
/// # Returns
/// The message with `(used in game.zc:12)`. All others stay as they are.
fn locate_insertion(
    program: &Translation,
    text: &str,
    path: &Path,
    message: &str,
) -> String {
    let start = format!("(used in {}:", path.display());
    let found = message.rsplit_once(&start).and_then(|(before, rest)| {
        let number = rest.strip_suffix(')')?.parse().ok()?;
        let (file, line) = find_line_source(program, text, number)?;
        Some(format!("{before}(used in {}:{line})", file.display()))
    });
    found.unwrap_or_else(|| message.to_string())
}

/// Put the lines of the source into a message about a fixed address: two
/// things need it, or the section ends too early.
///
/// # Arguments
/// * `program` - The program.
/// * `text` - Its text for the assembler.
/// * `path` - The path of this text.
/// * `message` - The message. At its end can be the other line, as
///   `game.asm:53`.
fn locate_placement(
    program: &Translation,
    text: &str,
    path: &Path,
    message: &mut SourceMessage,
) {
    let find = |number| find_line_source(program, text, number);
    let start = format!("{}:", path.display());
    let other = message.problem.text.rsplit_once(&start);
    let other = other.and_then(|(before, number)| {
        let (file, line) = find(number.parse().ok()?)?;
        Some(format!("{before}{}:{line}", file.display()))
    });
    if let Some(text) = other {
        message.problem.text = text;
    }
    if message.path == path
        && let Some((file, line)) = find(message.line)
    {
        message.path = file.to_path_buf();
        message.line = line;
    }
}

#[cfg(test)]
#[path = "../tests/unit/test_results.rs"]
mod tests;
