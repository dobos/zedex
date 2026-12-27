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
//! 3. `statements` and `expressions` go through all functions. The local
//!    variables come and go with their blocks, which `scopes` keeps track of.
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

use std::collections::BTreeMap;

use crate::messages::{MessageKind, Place, Problem, combine_problems};
use crate::program::Program;

mod display;
mod expressions;
mod names;
mod scopes;
mod statements;
mod types;
mod values;

use names::Symbol;
use scopes::{Local, Scopes};
use types::{KnownType, Layout};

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

    // Answers, by the place on the list. Nothing stands for a mistake.
    types: BTreeMap<usize, Option<KnownType>>,
    values: BTreeMap<usize, Option<i64>>,
    layouts: BTreeMap<usize, Option<Layout>>,
    /// All parameters and local variables of each function.
    locals: BTreeMap<usize, Vec<Local>>,

    /// What is worked out at the moment. Each needs the one behind it.
    path: Vec<Step>,
    /// The file that is checked at the moment.
    source: usize,
    /// The local names that are known at the moment.
    scopes: Scopes,
    /// Whether a function is checked at the moment.
    is_in_function: bool,
    /// Unknown names in the function so far, with their places.
    unknown: Vec<(String, Place)>,
    /// The mistakes in each file.
    problems: Vec<Vec<Problem>>,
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
}

/// A step is a question that is worked out.
struct Step {
    question: Question,
    symbol: usize,
    /// The file that was checked before.
    old_source: usize,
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
            types: BTreeMap::new(),
            values: BTreeMap::new(),
            layouts: BTreeMap::new(),
            locals: BTreeMap::new(),
            path: vec![],
            source: 0,
            scopes: Scopes::default(),
            is_in_function: false,
            unknown: vec![],
            problems: vec![vec![]; program.sources.len()],
        };
        checker.collect_names();
        for index in 0..checker.symbols.len() {
            checker.resolve_symbol(index);
        }
        for index in 0..checker.symbols.len() {
            checker.check_function(index);
        }
        checker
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
        combine_problems(earlier, self.problems[source].clone())
    }

    /// Report a mistake in the current file. The same one is only noted once.
    ///
    /// # Arguments
    /// * `place` - Where it is.
    /// * `kind` - Which kind of mistake it is.
    /// * `text` - What is wrong.
    fn report(&mut self, place: Place, kind: MessageKind, text: String) {
        let problem = Problem { place, kind, text };
        let problems = &mut self.problems[self.source];
        if !problems.contains(&problem) {
            problems.push(problem);
        }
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
            let old_source = std::mem::replace(&mut self.source, source);
            self.report(place, MessageKind::DeepNesting, text);
            self.source = old_source;
            return false;
        }
        self.path.push(Step {
            question,
            symbol,
            old_source: self.source,
        });
        self.source = self.symbols[symbol].source;
        true
    }

    /// End what `begin_step` began, and go back to the file before it.
    fn end_step(&mut self) {
        if let Some(step) = self.path.pop() {
            self.source = step.old_source;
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
        let old_source = std::mem::replace(&mut self.source, source);
        self.report(place, MessageKind::Circle, text);
        self.source = old_source;
    }
}

#[cfg(test)]
#[path = "../tests/unit/test_checker.rs"]
mod tests;
