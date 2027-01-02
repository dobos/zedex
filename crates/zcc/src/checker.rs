//! The checker finds out what the names of a program mean.
//!
//! The parser sees one file and knows no names. Here, the whole program is
//! there, so it works in three rounds:
//!
//! 1. `names` puts everything that is declared outside of functions on one
//!    list, for all files. Nothing is looked up yet, so the order of the
//!    declarations does not matter.
//! 2. `types` and `values` find the type of each name, the size of each
//!    struct and the value of each constant.
//! 3. `statements` goes through all functions. The local variables come and go
//!    with their blocks, which `scopes` keeps track of.
//!
//! `attributes` compares what stands in `[...]` with a list. `sections` finds
//! out where everything is in memory, `registers` whether values fit into
//! their registers.
//!
//! `built_in` has the functions that the compiler supplies.
//!
//! `flow` knows which places the program reaches, and what has a value there.
//! `jumps` checks `switch` and the statements that jump.
//!
//! `expressions` finds the type of each expression, with the rules of
//! `operators` and `conversions`. It builds a new tree, see `typed`, which has
//! every conversion as a part of its own. `evaluation` calculates such a tree
//! if its value has to be known now.
//!
//! In round 2, one thing can need another one that has not had its turn:
//!
//! ```text
//! u8[SIZE] line;
//! const u8 SIZE = WIDTH * 2;
//! const u8 WIDTH = 16;
//! ```
//!
//! So nothing is worked out in the order of the list, but when it is needed.
//! `line` asks for the value of `SIZE`, and that asks for `WIDTH`. Each answer
//! is kept, so that no work is done twice. In the end, the list is gone
//! through for all that nobody asked for.
//!
//! While something is worked out, its name is on a *path*: `line`, `SIZE`,
//! `WIDTH`. If a name is asked for that is on the path already, it needs
//! itself. That is a circle, and there is no answer. This is the *depth-first
//! search* of the textbooks.
//!
//! After a mistake, there is no answer either, but everything that needs it
//! stays silent. So one mistake gives one message.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use crate::intermediate::ExternalFunction;
use crate::messages::{
    MessageKind, Place, Problem, apply_levels, combine_problems,
};
use crate::program::Program;
use crate::tree::{AllowanceKind, Override, Storage};

mod assembly;
mod attributes;
mod built_in;
pub(crate) mod checked;
mod combinations;
mod conversions;
mod display;
mod drawing;
mod evaluation;
mod expressions;
mod flow;
mod function_types;
pub(crate) mod functions;
mod jumps;
mod names;
mod operators;
mod overrides;
mod registers;
mod results;
pub(crate) mod scopes;
mod sections;
mod statements;
pub(crate) mod strings;
pub(crate) mod typed;
pub(crate) mod types;
mod values;

use checked::{CheckedFunction, CheckedStatement, CheckedVariable};
use flow::Flow;
use functions::Signature;
use jumps::Target;
use names::{Symbol, SymbolKind};
use scopes::{Local, Scopes};
use sections::{Area, Placement};
use typed::Typed;
use types::{KnownType, Layout};
use values::is_constant_number;

/// How many names can wait for each other. Only constants that are declared in
/// reverse order need many.
const MAXIMUM_STEPS: usize = 100;

