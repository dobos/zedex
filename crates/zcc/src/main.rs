//! The command line of the compiler.

use std::env;
use std::fs;
use std::process::ExitCode;

use terminal::options::report_error;
use zcc::lexer::read_tokens;
use zcc::messages::MessageKind;
use zcc::settings::{Settings, Stage};

const USAGE: &str = "\
usage: zcc FILE [OPTIONS]

  -D NAME[=NUMBER]   define a name for all files; without a number it is 1
  -L DIRECTORY       search here for import <file.zc>; several are possible
  --show tokens      show the result of the lexer

Only the lexer exists yet: zcc looks for mistakes, and -D and -L have no
effect.";

/// Run the compiler.
///
/// # Returns
/// 0 on success, 1 for errors in the program and 2 for a wrong command line.
fn main() -> ExitCode {
    let arguments: Vec<String> = env::args().skip(1).collect();
    match arguments.first().map(String::as_str) {
        Some("--help") => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Some(_) => match Settings::parse(&arguments) {
            Ok(settings) => compile_file(&settings),
            Err(error) => report_error("zcc", &error),
        },
        None => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

/// Compile a file, as far as the stages exist.
///
/// # Arguments
/// * `settings` - What to compile, and how.
///
/// # Returns
/// 0 on success, 1 if there are errors in the program or it cannot be read.
fn compile_file(settings: &Settings) -> ExitCode {
    let path = settings.path.display();
    let source = match fs::read(&settings.path) {
        Ok(source) => source,
        Err(error) => {
            let kind = MessageKind::UnreadableFile;
            eprintln!("zcc: {kind}: cannot read {path}: {error}");
            return ExitCode::FAILURE;
        }
    };
    let (tokens, problems) = read_tokens(&source);
    if settings.shown_stage == Some(Stage::Tokens) {
        for token in &tokens {
            println!("{:<8}{}", token.place.to_string(), token.kind);
        }
    }
    for problem in &problems {
        eprintln!("{path}:{problem}");
    }
    let has_errors = problems.iter().any(|problem| !problem.kind.is_warning());
    ExitCode::from(u8::from(has_errors))
}
