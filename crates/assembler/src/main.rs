//! The command line of the assembler.

use std::env;
use std::error::Error;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

use assembler::assembler::{Program, assemble};
use assembler::listing::write_listing;
use assembler::tape::build_tape;
use terminal::options::{Options, UsageError, report_error};

const USAGE: &str = "\
usage: zasm FILE [OPTIONS]

  --output FILE   write the machine code
  --tap FILE      write a tape file for the ZX Spectrum, which starts at main
  --listing FILE  write addresses, bytes, T-states and source";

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
    let mut options = Options::parse(arguments)?;
    let output = options.take_value("--output");
    let tap = options.take_value("--tap");
    let listing = options.take_value("--listing");
    options.check_all_taken()?;
    for result in [&output, &tap, &listing].into_iter().flatten() {
        if is_same_file(path, Path::new(result)) {
            let message = format!("{result} is the source file");
            return Err(UsageError::new(message).into());
        }
    }

    let program = match assemble(path, &|path| fs::read(path)) {
        Ok(program) => program,
        Err(errors) => {
            for error in &errors {
                eprintln!("{error}");
            }
            return Ok(ExitCode::FAILURE);
        }
    };
    // Build everything before the first file is written.
    let tape = match &tap {
        Some(_) => build_program_tape(path, &program)?,
        None => Vec::new(),
    };
    let mut listing_text = Vec::new();
    write_listing(&program, &mut listing_text)?;
    let image = program.build_image();
    let description = match &image {
        Some(image) => format!(
            "{} bytes, 0x{:04X} to 0x{:04X}",
            image.bytes.len(),
            image.start,
            usize::from(image.start) + image.bytes.len() - 1
        ),
        None => "no machine code".to_string(),
    };
    let code = image.map(|image| image.bytes).unwrap_or_default();
    let results = [(output, code), (tap, tape), (listing, listing_text)];
    for (result, contents) in results {
        if let Some(result) = result {
            fs::write(&result, contents)
                .map_err(|error| format!("cannot write {result}: {error}"))?;
        }
    }
    println!("{description}");
    Ok(ExitCode::SUCCESS)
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

/// Build the tape file of a program.
///
/// # Arguments
/// * `path` - The main source file, which gives the tape its name.
/// * `program` - The program.
///
/// # Returns
/// Contents of the file.
///
/// # Errors
/// Fails if the program does not suit a tape.
fn build_program_tape(
    path: &Path,
    program: &Program,
) -> Result<Vec<u8>, String> {
    let image = program.build_image().ok_or("there is no machine code")?;
    let main = program
        .names
        .get("main")
        .ok_or("a tape needs the label main, where the program starts")?;
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    build_tape(&name, &image, *main)
}