/// A checker has a program and all that is known about its names.
pub struct Checker<'a> {
    program: &'a Program,
    /// Everything that is declared outside of functions.
    symbols: Vec<Symbol<'a>>,
    /// Where on the list each name is. Sections are not here.
    names: BTreeMap<&'a str, usize>,
    /// The same for sections, whose names are only used for sections.
    sections: BTreeMap<&'a str, usize>,
    /// All functions with `override`.
    function_overrides: Vec<usize>,
    /// All sections with `override`.
    section_overrides: Vec<usize>,
    /// Each `override` with only a name, and its file.
    attribute_overrides: Vec<(usize, &'a Override)>,
    /// Those that say where something is, by the symbol of the function or
    /// variable.
    overridden_places: BTreeMap<usize, (usize, &'a Override)>,
    /// For each function with `override`, the symbol of the one that is gone.
    overridden_functions: BTreeMap<usize, usize>,

    // Answers, by the place on the list. Nothing stands for a mistake.
    types: BTreeMap<usize, Option<KnownType>>,
    values: BTreeMap<usize, Option<i64>>,
    layouts: BTreeMap<usize, Option<Layout>>,
    signatures: BTreeMap<usize, Option<Signature>>,
    bodies: BTreeMap<usize, Option<Typed>>,
    /// All parameters and local variables of each function.
    locals: BTreeMap<usize, Vec<Local>>,

    /// What is known about each section.
    areas: BTreeMap<usize, Area>,
    /// The section for all that says nothing else.
    default_section: Option<usize>,
    /// Where functions and global variables are, if it is known.
    placements: BTreeMap<usize, Placement>,
    /// The `extern` sections with variables, and the name of the first one.
    external_contents: BTreeMap<usize, String>,
    /// Whether the program calls `init`.
    is_initialized: bool,

    /// What is worked out at the moment. Each needs the one behind it.
    path: Vec<Step>,
    /// What is checked at the moment.
    position: Position,
    /// What each function does.
    statements: BTreeMap<usize, Vec<CheckedStatement>>,
    /// The values of global variables that are stored with the program.
    start_values: BTreeMap<usize, Typed>,
    /// The strings that go to a second buffer first, by their file, line and
    /// column.
    buffered_strings: BTreeSet<(usize, usize, usize)>,
    /// The functions whose string is never longer than the type of their
    /// result.
    short_functions: BTreeSet<String>,
    /// How many calls of constant functions the current calculation has.
    calls: usize,
    /// The mistakes in each file.
    problems: Vec<Vec<Problem>>,
}

/// A position is all that depends on where the checker is.
#[derive(Default)]
struct Position {
    /// The file.
    source: usize,
    /// The local names that are known here.
    scopes: Scopes,
    /// Whether this is inside of a function.
    is_in_function: bool,
    /// The function whose statements are checked, if there is one.
    symbol: Option<usize>,
    /// The type of the result of the function, if it has no mistake.
    result: Option<KnownType>,
    /// Unknown names in the function so far, with their places.
    unknown: Vec<(String, Place)>,
    /// What is known here: whether it is reached, and what has a value.
    flow: Flow,
    /// The loops and `switch` statements around this. The last one is inside.
    targets: Vec<Target>,
    /// How many parts that are never calculated are around this one. In
    /// `true || 1 / 0 > x`, the right side is such a part.
    skipped: usize,
    /// Whether the next element is only needed for its address.
    is_located: bool,
}

/// A question is what can be asked about a name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Question {
    /// Which type does it have?
    Type,
    /// Which value does the constant have?
    Value,
    /// Where are the fields of the struct?
    Layout,
    /// Which types do the parameters and the result have?
    Signature,
    /// What does the function calculate, if it is a constant function?
    Body,
}

/// A step is a question that is worked out.
struct Step {
    question: Question,
    symbol: usize,
    /// Where the checker was before.
    old_position: Position,
}

impl<'a> Checker<'a> {
    /// Check a program.
    ///
    /// # Arguments
    /// * `program` - The program. It has no syntax errors.
    ///
    /// # Returns
    /// The checker with all that it found.
    pub fn check(program: &'a Program) -> Self {
        let mut checker = Self {
            program,
            symbols: vec![],
            names: BTreeMap::new(),
            sections: BTreeMap::new(),
            function_overrides: vec![],
            section_overrides: vec![],
            attribute_overrides: vec![],
            overridden_places: BTreeMap::new(),
            overridden_functions: BTreeMap::new(),
            types: BTreeMap::new(),
            values: BTreeMap::new(),
            layouts: BTreeMap::new(),
            signatures: BTreeMap::new(),
            bodies: BTreeMap::new(),
            locals: BTreeMap::new(),
            areas: BTreeMap::new(),
            default_section: None,
            placements: BTreeMap::new(),
            external_contents: BTreeMap::new(),
            is_initialized: false,
            path: vec![],
            position: Position::default(),
            statements: BTreeMap::new(),
            start_values: BTreeMap::new(),
            buffered_strings: BTreeSet::new(),
            short_functions: BTreeSet::new(),
            calls: 0,
            problems: vec![vec![]; program.sources.len()],
        };
        checker.collect_names();
        checker.apply_function_overrides();
        checker.apply_attribute_overrides();
        for index in 0..checker.symbols.len() {
            checker.resolve_symbol(index);
        }
        checker.check_all_attributes();
        checker.check_sections();
        for index in 0..checker.symbols.len() {
            checker.check_function(index);
        }
        checker.check_results();
        checker.warn_unset_variables();
        checker
    }

