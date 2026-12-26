//! Commands that a machine or a program adds to the debugger.

use std::error::Error;

use super::Debugger;

/// A tool error is any error that a tool reports to the user.
pub type ToolError = Box<dyn Error>;

/// A tool is an additional debugger command.
///
/// Tools serve what only some machines have, such as a display.
pub trait Tool {
    /// Get the name of the command.
    ///
    /// # Returns
    /// The name, one word in lower case.
    fn get_name(&self) -> &str;

    /// Get the arguments of the command for the help text.
    ///
    /// # Returns
    /// Names of the arguments, or an empty text.
    fn get_arguments(&self) -> &str;

    /// Get a short description for the help text.
    ///
    /// # Returns
    /// One line of text.
    fn get_summary(&self) -> &str;

    /// Check whether the command takes a text with all its spaces.
    ///
    /// # Returns
    /// True to receive everything behind the name as a single argument.
    fn is_taking_text(&self) -> bool {
        false
    }

    /// Check whether the command runs the machine until the user pauses it.
    ///
    /// # Returns
    /// True to tell the user how to pause.
    fn is_endless(&self) -> bool {
        false
    }

    /// Carry out the command.
    ///
    /// # Arguments
    /// * `debugger` - Debugger with the paused machine.
    /// * `arguments` - Words that follow the name.
    /// * `is_pausing` - Function to ask regularly whether the user wants to
    ///   pause, if the tool runs the machine.
    ///
    /// # Returns
    /// Text to show to the user.
    ///
    /// # Errors
    /// Fails if the arguments are wrong or the work cannot be done.
    fn run(
        &mut self,
        debugger: &mut Debugger,
        arguments: &[&str],
        is_pausing: &mut dyn FnMut() -> bool,
    ) -> Result<String, ToolError>;
}
