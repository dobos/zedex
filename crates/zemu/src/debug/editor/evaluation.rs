//! What an editor does with typed text: commands, their completion, values
//! to watch, and changes of registers and the stack.

use zedex::shell::completion::complete_line;
use zedex::vscode::debug::{Ending as TextEnding, Event, Reply, Variable};

use super::views::Target;
use super::{Adapter, Run};
use crate::debug::StopReason;
use crate::debug::console::Console;
use crate::debug::console::completion::complete_command;
use crate::debug::console::session::{Ending, Session};
use crate::debug::console::variables::write_object;
use crate::debug::registers::RegisterKind;
use crate::debug::text::parse_value;

/// The command that stops the running machine.
const PAUSE_COMMAND: &str = "pause";

impl Adapter<'_> {
    /// Carry out a command of `zdb`.
    ///
    /// # Arguments
    /// * `text` - The command. More lines are more commands.
    /// * `frame` - The frame that the user has selected, if there is one.
    ///
    /// # Returns
    /// The reply, and an event if the machine does something else now.
    ///
    /// # Errors
    /// Fails if the first command fails. Errors of others are only shown.
    ///
    /// # Details
    /// If the machine was running, it goes on, unless the command has run it
    /// to another place.
    pub(super) fn run_command(
        &mut self,
        text: &str,
        frame: Option<usize>,
    ) -> Result<(Reply, Option<Event>), String> {
        let done = Reply::Value(Variable::default());
        if text.trim() == PAUSE_COMMAND && self.run.is_some() {
            return Ok((done, self.leave_run()));
        }
        if let Some(display) = self.display {
            display.update_keys(self.debugger.get_machine_mut());
        }
        let frame = frame.and_then(|frame| self.get_views().find_owner(frame));
        let start_time = self.debugger.get_run_time();
        let old_level = self.debugger.symbols.level;
        let old_breakpoints = self.debugger.get_breakpoints().clone();
        let mut console = Console::open_editor(&self.link, text);
        let mut session = Session::new(
            self.debugger,
            self.tools,
            &mut console,
            self.display,
            self.files,
        );
        session.frame = frame.unwrap_or(0);
        let mut error = None;
        let mut is_first = true;
        while let Some(line) = session.console.take_script_line() {
            if !is_first {
                session.console.print_text(&format!("> {line}\n"));
            }
            match session.execute_line(&line) {
                Ok(text) => session.console.print_text(&text),
                Err(reason) if is_first => error = Some(reason.to_string()),
                Err(reason) => {
                    session.console.print_text(&format!("! {reason}\n"));
                }
            }
            if session.debugger.get_run_time() != start_time {
                // The frame that was selected has gone.
                session.frame = 0;
            }
            is_first = false;
            if session.ending.is_some() || error.is_some() {
                break;
            }
        }
        let is_running_on = session.is_running_on;
        let mut ending = session.ending;
        let was_running = self.run.is_some();
        self.update_breakpoints(&old_breakpoints);
        if ending == Some(Ending::Detach) && self.is_launched {
            let reason = "the editor has started this emulator and ends it; \
                          only after attaching, the machine can run on";
            error = Some(reason.to_string());
            ending = None;
        }
        if ending.is_some() {
            self.ending = ending;
            return Ok((done, Some(Event::Terminated)));
        }
        let has_run = self.debugger.get_run_time() != start_time;
        if is_running_on && was_running && !has_run {
            return Err("the machine is running already".into());
        }
        let event = if is_running_on {
            self.start_time = start_time;
            self.views = None;
            self.run = Some(Run::Endless);
            Some(Event::Continued)
        } else if has_run {
            self.start_time = start_time;
            self.run = None;
            let pc = self.debugger.get_pc();
            let is_breakpoint = self.debugger.get_breakpoints().contains(&pc);
            Some(self.describe_stop(if is_breakpoint {
                StopReason::Breakpoint
            } else {
                StopReason::Goal
            }))
        } else if was_running {
            None
        } else if self.debugger.symbols.level != old_level {
            // The editor only opens the other file if the machine seems to
            // have stopped again.
            Some(self.describe_stop(StopReason::Goal))
        } else {
            self.describe_change()
        };
        match error {
            None => Ok((done, event)),
            Some(reason) => {
                // The reason does not need to be the first to arrive.
                if let Some(event) = event {
                    self.send_event(&event);
                }
                Err(reason)
            }
        }
    }

    /// Forget what the editor has seen, because something has changed.
    ///
    /// # Returns
    /// An event for the editor.
    fn describe_change(&mut self) -> Option<Event> {
        self.views = None;
        self.has_changed_event.then_some(Event::Changed)
    }

    /// List what can stand at the end of a command.
    ///
    /// # Arguments
    /// * `text` - The unfinished command.
    ///
    /// # Returns
    /// The endings. Files are those on the computer of the emulator.
    pub(super) fn complete(&self, text: &str) -> Vec<TextEnding> {
        let (debugger, tools) = (&*self.debugger, &*self.tools);
        let completion = complete_line(text, &mut |line| {
            complete_command(debugger, tools, line)
        });
        let replaced = text.get(completion.start..).unwrap_or_default();
        let build_ending = |word: String| TextEnding {
            text: word.trim_end().to_string(),
            replaced: replaced.to_string(),
        };
        completion.words.into_iter().map(build_ending).collect()
    }

    /// Get the value of an expression.
    ///
    /// # Arguments
    /// * `text` - The expression.
    /// * `frame` - The frame whose registers are used, if one is selected.
    /// * `is_hovered` - True if it only stands under the mouse.
    ///
    /// # Returns
    /// The value as the user sees it, and its parts.
    ///
    /// # Errors
    /// Fails if this is no expression.
    pub(super) fn read_value(
        &mut self,
        text: &str,
        frame: Option<usize>,
        is_hovered: bool,
    ) -> Result<Variable, String> {
        self.get_views();
        let debugger = &*self.debugger;
        let views = self.views.as_mut().ok_or("nothing is known")?;
        views.read_value(debugger, text, frame.unwrap_or(0), is_hovered)
    }

    /// Change a register, a flag, a value on the stack or a variable of the
    /// program.
    ///
    /// # Arguments
    /// * `group` - The group to which it belongs.
    /// * `name` - Its name.
    /// * `text` - The new value. Only the first word counts, because the
    ///   user edits a text such as `0x8034 (32820) message`.
    ///
    /// # Returns
    /// The reply with the new value, and an event.
    ///
    /// # Errors
    /// Fails if it cannot be changed or cannot hold the value.
    pub(super) fn set_variable(
        &mut self,
        group: usize,
        name: &str,
        text: &str,
    ) -> Result<(Reply, Option<Event>), String> {
        self.get_views();
        let views = self.views.as_ref().ok_or("nothing is known")?;
        if let Some((owner, object)) =
            views.find_object(self.debugger, group, name)
        {
            let shown = write_object(self.debugger, owner, object, text)?;
            let event = self.has_changed_event.then_some(Event::Changed);
            return Ok((Reply::Changed(shown), event));
        }
        let target = views.find_target(self.debugger, group, name)?;
        let word = text.split_whitespace().next().unwrap_or_default();
        let number = parse_value(self.debugger, word)?;
        let too_large = || format!("{word} is too large for {name}");
        let value = u16::try_from(number).map_err(|_| too_large())?;
        let machine = self.debugger.get_machine_mut();
        let is_changed = match &target {
            Target::Register(register) => {
                register.write(&mut machine.cpu, value)
            }
            Target::Flag(register, flag) if value <= 1 => {
                let bit = u16::from(flag.bit);
                let others = register.read(&machine.cpu.registers) & !bit;
                register.write(&mut machine.cpu, others | (value * bit))
            }
            Target::Byte(address) if value <= 0xFF => {
                machine.poke_memory(*address, value as u8)
            }
            Target::Word(address) => {
                let [low, high] = value.to_le_bytes();
                machine.poke_memory(*address, low)
                    && machine.poke_memory(address.wrapping_add(1), high)
            }
            Target::Flag(..) | Target::Byte(_) => false,
        };
        if !is_changed {
            return Err(too_large());
        }
        if let Target::Register(register) = target
            && register.kind == RegisterKind::Code
        {
            self.entered_macros = 0;
            let event = self.describe_change();
            return {
                let value = self.read_value(name, None, false)?.value;
                Ok((Reply::Changed(value), event))
            };
        }
        // The other values keep their numbers, because the user may change
        // several of them.
        let debugger = &*self.debugger;
        let views = self.views.as_mut().ok_or("nothing is known")?;
        views.refresh(debugger);
        let variables = views.list_variables(debugger, group, 0..usize::MAX);
        let shown = variables
            .into_iter()
            .flatten()
            .find(|variable| variable.name == name)
            .map_or_else(|| word.to_string(), |variable| variable.value);
        let event = self.has_changed_event.then_some(Event::Changed);
        Ok((Reply::Changed(shown), event))
    }
}
