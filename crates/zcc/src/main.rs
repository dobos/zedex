//! The command line of the compiler.

use std::env;
use std::fs;
use std::process::ExitCode;

use terminal::options::report_error;
use zcc::lexer::read_tokens;
use zcc::messages::{MessageKind, Problem};
use zcc::parser::{parse_expression, parse_file, parse_statements};
use zcc::settings::{Settings, Stage};

const USAGE: &str = "\
usage: zcc FILE [OPTIONS]
       zcc --expression TEXT
       zcc --statement TEXT

  -D NAME[=NUMBER]   define a name for all files; without a number it is 1
  -L DIRECTORY       search here for import <file.zc>; several are possible
  --show STAGE       show the result of a stage: tokens or tree
  --expression TEXT  show how an expression is understood: with all brackets,
                     and as a tree
  --statement TEXT   the same for one or more statements

For files, zcc only looks for mistakes that the lexer finds. With --show tree it
also parses them, but knows only functions and variables. -D and -L have no
effect yet.";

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
        Some("--expression") if arguments.len() == 2 => {
            show_expression(&arguments[1])
        }
        Some("--statement") if arguments.len() == 2 => {
            show_statements(&arguments[1])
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
    let (tokens, mut problems) = read_tokens(&source);
    if settings.shown_stage == Some(Stage::Tokens) {
        for token in &tokens {
            println!("{:<8}{}", token.place.to_string(), token.kind);
        }
    }
    if settings.shown_stage == Some(Stage::Tree) && problems.is_empty() {
        match parse_file(&tokens) {
            Ok(declarations) => {
                for declaration in &declarations {
                    println!("{}", declaration.draw_tree());
                }
            }
            Err(problem) => problems.push(problem),
        }
    }
    print_problems(&path.to_string(), &problems)
}

/// Show how an expression is understood.
///
/// # Arguments
/// * `text` - The expression.
///
/// # Returns
/// 0 on success, 1 if there is a mistake in it.
fn show_expression(text: &str) -> ExitCode {
    let (tokens, mut problems) = read_tokens(text.as_bytes());
    if problems.is_empty() {
        match parse_expression(&tokens) {
            Ok(expression) => {
                print!("{expression}\n\n{}", expression.draw_tree());
            }
            Err(problem) => problems.push(problem),
        }
    }
    print_problems("expression", &problems)
}

/// Show how statements are understood.
///
/// # Arguments
/// * `text` - One or more statements.
///
/// # Returns
/// 0 on success, 1 if there is a mistake in them.
fn show_statements(text: &str) -> ExitCode {
    let (tokens, mut problems) = read_tokens(text.as_bytes());
    if problems.is_empty() {
        match parse_statements(&tokens) {
            Ok(statements) => {
                for statement in &statements {
                    println!("{statement}\n\n{}", statement.draw_tree());
                }
            }
            Err(problem) => problems.push(problem),
        }
    }
    print_problems("statement", &problems)
}

/// Print errors and warnings.
///
/// # Arguments
/// * `path` - The file with the mistakes.
/// * `problems` - The mistakes.
///
/// # Returns
/// 0 if there are only warnings, 1 for errors.
fn print_problems(path: &str, problems: &[Problem]) -> ExitCode {
    for problem in problems {
        eprintln!("{path}:{problem}");
    }
    let has_errors = problems.iter().any(|problem| !problem.kind.is_warning());
    ExitCode::from(u8::from(has_errors))
}
