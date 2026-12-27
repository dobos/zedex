//! The command line of the compiler.

use std::env;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

use terminal::options::report_error;
use zcc::constants::calculate_value;
use zcc::directives::Definitions;
use zcc::lexer::read_tokens;
use zcc::messages::{MessageKind, Problem};
use zcc::parser::{parse_expression, parse_file, parse_statements};
use zcc::settings::{Settings, Stage, Task};

const USAGE: &str = "\
usage: zcc FILE [OPTIONS]
       zcc --expression TEXT
       zcc --statement TEXT
       zcc [-D NAME[=NUMBER]] --value TEXT

  -D NAME[=NUMBER]   define a name for all files; without a number it is 1
  -L DIRECTORY       search here for import <file.zc>; several are possible
  --show STAGE       show the result of a stage: tokens or tree
  --expression TEXT  show how an expression is understood: with all brackets,
                     and as a tree
  --statement TEXT   the same for one or more statements
  --value TEXT       calculate an expression, as #define and #if do

For files, zcc looks for mistakes that the lexer and the parser find. It does
not open imported files yet, so -L has no effect.";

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
            Ok(settings) => match &settings.task {
                Task::Compile(path) => compile_file(path, &settings),
                Task::Calculate(text) => {
                    show_value(text, &settings.definitions)
                }
            },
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
/// * `path` - The file.
/// * `settings` - How to compile it.
///
/// # Returns
/// 0 on success, 1 if there are errors in the program or it cannot be read.
fn compile_file(path: &Path, settings: &Settings) -> ExitCode {
    let source = match fs::read(path) {
        Ok(source) => source,
        Err(error) => {
            let kind = MessageKind::UnreadableFile;
            let path = path.display();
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
    if problems.is_empty() {
        match parse_file(&tokens, &settings.definitions) {
            Ok(file) => {
                if settings.shown_stage == Some(Stage::Tree) {
                    print!("{}", file.draw_tree());
                }
                problems.extend(file.warnings);
            }
            Err(found) => problems.extend(found),
        }
    }
    print_problems(&path.display().to_string(), &problems)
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

/// Show the value of an expression.
///
/// # Arguments
/// * `text` - The expression.
/// * `definitions` - The names that it can use.
///
/// # Returns
/// 0 on success, 1 if it cannot be calculated.
fn show_value(text: &str, definitions: &Definitions) -> ExitCode {
    let (tokens, mut problems) = read_tokens(text.as_bytes());
    if problems.is_empty() {
        let value = parse_expression(&tokens).and_then(|expression| {
            calculate_value(&expression, &|name| definitions.get(name).copied())
        });
        match value {
            Ok(value) => println!("{value}"),
            Err(problem) => problems.push(problem),
        }
    }
    print_problems("value", &problems)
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
            Err(found) => problems.extend(found),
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
