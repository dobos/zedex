//! The command line of the assembler.

use std::env;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use assembler::assembler::assemble;
use assembler::results::{
    ResultPaths, build_results, describe_program, write_results,
};
use assembler::sizes::build_size_report;
use terminal::options::{Options, report_error};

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
    let mut take_path = |name| options.take_value(name).map(PathBuf::from);
    let paths = ResultPaths {
        output: take_path("--output"),
        tap: take_path("--tap"),
        listing: take_path("--listing"),
        header: take_path("--header"),
        debug_file: take_path("--debug-file"),
    };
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
    let results = build_results(&program, path, &paths, true)?;
    write_results(&results, &program.files)?;
    print!("{}", describe_program(&program));
    if sizes.is_some() {
        print!("{}", build_size_report(&program));
    }
    Ok(ExitCode::SUCCESS)
}
