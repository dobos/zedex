//! A conversation between a user and the debugger.

use zedex::shell::system::{SHELL_MARK, run_shell_command};

use super::Console;
use super::commands::COMMANDS;
use super::completion::complete_command;
use crate::debug::text::{
    describe_reason, format_address, format_instruction, format_main_registers,
    format_run_time, format_source_lines,
};
use crate::debug::{
    Debugger, Goal, HistoryEvent, RunTime, StopReason, Tool, ToolError,
};
use crate::device::drive::{DriveAction, Request};
use crate::host::display::LiveDisplay;
use crate::host::files::FileAccess;
use crate::memory::MemoryLayout;
use crate::target::PROCESSOR_NAME;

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

/// Describe what happens if the user does not serve a request.
///
/// # Arguments
/// * `request` - What the program wants.
///
/// # Returns
/// The text, without a line end.
pub fn describe_consequence(request: &Request) -> &'static str {
    match request.action {
        DriveAction::Load | DriveAction::Compare => "run goes on without",
        DriveAction::Save => "run goes on, but nothing is stored",
    }
}

/// A session carries out commands until the user leaves.
pub struct Session<'a> {
    pub(in crate::debug) debugger: &'a mut Debugger,
    pub(in crate::debug) tools: &'a mut [Box<dyn Tool>],
    pub(in crate::debug) console: &'a mut Console,
    pub(in crate::debug) display: Option<&'a LiveDisplay>,
    pub(in crate::debug) files: &'a FileAccess,
    pub(in crate::debug) ending: Option<Ending>,
    /// Arguments of the current command as they were entered.
    pub(in crate::debug) argument_text: String,
    /// Time of the machine when the current command began.
    start_time: RunTime,
    /// Number of the frame that the user looks at, 0 for the current routine.
    pub(in crate::debug) frame: usize,
    /// True if the machine has to run after the command. Only an editor lets
    /// it run on while the user can do something else.
    pub(in crate::debug) is_running_on: bool,
}

impl<'a> Session<'a> {
    /// Create a session.
    ///
    /// # Arguments
    /// * `debugger` - The debugger.
    /// * `tools` - Commands that the machine adds.
    /// * `console` - Where the user is.
    /// * `display` - Live display of the machine, if there is one.
    /// * `files` - Access to the files of the user.
    ///
    /// # Returns
    /// The session.
    pub fn new(
        debugger: &'a mut Debugger,
        tools: &'a mut [Box<dyn Tool>],
        console: &'a mut Console,
        display: Option<&'a LiveDisplay>,
        files: &'a FileAccess,
    ) -> Self {
        Self {
            start_time: debugger.get_run_time(),
            debugger,
            tools,
            console,
            display,
            files,
            ending: None,
            argument_text: String::new(),
            frame: 0,
            is_running_on: false,
        }
    }

    /// Carry out commands until the session ends.
    ///
    /// # Returns
    /// How it ended.
    pub fn run(mut self) -> Ending {
        let state = self.describe_state();
        self.console.print_text(&format!(
            "{PROCESSOR_NAME} debugger, try help\n{state}"
        ));
        // An earlier user may have seen the request, but this one has not.
        self.debugger.take_new_request();
        if let Some(request) = self.debugger.get_machine().get_request() {
            let request = request.clone();
            self.show_request(&request);
        }
        while self.ending.is_none() {
            if let Some(display) = self.display {
                display.show_current_picture(self.debugger.get_machine());
            }
            let (debugger, tools) = (&*self.debugger, &*self.tools);
            let mut complete =
                |line: &str| complete_command(debugger, tools, line);
            let Some(line) = self.console.read_command(&mut complete) else {
                return Ending::Closed;
            };
            if let Some(display) = self.display {
                display.update_keys(self.debugger.get_machine_mut());
            }
            let place = self.get_place();
            let result = self.execute_line(&line);
            if self.get_place() != place {
                self.frame = 0;
            }
            let text = result.unwrap_or_else(|error| format!("! {error}\n"));
            self.console.print_text(&text);
            if let Some(request) = self.debugger.take_new_request() {
                self.show_request(&request);
            }
        }
        self.ending.unwrap_or(Ending::Closed)
    }

    /// Get what is different after the machine has run.
    ///
    /// # Returns
    /// The time, PC and SP.
    fn get_place(&self) -> (RunTime, u16, u16) {
        let debugger = &self.debugger;
        (
            debugger.get_run_time(),
            debugger.get_pc(),
            debugger.get_sp(),
        )
    }