    /// List all functions of the program that have a body.
    ///
    /// # Returns
    /// The functions, file by file in the order of the source.
    pub(crate) fn list_functions(&self) -> Vec<CheckedFunction<'_>> {
        let symbols = self.symbols.iter().enumerate();
        let functions = symbols.filter_map(|(index, symbol)| {
            let SymbolKind::Function(function) = symbol.kind else {
                return None;
            };
            if symbol.is_built_in {
                return None;
            }
            let signature = self.signatures.get(&index)?.as_ref()?;
            Some(CheckedFunction {
                name: symbol.name,
                location: self.locate_contents(index),
                constants: self.place_constants(index),
                parameters: function.parameters.len(),
                is_naked: function.is_naked,
                is_inline: function.is_inline,
                is_interrupt: self.has_attribute(index, "interrupt"),
                convention: self.find_convention(symbol.name),
                result: &signature.result.as_ref()?.kind,
                locals: self.locals.get(&index)?,
                statements: self.statements.get(&index)?,
            })
        });
        functions.collect()
    }

    /// List all functions without a body.
    ///
    /// # Returns
    /// The functions, file by file in the order of the source.
    pub(crate) fn list_external_functions(&self) -> Vec<ExternalFunction> {
        let symbols = self.symbols.iter().enumerate();
        let functions = symbols.filter_map(|(index, symbol)| {
            let SymbolKind::Function(function) = symbol.kind else {
                return None;
            };
            function.body.is_none().then(|| ExternalFunction {
                name: symbol.name.to_string(),
                location: self.locate_contents(index),
            })
        });
        functions.collect()
    }

    /// List the paths of all files.
    ///
    /// # Returns
    /// The paths, seen from the current directory. The main file comes first.
    pub(crate) fn list_paths(&self) -> Vec<PathBuf> {
        let sources = self.program.sources.iter();
        sources.map(|source| source.path.clone()).collect()
    }

    /// List the files that belong to a library.
    ///
    /// # Returns
    /// Their places on the list of all files.
    pub(crate) fn list_libraries(&self) -> BTreeSet<usize> {
        let sources = self.program.sources.iter().enumerate();
        let sources = sources.filter(|(_, source)| source.is_library);
        sources.map(|(index, _)| index).collect()
    }

    /// List all variables outside of functions that have a place in memory.
    ///
    /// # Returns
    /// The variables and constants, file by file in the order of the source.
    /// Constants that are only numbers are not among them.
    pub(crate) fn list_variables(&self) -> Vec<CheckedVariable<'_>> {
        let symbols = self.symbols.iter().enumerate();
        let variables = symbols.filter_map(|(index, symbol)| {
            let SymbolKind::Variable(variables, _) = symbol.kind else {
                return None;
            };
            let known = self.types.get(&index)?.as_ref()?;
            let is_external = variables.storage == Storage::External;
            if is_constant_number(known) && !is_external {
                return None;
            }
            Some(CheckedVariable {
                name: symbol.name,
                location: self.locate_contents(index),
                constants: self.place_constants(index),
                known,
                is_external,
                value: self.start_values.get(&index),
            })
        });
        variables.collect()
    }

    /// Check whether the whole program knows a name.
    ///
    /// # Arguments
    /// * `name` - The name.
    ///
    /// # Returns
    /// True if something outside of functions has it.
    pub(crate) fn has_symbol(&self, name: &str) -> bool {
        self.names.contains_key(name)
    }

    /// Collect the problems of a file.
    ///
    /// # Arguments
    /// * `source` - Its place in the program.
    ///
    /// # Returns
    /// Those of all stages, in the order of the source.
    pub fn collect_problems(&self, source: usize) -> Vec<Problem> {
        let earlier = self.program.sources[source].problems.clone();
        let levels = &self.program.sources[source].file.levels;
        let found = apply_levels(self.problems[source].clone(), levels);
        combine_problems(earlier, found)
    }

    /// Report a mistake in the current file. The same one is only noted once.
    ///
    /// # Arguments
    /// * `place` - Where it is.
    /// * `kind` - Which kind of mistake it is.
    /// * `text` - What is wrong.
    fn report(&mut self, place: Place, kind: MessageKind, text: String) {
        let problem = Problem::new(place, kind, text);
        let problems = &mut self.problems[self.position.source];
        if !problems.contains(&problem) {
            problems.push(problem);
        }
    }

    /// Report a warning in the current file. Its level is applied later.
    ///
    /// # Arguments
    /// * `place` - Where it is.
    /// * `kind` - Which warning it is.
    /// * `text` - What is suspicious.
    fn warn(&mut self, place: Place, kind: MessageKind, text: String) {
        if self.position.skipped == 0 {
            self.report(place, kind, text);
        }
    }

    /// Check whether a pragma of the current file allows something.
    ///
    /// # Arguments
    /// * `kind` - What it is.
    /// * `place` - Where it is needed.
    ///
    /// # Returns
    /// True behind the pragma.
    fn is_allowed(&self, kind: AllowanceKind, place: Place) -> bool {
        let source = &self.program.sources[self.position.source];
        source.file.is_allowed(kind, place)
    }

    /// Begin to work out an answer.
    ///
    /// # Arguments
    /// * `question` - What is asked.
    /// * `symbol` - About which name.
    ///
    /// # Returns
    /// False if this is worked out already, further up on the path, or if the
    /// path is too long. That is reported.
    fn begin_step(&mut self, question: Question, symbol: usize) -> bool {
        let start = self.path.iter().position(|step| {
            step.question == question && step.symbol == symbol
        });
        if let Some(start) = start {
            self.report_circle(start);
            return false;
        }
        if self.path.len() == MAXIMUM_STEPS {
            let Symbol {
                name,
                place,
                source,
                ..
            } = self.symbols[symbol];
            let text = format!(
                "{name} is needed at the end of a chain of {MAXIMUM_STEPS} \
                 names; declare it before those that need it"
            );
            let old_source =
                std::mem::replace(&mut self.position.source, source);
            self.report(place, MessageKind::DeepNesting, text);
            self.position.source = old_source;
            return false;
        }
        self.path.push(Step {
            question,
            symbol,
            old_position: Position::default(),
        });
        let position = Position {
            source: self.symbols[symbol].source,
            ..Position::default()
        };
        let old_position = std::mem::replace(&mut self.position, position);
        if let Some(step) = self.path.last_mut() {
            step.old_position = old_position;
        }
        true
    }

    /// End what `begin_step` began, and go back to the file before it.
    fn end_step(&mut self) {
        if let Some(step) = self.path.pop() {
            self.position = step.old_position;
        }
    }

    /// Report that names need each other.
    ///
    /// # Arguments
    /// * `start` - Where on the path the circle begins. It goes to its end.
    fn report_circle(&mut self, start: usize) {
        let circle = &self.path[start..];
        let first = &self.symbols[circle[0].symbol];
        let mut names: Vec<_> = circle
            .iter()
            .map(|step| self.symbols[step.symbol].name)
            .collect();
        names.dedup();
        let mut text = if names.len() == 1 {
            format!("{} needs itself", first.name)
        } else {
            names.push(first.name);
            let pairs = names.windows(2);
            let pairs =
                pairs.map(|pair| format!("{} needs {}", pair[0], pair[1]));
            let pairs = pairs.collect::<Vec<_>>().join(", ");
            format!("this is a circle without an end: {pairs}")
        };
        if circle.iter().any(|step| step.question == Question::Layout) {
            text += "; a pointer to a struct is possible";
        }
        let (source, place) = (first.source, first.place);
        let old_source = std::mem::replace(&mut self.position.source, source);
        self.report(place, MessageKind::Circle, text);
        self.position.source = old_source;
    }
}

#[cfg(test)]
#[path = "../tests/unit/test_checker.rs"]
mod tests;
