//! The command line of the compiler.

use std::env;
use std::fs;
use std::path::Path;
use std::process::ExitCode;
use std::thread;

use zcc::checker::Checker;
use zcc::constants::calculate_value;
use zcc::directives::Definitions;
use zcc::interpreter::{Memory, run_call};
use zcc::lexer::read_tokens;
use zcc::libraries::list_directories;
use zcc::lowering::{Translation, translate_program};
use zcc::messages::{MessageKind, Problem, has_errors};
use zcc::operators::prepare_functions;
use zcc::parser::{parse_expression, parse_statements};
use zcc::program::Program;
use zcc::results::{Failure, write_files};
use zcc::settings::{Settings, Stage, Task};
use zcc::target::{Fault, describe_contents, generate_function};
use zedex::shell::options::report_error;

const USAGE: &str = "\
usage: zcc FILE [OPTIONS]
       zcc --expression TEXT
       zcc --statement TEXT
       zcc [-D NAME[=NUMBER]] --value TEXT

  --tap FILE         write a tape file for the ZX Spectrum, starting at main
  --output FILE      write the machine code; sections with a file of their own
                     go to the same directory
  --truncate         end --tap and --output files behind the last byte that
                     is used; this is the default
  --no-truncate      fill them with 0 to the end of the last section, as an
                     emulator needs it for a ROM
  --listing FILE     write addresses, bytes, T-states and instructions
  --debug-file FILE  write names and lines for the debugger
  --assembly FILE    write the program as a source for zasm
  --sizes            show the size of each function, and the space that is
                     left
  -D NAME[=NUMBER]   define a name for all files; without a number it is 1
  -L DIRECTORY       search here for import <file.zc>; several are possible
  --platform PATH    prefer the files of libraries for this platform, such as
                     z80/spectrum/basic48; without it, only those for all
                     platforms are found
  --show STAGE       show the result of a stage: tokens, tree, names, types,
                     intermediate, instructions, or contents: what the
                     registers hold behind each instruction
  --run CALL         run a function on this computer and show its result, as
                     --run \"mix(1, 6)\"; several are possible. They
                     run one after the other with the same global variables
  --expression TEXT  show how an expression is understood: with all brackets,
                     and as a tree
  --statement TEXT   the same for one or more statements
  --value TEXT       calculate an expression, as #define and #if do

Without an option that writes something, zcc only looks for mistakes.

For files, zcc looks for mistakes in the syntax, in names and in types, also
in all imported files. import \"file.zc\" is searched beside the file that has
the import. --show tokens only shows the main file.";

/// How many bytes the stack can have. The compiler calls itself for each part
/// of an expression, so a very long one needs much. The system only provides
/// what is really used.
const STACK_SIZE: usize = 256 * 1024 * 1024;

