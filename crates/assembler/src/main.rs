//! The command line of the assembler.

use std::env;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use assembler::assembler::assemble;
use assembler::debug_file::build_debug_file;
use assembler::header::build_header;
use assembler::listing::write_listing;
use assembler::messages::MessageKind;
use assembler::program::{Image, Program};
use assembler::sizes::build_size_report;
use assembler::tape::build_tape;
use terminal::options::{Options, UsageError, report_error};

const USAGE: &str = "\
usage: zasm FILE [OPTIONS]

  --output FILE      write the machine code; sections with a file of their own
                     go to the same directory
  --tap FILE         write a tape file for the ZX Spectrum, starting at main
  --listing FILE     write addresses, bytes, T-states and source
  --debug-file FILE  write names and source lines for the debugger
  --header FILE      write what is marked with export, for other programs
  --sizes            show the size of each proc, and the space that is left";

/// The option without a value.
const SIZES_OPTION: &str = "--sizes";

/// Run the assembler.
///
/// # Returns
/// 0 on success, 1 for errors in the program and 2 for a wrong command line.
fn main() -> ExitCode {
    let arguments: Vec<String> = env::args().skip(1).collect();
    match arguments.split_first() {
        Some((path, _)) if path == "--help" => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Some((path, options)) if !path.starts_with("--") => {
            match run_assembler(Path::new(path), options) {
                Ok(status) => status,
                Err(error) => report_error("zasm", error.as_ref()),
            }
        }
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

/// Assemble a file and write the results.
///
/// # Arguments
/// * `path` - The main source file.
/// * `arguments` - The options.
///
/// # Returns
/// 0 on success, 1 if there are errors in the program.
///
/// # Errors
/// Fails if an option is wrong, or a result cannot be built or written.
fn run_assembler(
    path: &Path,
    arguments: &[String],
) -> Result<ExitCode, Box<dyn Error>> {
    let mut arguments = arguments.to_vec();
    let sizes = arguments.iter().position(|text| text == SIZES_OPTION);
    if let Some(index) = sizes {
        arguments.remove(index);
    }
    let mut options = Options::parse(&arguments)?;
    let output = options.take_value("--output");
    let tap = options.take_value("--tap");
    let listing = options.take_value("--listing");
    let header = options.take_value("--header");
    let debug_file = options.take_value("--debug-file");
    options.check_all_taken()?;

    let program = match assemble(path, &|path| fs::read(path)) {
        Ok(program) => program,
        Err(errors) => {
            for error in &errors {
                eprintln!("{error}");
            }
            return Ok(ExitCode::FAILURE);
        }
    };
    for warning in &program.warnings {
        eprintln!("{warning}");
    }
    // Build everything before the first file is written.
    let mut results: Vec<(PathBuf, Vec<u8>)> = Vec::new();
    if let Some(output) = output {
        let output = PathBuf::from(output);
        for part in &program.parts {
            let path = output.with_file_name(&part.file);
            results.push((path, part.image.bytes.clone()));
        }
        let image = program.image.as_ref();
        let bytes = image.map(|image| image.bytes.clone());
        results.push((output, bytes.unwrap_or_default()));
    }
    if let Some(tap) = tap {
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        results.push((tap.into(), build_tape(&name, &program)?));
    }
    if let Some(listing) = listing {
        let mut text = Vec::new();
        write_listing(&program, &mut text)?;
        results.push((listing.into(), text));
    }
    if let Some(header) = header {
        let text = build_header(&program, path)?;
        results.push((header.into(), text.into_bytes()));
    }
    if let Some(debug_file) = debug_file {
        let text = build_debug_file(&program);
        results.push((debug_file.into(), text.into_bytes()));
    }
    check_results(&program, &results)?;
    for (path, contents) in results {
        fs::write(&path, contents).map_err(|error| {
            MessageKind::UnwritableFile
                .describe(format!("cannot write {}: {error}", path.display()))
        })?;
    }
    print!("{}", describe_program(&program));
    if sizes.is_some() {
        print!("{}", build_size_report(&program));
    }
    Ok(ExitCode::SUCCESS)
}

/// Check that no result would overwrite a source file or another result.
///
/// # Arguments
/// * `program` - The program.
/// * `results` - The files to write.
///
/// # Errors
/// Fails if two files are the same.
fn check_results(
    program: &Program,
    results: &[(PathBuf, Vec<u8>)],
) -> Result<(), UsageError> {
    for (index, (path, _)) in results.iter().enumerate() {
        let name = path.display();
        if program.files.iter().any(|file| is_same_file(path, file)) {
            let message = MessageKind::ResultIsSource
                .describe(format!("{name} is a source file"));
            return Err(UsageError::new(message.to_string()));
        }
        let is_repeated = results[..index]
            .iter()
            .any(|(other, _)| other == path || is_same_file(path, other));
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
fn describe_program(program: &Program) -> String {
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
