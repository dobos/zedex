//! Functions that the compiler supplies itself.
//!
//! There is only one. `init()` gives all variables in `extern` sections their
//! start values, as these sections are not stored:
//!
//! ```text
//! [at(0x5C00), size(0x0100)] extern section RAM;
//! [section(RAM)] u8 lives = 3;
//!
//! void boot() {
//!     init();             lives is 3 from here on, and all others are 0
//!     main();
//! }
//! ```
//!
//! Only the compiler knows where the variables of a program are. So `init`
//! always means those of *this* program. A file that describes a ROM cannot
//! declare its own `init`, since it would be taken for this one.
//!
//! For the checker, it is a `naked inline` function without instructions. It
//! has a name, a type and `[destroys]`, and all rules for such functions are
//! true for it, too. The target writes the instructions when it knows all
//! variables. An `override` can take its place.

use std::sync::LazyLock;

use super::Checker;
use crate::directives::Definitions;
use crate::lexer::read_tokens;
use crate::messages::MessageKind;
use crate::parser::parse_file;
use crate::target::{INITIALIZER_SOURCE, RESET_ADDRESS};
use crate::tree::{DeclarationKind, Function};

/// The function `init`.
pub(super) static INITIALIZER: LazyLock<Function> =
    LazyLock::new(|| read_function(INITIALIZER_SOURCE));

/// Read a function of the compiler.
///
/// # Arguments
/// * `source` - Its text, without mistakes.
///
/// # Returns
/// The function.
fn read_function(source: &str) -> Function {
    let (tokens, _) = read_tokens(source.as_bytes());
    let file = parse_file(&tokens, &Definitions::new());
    let file = file.expect("the compiler has no mistakes in its own text");
    let declarations = file.declarations.into_iter();
    let mut functions = declarations.filter_map(|found| match found.kind {
        DeclarationKind::Function(function) => Some(function),
        _ => None,
    });
    functions.next().expect("there is a function in the text")
}

impl Checker<'_> {
    /// Warn about `extern` sections with variables if nobody calls `init`.
    ///
    /// # Details
    /// That can be right: the program can set them itself, or another one that
    /// is loaded later. In a ROM, it is most likely a mistake.
    pub(super) fn warn_unset_variables(&mut self) {
        if self.is_initialized {
            return;
        }
        let advice = if self.is_rom() {
            "this is a ROM, so it has to call init() after it was switched on"
        } else {
            "init() sets them"
        };
        for (section, variable) in self.external_contents.clone() {
            self.enter_symbol_file(section);
            let name = self.symbols[section].name;
            let place = self.symbols[section].place;
            let text = format!(
                "{name} is extern and not stored, so {variable} and all other \
                 variables in it have random values at the start; {advice}"
            );
            self.warn(place, MessageKind::UnsetVariables, text);
        }
    }

    /// Check whether the program is a ROM.
    ///
    /// # Returns
    /// True if it has something to store where the processor begins.
    fn is_rom(&self) -> bool {
        self.areas.values().any(|area| {
            let range = area.start.zip(area.size);
            !area.is_external
                && range.is_some_and(|(start, size)| {
                    (start..start + size).contains(&RESET_ADDRESS)
                })
        })
    }
}

#[cfg(test)]
#[path = "../../tests/unit/checker/test_built_in.rs"]
mod tests;