/// Start the compiler with a large stack.
///
/// # Returns
/// 0 on success, 1 for errors in the program and 2 for a wrong command line.
fn main() -> ExitCode {
    let builder = thread::Builder::new().stack_size(STACK_SIZE);
    let result = builder.spawn(run_compiler).map(|thread| thread.join());
    match result {
        Ok(Ok(code)) => code,
        // The message of a mistake in the compiler was printed already.
        Ok(Err(_)) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("zcc: cannot start: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Run the compiler.
///
/// # Returns
/// 0 on success, 1 for errors in the program and 2 for a wrong command line.
fn run_compiler() -> ExitCode {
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

/// Compile a program, as far as the stages exist.
///
/// # Arguments
/// * `path` - Its main file.
/// * `settings` - How to compile it.
///
/// # Returns
/// 0 on success, 1 if there are errors in the program or it cannot be read.
fn compile_file(path: &Path, settings: &Settings) -> ExitCode {
    if settings.shown_stage == Some(Stage::Tokens)
        && let Ok(source) = fs::read(path)
    {
        for token in read_tokens(&source).0 {
            println!("{:<8}{}", token.place.to_string(), token.kind);
        }
    }
    let platform = settings.platform.as_deref();
    let directories = match list_directories(&settings.libraries, platform) {
        Ok(directories) => directories,
        Err(error) => return report_error("zcc", &error),
    };
    let program = Program::read(path, &settings.definitions, &directories);
    let program = match program {
        Ok(program) => program,
        Err(error) => {
            let kind = MessageKind::UnreadableFile;
            let path = path.display();
            eprintln!("zcc: {kind}: cannot read {path}: {error}");
            return ExitCode::FAILURE;
        }
    };
    if settings.shown_stage == Some(Stage::Tree) && !program.has_errors() {
        print!("{}", program.draw_tree());
    }
    // After a syntax error, a declaration may be missing in the tree, and every
    // use of its name would be a mistake.
    let checker = (!program.has_errors()).then(|| Checker::check(&program));
    if settings.shown_stage == Some(Stage::Names)
        && let Some(checker) = &checker
    {
        print!("{}", checker.draw_names());
    }
    if settings.shown_stage == Some(Stage::Types)
        && let Some(checker) = &checker
    {
        print!("{}", checker.draw_types());
    }
    let mut has_failed = false;
    for (index, source) in program.sources.iter().enumerate() {
        let problems = match &checker {
            Some(checker) => checker.collect_problems(index),
            None => source.problems.clone(),
        };
        has_failed |= has_errors(&problems);
        print_problems(&source.path.display().to_string(), &problems);
    }
    let needs_steps = matches!(
        settings.shown_stage,
        Some(Stage::Intermediate | Stage::Instructions | Stage::Contents)
    ) || !settings.calls.is_empty()
        || settings.results.is_wanted();
    if let Some(checker) = &checker
        && needs_steps
        && !has_failed
    {
        let translation = translate_program(checker);
        if settings.shown_stage == Some(Stage::Intermediate) {
            print!("{}", describe_translation(&translation));
        }
        if settings.shown_stage == Some(Stage::Instructions) {
            print!("{}", describe_instructions(&translation, false));
        }
        if settings.shown_stage == Some(Stage::Contents) {
            print!("{}", describe_instructions(&translation, true));
        }
        let mut memory = Memory::new(&translation);
        let definitions = &settings.definitions;
        for call in &settings.calls {
            match run_call(call, &translation, definitions, &mut memory) {
                Ok(values) if values.is_empty() => println!("no result"),
                Ok(values) => {
                    let values = values.iter().map(ToString::to_string);
                    println!("{}", values.collect::<Vec<_>>().join(", "));
                }
                Err(text) => {
                    eprintln!("zcc: {call}: {text}");
                    has_failed = true;
                }
            }
        }
        if !settings.calls.is_empty() {
            print!("{}", memory.describe_use());
        }
        if settings.results.is_wanted() {
            match write_files(&translation, &settings.results) {
                Ok(report) => print!("{report}"),
                Err(failure) => return print_failure(&failure, &translation),
            }
        }
    }
    ExitCode::from(u8::from(has_failed))
}

/// Print why no files were written.
///
/// # Arguments
/// * `failure` - The reason.
/// * `translation` - The program.
///
/// # Returns
/// 2 for a mistake on the command line, otherwise 1.
fn print_failure(failure: &Failure, translation: &Translation) -> ExitCode {
    match failure {
        Failure::Faults(faults) => {
            for fault in faults {
                eprintln!("{}", describe_fault(fault, translation));
            }
        }
        Failure::Assembler(messages) => {
            let (known, others): (Vec<_>, Vec<_>) = messages
                .iter()
                .partition(|message| translation.paths.contains(&message.path));
            for message in known {
                eprintln!("{message}");
            }
            if !others.is_empty() {
                eprintln!("zcc: zasm cannot assemble the instructions:");
            }
            for message in others {
                eprintln!("{message}");
            }
        }
        Failure::Files(error) => return report_error("zcc", error.as_ref()),
    }
    ExitCode::FAILURE
}

/// Describe why a program cannot be written.
///
/// # Arguments
/// * `fault` - The reason.
/// * `translation` - The program.
///
/// # Returns
/// One line for the terminal.
fn describe_fault(fault: &Fault, translation: &Translation) -> String {
    match fault {
        Fault::Gap(gap) => format!("zcc: {gap}"),
        Fault::Code(mistake) => format!(
            "zcc: this is a mistake of the compiler, not of the program: \
             {}{}: {}",
            mistake.name,
            mistake.place.map_or(String::new(), |place| {
                format!(", line {}", place.line)
            }),
            mistake.text
        ),
        Fault::Mistake(source, problem) => {
            let path = translation.paths[*source].display();
            format!("{path}:{problem}")
        }
    }
}

/// Describe the data and the steps of a program.
///
/// # Arguments
/// * `translation` - The program.
///
/// # Returns
/// One line for each variable, constant or string in memory, then several
/// lines for each function, with an empty one between two of them. A gap has
/// one line.
fn describe_translation(translation: &Translation) -> String {
    let data = translation.data.iter().map(|data| match data {
        Ok(data) => format!("{data}\n"),
        Err(gap) => format!("{gap}\n"),
    });
    let functions = translation.functions.iter();
    let functions = functions.map(|function| match function {
        Ok(function) => function.to_string(),
        Err(gap) => format!("{gap}\n"),
    });
    let mut texts: Vec<String> = functions.collect();
    if !translation.data.is_empty() {
        texts.insert(0, data.collect());
    }
    texts.join("\n")
}

/// Describe the instructions of a program.
///
/// # Arguments
/// * `translation` - The program in simple steps.
/// * `has_contents` - Whether to say what the registers hold.
///
/// # Returns
/// Several lines for each function, with an empty one between two of them. A
/// gap has one line.
fn describe_instructions(
    translation: &Translation,
    has_contents: bool,
) -> String {
    let functions = prepare_functions(translation);
    let functions = functions.iter().map(|function| {
        let code = function.as_ref().map_err(Clone::clone);
        match code.and_then(|function| {
            let code = generate_function(function).map_err(Fault::Gap)?;
            Ok((function, code))
        }) {
            Ok((function, code)) if has_contents => {
                describe_contents(function, &code)
            }
            Ok((_, code)) => code.to_string(),
            Err(fault) => {
                format!("{}\n", describe_fault(&fault, translation))
            }
        }
    });
    functions.collect::<Vec<_>>().join("\n")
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
    ExitCode::from(u8::from(has_errors(problems)))
}
