//! Commands that a machine or a program adds to the debugger.

use std::error::Error;

use super::Debugger;
use crate::device::drive::Request;

/// A tool error is any error that a tool reports to the user.
pub type ToolError = Box<dyn Error>;

/// A suggestion is a command that serves a request, and the file for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Suggestion {
    /// The command in front of the file, with a space at its end.
    pub command: String,
    /// The same for a file that can exist and is replaced.
    pub replacing_command: String,
    /// The file, or nothing if the user has to choose one.
    pub file: Option<String>,
    /// Ending of the names of such files, without a dot.
    pub ending: String,
}

impl Suggestion {
    /// Build the line that the user can enter.
    ///
    /// # Returns
    /// The command, or its beginning if there is no file.
    pub fn build_line(&self) -> String {
        format!("{}{}", self.command, self.file.as_deref().unwrap_or(""))
    }
}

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

    /// List the ways to write the arguments, for completion with Tab.
    ///
    /// # Returns
    /// A text like that of `get_arguments` for each way. Words in capitals
    /// stand for something else: `FILE`, `FILE:LINE`, `ADDRESS`, `VALUE`,
    /// `NAME`, `REGISTER` and `KEY` are completed.
    fn list_usages(&self) -> Vec<&str> {
        vec![self.get_arguments()]
    }

    /// Check whether the machine runs on after the command.
    ///
    /// # Arguments
    /// * `arguments` - Words that follow the name.
    ///
    /// # Returns
    /// True if `run` only prepares the machine. The debugger then lets it
    /// run until a breakpoint or a pause.
    fn is_endless(&self, _arguments: &[&str]) -> bool {
        false
    }

    /// Describe the state of the tool after the machine has run on.
    ///
    /// # Returns
    /// Text to show, or an empty one.
    fn describe_state(&self) -> String {
        String::new()
    }

    /// Suggest a command that serves a request of the machine.
    ///
    /// # Arguments
    /// * `request` - The request.
    ///
    /// # Returns
    /// The command and its file, or nothing if the tool cannot serve this
    /// request.
    fn suggest_command(&self, _request: &Request) -> Option<Suggestion> {
        None
    }

    /// Load a program and stop where it begins.
    ///
    /// # Arguments
    /// * `debugger` - Debugger with the paused machine.
    /// * `path` - File of the program.
    /// * `is_pausing` - Function to ask regularly whether to give up.
    ///
    /// # Returns
    /// Text to show, or nothing if the tool does not know such files.
    ///
    /// # Errors
    /// Fails if the program cannot be loaded.
    fn start_program(
        &mut self,
        _debugger: &mut Debugger,
        _path: &str,
        _is_pausing: &mut dyn FnMut() -> bool,
    ) -> Result<Option<String>, ToolError> {
        Ok(None)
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
