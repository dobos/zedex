//! The files that are written for a program.
//!
//! Both `zasm` and the compiler `zcc` use this, so their options are the same.
//! Everything is built first and checked together. Only then the first file
//! is written, so a mistake leaves the old files alone.

use std::collections::BTreeSet;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use zedex::shell::options::UsageError;

use crate::debug_file::build_debug_file;
use crate::header::build_header;
use crate::listing::write_listing;
use crate::messages::{MessageKind, Problem};
use crate::program::{Image, Program};
use crate::target::build_tape;

/// Result paths say which files are wanted.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResultPaths {
    /// The machine code. Sections with a file of their own go to the same
    /// directory.
    pub output: Option<PathBuf>,
    /// A tape for the ZX Spectrum.
    pub tap: Option<PathBuf>,
    /// Addresses, bytes, times and source.
    pub listing: Option<PathBuf>,
    /// What other programs can use.
    pub header: Option<PathBuf>,
    /// Names and lines for the debugger.
    pub debug_file: Option<PathBuf>,
}

/// A result is a file that is not written yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResultFile {
    /// Its path.
    pub path: PathBuf,
    /// What will be in it.
    pub contents: Vec<u8>,
}

/// Build all files that are wanted.
///
/// # Arguments
/// * `program` - The program.
/// * `source` - The main source file. The tape gets its name.
/// * `paths` - Which files are wanted.
/// * `has_text` - Whether the source of the assembler is a file. That of a
///   compiler may only exist in memory.
///
/// # Returns
/// The files.
///
/// # Errors
/// Fails if one of them cannot be built, such as a tape without a start.
pub fn build_results(
    program: &Program,
    source: &Path,
    paths: &ResultPaths,
    has_text: bool,
) -> Result<Vec<ResultFile>, Box<dyn Error>> {
    let mut results = Vec::new();
    let mut add = |path: &Path, contents| {
        let path = path.to_path_buf();
        results.push(ResultFile { path, contents });
    };
    if let Some(output) = &paths.output {
        for part in &program.parts {
            let path = output.with_file_name(&part.file);
            add(&path, part.image.bytes.clone());
        }
        let image = program.image.as_ref();
        let bytes = image.map(|image| image.bytes.clone());
        add(output, bytes.unwrap_or_default());
    }
    if let Some(tap) = &paths.tap {
        let name = source.file_stem().unwrap_or_default().to_string_lossy();
        add(tap, build_tape(&name, program)?);
    }
    if let Some(listing) = &paths.listing {
        let mut text = Vec::new();
        write_listing(program, &mut text)?;
        add(listing, text);
    }
    if let Some(header) = &paths.header {
        add(header, build_header(program, source)?.into_bytes());
    }
    if let Some(debug_file) = &paths.debug_file {
        add(debug_file, build_debug_file(program, has_text).into_bytes());
    }
    Ok(results)
}

/// Write files.
///
/// # Arguments
/// * `results` - The files.
/// * `sources` - The source files, which must not be overwritten.
///
/// # Errors
/// Fails if a file is a source or is there twice. Then nothing is written.
/// Also if the system cannot write one.
pub fn write_results(
    results: &[ResultFile],
    sources: &BTreeSet<PathBuf>,
) -> Result<(), Box<dyn Error>> {
    check_results(results, sources)?;
    for ResultFile { path, contents } in results {
        fs::write(path, contents).map_err(|error| -> Problem {
            MessageKind::UnwritableFile
                .describe(format!("cannot write {}: {error}", path.display()))
        })?;
    }
    Ok(())
}

/// Check that no result would overwrite a source file or another result.
///
/// # Arguments
/// * `results` - The files to write.
/// * `sources` - The source files.
///
/// # Errors
/// Fails if two files are the same.
fn check_results(
    results: &[ResultFile],
    sources: &BTreeSet<PathBuf>,
) -> Result<(), UsageError> {
    for (index, ResultFile { path, .. }) in results.iter().enumerate() {
        let name = path.display();
        if sources.iter().any(|source| is_same_file(path, source)) {
            let message = MessageKind::ResultIsSource
                .describe(format!("{name} is a source file"));
            return Err(UsageError::new(message.to_string()));
        }
        let is_repeated = results[..index].iter().any(|other| {
            other.path == *path || is_same_file(path, &other.path)
        });
        if is_repeated {
            let message = MessageKind::RepeatedResult
                .describe(format!("{name} is used for two results"));
            return Err(UsageError::new(message.to_string()));
        }
    }
    Ok(())
}

/// Describe the size and place of a program.
///
/// # Arguments
/// * `program` - The program.
///
/// # Returns
/// One line for the program, and one for each part that is loaded later.
pub fn describe_program(program: &Program) -> String {
    let describe_image = |image: &Image| {
        format!(
            "{} bytes, 0x{:04X} to 0x{:04X}",
            image.bytes.len(),
            image.start,
            usize::from(image.start) + image.bytes.len() - 1
        )
    };
    let mut text = match &program.image {
        Some(image) => describe_image(image) + "\n",
        None => "no machine code\n".to_string(),
    };
    for part in &program.parts {
        let description = describe_image(&part.image);
        text += &format!("{}: {description}\n", part.file);
    }
    text
}

/// Check whether two paths lead to the same file.
///
/// # Arguments
/// * `first` - A path.
/// * `second` - Another path.
///
/// # Returns
/// True if both exist and are the same.
fn is_same_file(first: &Path, second: &Path) -> bool {
    match (first.canonicalize(), second.canonicalize()) {
        (Ok(first), Ok(second)) => first == second,
        _ => false,
    }
}