    /// Get the place at which the selected frame stands.
    ///
    /// # Returns
    /// PC, or in an outer frame the address of the call, and what the CPU sees
    /// or saw there.
    pub(in crate::debug) fn get_frame_place(&self) -> (u16, MemoryLayout) {
        let frames = self.debugger.list_frames();
        // The current routine always has a frame.
        let frame = &frames[self.frame.min(frames.len() - 1)];
        let view = self.debugger.get_earlier_view(frame.layout);
        (frame.address, view.layout.clone())
    }

    /// Tell the user what the program needs and how to serve it.
    ///
    /// # Arguments
    /// * `request` - What the program wants.
    fn show_request(&mut self, request: &Request) {
        let consequence = describe_consequence(request);
        self.console
            .print_text(&format!("{}\n{consequence}\n", request.describe()));
        let command = self
            .tools
            .iter()
            .find_map(|tool| tool.suggest_command(request));
        if let Some(command) = command {
            self.console.suggest_command(command.build_line());
        }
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
    pub(in crate::debug) fn execute_line(
        &mut self,
        line: &str,
    ) -> Result<String, ToolError> {
        if let Some(command) = line.trim_start().strip_prefix(SHELL_MARK) {
            // The port has no password, so nobody gets a shell through it.
            if self.console.can_detach() {
                let message = "commands of the shell work only in zdb and \
                               with --debug console";
                return Err(message.into());
            }
            run_shell_command(command)?;
            return Ok(String::new());
        }
        let words: Vec<&str> = line.split_whitespace().collect();
        let Some((&name, arguments)) = words.split_first() else {
            return Ok(String::new());
        };
        if name.starts_with(';') {
            return Ok(String::new());
        }
        self.start_time = self.debugger.get_run_time();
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
            Some(tool) => {
                let text = [self.argument_text.as_str()];
                let arguments = if tool.is_taking_text() {
                    &text
                } else {
                    arguments
                };
                let console = &mut *self.console;
                let is_endless = tool.is_endless(arguments);
                if is_endless {
                    console.print_text(console.get_pause_hint());
                }
                let is_pausing = &mut || console.is_pausing();
                let mut text =
                    tool.run(self.debugger, arguments, is_pausing)?;
                if is_endless && self.console.can_run_on() {
                    self.is_running_on = true;
                } else if is_endless {
                    let console = &mut *self.console;
                    let is_pausing = &mut || console.is_pausing();
                    let reason = self.debugger.run(Goal::Endless, is_pausing);
                    let state = tool.describe_state();
                    let pc = self.debugger.get_pc();
                    let view = self.debugger.get_next_view();
                    let place = format_address(&view, pc);
                    let reason = match describe_reason(reason).trim_end() {
                        "" => "stopped",
                        reason => reason,
                    };
                    text += &format!("{reason} at {place}\n{state}");
                    text += &self.describe_time();
                    let location = view.locate(pc);
                    text += &format_source_lines(view.symbols, location);
                }
                Ok(text)
            }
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
    pub(in crate::debug) fn describe_stop(&self, reason: StopReason) -> String {
        let reason = describe_reason(reason);
        let last_event =
            self.debugger.get_history().back().map(|entry| entry.event);
        let served = match last_event {
            Some(HistoryEvent::Served) => {
                "a drive has done the work of the routine\n"
            }
            _ => "",
        };
        let time = self.describe_time();
        format!("{reason}{served}{time}{}", self.describe_state())
    }

    /// Describe the time since the machine stopped before.
    ///
    /// # Returns
    /// The text.
    fn describe_time(&self) -> String {
        let time = self.debugger.get_run_time().subtract(self.start_time);
        format_run_time(time)
    }

    /// Describe the registers, the source line and the next instruction.
    ///
    /// # Returns
    /// The text.
    pub(in crate::debug) fn describe_state(&self) -> String {
        let machine = self.debugger.get_machine();
        let pc = self.debugger.get_pc();
        let view = self.debugger.get_next_view();
        let instruction = self.debugger.disassemble_next();
        let place = match view.describe_address(pc) {
            Some(name) => format!("{name}:\n"),
            None => String::new(),
        };
        let halted = if machine.cpu.is_halted {
            "(halted)\n"
        } else {
            ""
        };
        format!(
            "{}{halted}{place}{}{}",
            format_main_registers(&machine.cpu.registers),
            format_source_lines(view.symbols, view.locate(pc)),
            format_instruction(&view, &instruction)
        )
    }
}
