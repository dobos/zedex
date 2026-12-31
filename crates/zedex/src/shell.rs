//! How a person talks to our programs: options and typed commands.

pub mod completion;
pub mod options;
pub mod system;
mod terminal;
pub mod transfer;

pub use terminal::{DEFAULT_HISTORY, Terminal};

/// Start of the line with which a debugger suggests the next command.
pub const SUGGESTION_MARK: &str = "suggestion: ";
