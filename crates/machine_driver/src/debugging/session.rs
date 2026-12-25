//! A conversation between a user and the debugger.

use emulator::debugger::{Debugger, StopReason, Tool, ToolError};

use super::commands::COMMANDS;
use super::console::Console;
use super::text::{format_instruction, format_main_registers};

/// An ending tells how a session came to its end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    /// The user wants to end the emulator.
    Quit,
    /// The user leaves and the machine runs on.
    Detach,
    /// The input ended or the connection was lost.
    Closed,
}

/// A session carries out commands until the user leaves.
pub struct Session<'a> {
    pub(super) debugger: &'a mut Debugger,
    pub(super) tools: &'a mut [Box<dyn Tool>],
    pub(super) console: &'a mut Console,
    pub(super) ending: Option<Ending>,
    /// Arguments of the current command as they were entered.
    pub(super) argument_text: String,
}

impl<'a> Session<'a> {
    /// Create a session.
    ///
    /// # Arguments
    /// * `debugger` - The debugger.
    /// * `tools` - Commands that the machine adds.
    /// * `console` - Where the user is.
    ///
    /// # Returns
    /// The session.
    pub fn new(
        debugger: &'a mut Debugger,
        tools: &'a mut [Box<dyn Tool>],
        console: &'a mut Console,
    ) -> Self {
        Self {
            debugger,
            tools,
            console,
            ending: None,
            argument_text: String::new(),
        }
    }

    /// Carry out commands until the session ends.
    ///
    /// # Returns
    /// How it ended.
    pub fn run(mut self) -> Ending {
        let state = self.describe_state();
        self.console
            .print_text(&format!("Z80 debugger, try help\n{state}"));
        while self.ending.is_none() {
            let Some(line) = self.console.read_command() else {
                return Ending::Closed;
            };
            let result = self.execute_line(&line);
            let text = result.unwrap_or_else(|error| format!("! {error}\n"));
            self.console.print_text(&text);
        }
        self.ending.unwrap_or(Ending::Closed)
    }

    /// Carry out one command line.
    ///
    /// # Arguments
    /// * `line` - The line. Empty lines and those that begin with `;` do
    ///   nothing.
    ///
    /// # Returns
    /// Text to show.
    ///
    /// # Errors
    /// Fails if the command is unknown or reports an error.
    fn execute_line(&mut self, line: &str) -> Result<String, ToolError> {
        let words: Vec<&str> = line.split_whitespace().collect();
        let Some((&name, arguments)) = words.split_first() else {
            return Ok(String::new());
        };
        if name.starts_with(';') {
            return Ok(String::new());
        }
        let rest = &line.trim_start()[name.len()..];
        self.argument_text = rest.trim_start().to_string();
        let command = COMMANDS
            .iter()
            .find(|command| command.name == name || command.short == name);
        if let Some(command) = command {
            return (command.run)(self, arguments);
        }
        let tool = self.tools.iter_mut().find(|tool| tool.get_name() == name);
        match tool {
            Some(tool) if tool.is_taking_text() => {
                tool.run(self.debugger, &[&self.argument_text])
            }
            Some(tool) => tool.run(self.debugger, arguments),
            None => Err(format!("unknown command {name}, try help").into()),
        }
    }

    /// Describe why and where the machine stopped.
    ///
    /// # Arguments
    /// * `reason` - Why it stopped.
    ///
    /// # Returns
    /// The text.
    pub(super) fn describe_stop(&self, reason: StopReason) -> String {
        let reason = match reason {
            StopReason::Goal => "",
            StopReason::Breakpoint => "breakpoint reached\n",
            StopReason::Pause => "paused\n",
        };
        format!("{reason}{}", self.describe_state())
    }

    /// Describe the registers and the next instruction.
    ///
    /// # Returns
    /// The text.
    pub(super) fn describe_state(&self) -> String {
        let machine = self.debugger.get_machine();
        let instruction = self.debugger.disassemble(self.debugger.get_pc());
        let halted = if machine.cpu.is_halted {
            "(halted)\n"
        } else {
            ""
        };
        format!(
            "{}{halted}{}",
            format_main_registers(machine),
            format_instruction(&instruction)
        )
    }
}
