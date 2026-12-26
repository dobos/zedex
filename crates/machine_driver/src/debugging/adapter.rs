//! A conversation between an editor and the debugger.
//!
//! While the machine runs, each request interrupts it for a moment. The run
//! then goes on where it was, unless the request has ended it.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::ops::Range;
use std::path::{Path, PathBuf};

use debug_protocol::{
    Action, Breakpoint, Event, ProtocolLink, Reply, StopCause,
};
use emulator::debugger::symbols::SourcePlace;
use emulator::debugger::{Debugger, Goal, LineMode, StopReason, Tool};

use super::session::Ending;
use super::views::Views;
use crate::display::LiveDisplay;

/// Name of the only thread.
const THREAD_NAME: &str = "Z80";

/// A run is what the machine does until it stops.
#[derive(Clone, Debug)]
enum Run {
    /// It runs until a breakpoint.
    Endless,
    /// It goes to the next line, also in calls.
    StepIn,
    /// It goes to the next line, over calls.
    StepOver {
        /// Number of calls when the step began.
        depth: usize,
        /// Code of the line where it began.
        line: Option<Range<u32>>,
        /// Code of the macro that is passed over, if there is one.
        macro_code: Option<Range<u32>>,
    },
    /// It returns from a routine.
    StepOut {
        /// Number of calls when the step began.
        depth: usize,
    },
}

/// An adapter carries out the requests of an editor until it leaves.
pub struct Adapter<'a> {
    debugger: &'a mut Debugger,
    tools: &'a mut [Box<dyn Tool>],
    display: Option<&'a LiveDisplay>,
    link: ProtocolLink,
    /// What the machine is doing, or nothing if it stands.
    run: Option<Run>,
    /// What the editor has seen since the machine stopped.
    views: Option<Views>,
    /// True if the editor has started the emulator for itself.
    is_launched: bool,
    /// True to stay paused at the beginning.
    is_stopping: bool,
    /// Number of macros that begin at the next instruction and that the user
    /// has entered, from the outermost one.
    entered_macros: usize,
    /// Address and line of the breakpoints in each source file.
    breakpoints: BTreeMap<PathBuf, Vec<(u16, usize)>>,
    /// Breakpoints that somebody else has set.
    foreign_breakpoints: BTreeSet<u16>,
    ending: Option<Ending>,
}

impl<'a> Adapter<'a> {
    /// Create an adapter.
    ///
    /// # Arguments
    /// * `debugger` - The debugger.
    /// * `tools` - Commands that the machine adds.
    /// * `display` - Live display of the machine, if there is one.
    /// * `link` - The connection to the editor.
    ///
    /// # Returns
    /// The adapter.
    pub fn new(
        debugger: &'a mut Debugger,
        tools: &'a mut [Box<dyn Tool>],
        display: Option<&'a LiveDisplay>,
        link: ProtocolLink,
    ) -> Self {
        Self {
            foreign_breakpoints: debugger.get_breakpoints().clone(),
            debugger,
            tools,
            display,
            link,
            run: None,
            views: None,
            is_launched: false,
            is_stopping: false,
            entered_macros: 0,
            breakpoints: BTreeMap::new(),
            ending: None,
        }
    }

    /// Carry out requests until the editor leaves.
    ///
    /// # Returns
    /// How it ended.
    pub fn serve(mut self) -> Ending {
        let ending = loop {
            if let Some(ending) = self.ending {
                break ending;
            }
            if self.run.is_some() {
                self.go_on();
            } else if let Some(display) = self.display {
                display.show_current_picture(self.debugger.get_machine());
            }
            let Some(request) = self.link.take_request() else {
                break if self.is_launched {
                    Ending::Quit
                } else {
                    Ending::Closed
                };
            };
            let result = request.action.clone();
            let result = result.and_then(|action| self.execute(action));
            let (reply, event) = match result {
                Ok(answers) => answers,
                Err(reason) => (Reply::Failed(reason), None),
            };
            self.link.send_reply(&request, &reply);
            if let Some(event) = event {
                self.link.send_event(&event);
            }
        };
        for path in self.breakpoints.keys().cloned().collect::<Vec<_>>() {
            self.remove_breakpoints(&path);
        }
        ending
    }

    /// Run the machine until it stops or a request arrives.
    fn go_on(&mut self) {
        while let Some(run) = self.run.clone() {
            if let Some(display) = self.display {
                display.update_keys(self.debugger.get_machine_mut());
            }
            let reason = self.advance(&run);
            // Only the link asks for a pause, so there is a request.
            if reason == StopReason::Pause {
                return;
            }
            self.run = None;
            if let Some(display) = self.display {
                display.show_current_picture(self.debugger.get_machine());
            }
            let event = self.describe_stop(reason);
            self.link.send_event(&event);
        }
        // The caller waits for the next request now.
    }

    /// Run the machine a part of the way.
    ///
    /// # Arguments
    /// * `run` - Where to go. The machine may be on its way already.
    ///
    /// # Returns
    /// Why the machine stopped; `Pause` if a request has arrived.
    fn advance(&mut self, run: &Run) -> StopReason {
        let link = &mut self.link;
        let is_pausing = &mut || link.has_work();
        let debugger = &mut *self.debugger;
        match run {
            Run::Endless => debugger.run(Goal::Endless, is_pausing),
            Run::StepIn => debugger
                .step_line(LineMode::Into, is_pausing)
                .unwrap_or_else(|| debugger.run(Goal::Steps(1), is_pausing)),
            Run::StepOut { depth } => {
                debugger.run(Goal::FramesBelow(*depth), is_pausing)
            }
            Run::StepOver {
                depth,
                line,
                macro_code,
            } => {
                let has_sources = debugger.symbols.has_sources();
                let is_passed = |pc: u16| {
                    let code = macro_code.as_ref();
                    code.is_some_and(|code| code.contains(&pc.into()))
                };
                let mode = LineMode::Over {
                    entered_macros: self.entered_macros,
                };
                // A step that was interrupted inside of a call returns first.
                let is_in_call = debugger.get_calls().len() > *depth;
                if is_in_call && (line.is_some() || !has_sources) {
                    let goal = Goal::FramesBelow(depth + 1);
                    let reason = debugger.run(goal, is_pausing);
                    let pc = debugger.get_pc();
                    let code = debugger.symbols.find_line_code(pc);
                    let is_new_line = code.as_ref().is_some_and(|code| {
                        code.start == u32::from(pc)
                            || Some(code) != line.as_ref()
                    });
                    let is_done = !has_sources || is_new_line && !is_passed(pc);
                    if reason != StopReason::Goal || is_done {
                        return reason;
                    }
                }
                loop {
                    let reason = debugger
                        .step_line(mode, is_pausing)
                        .unwrap_or_else(|| debugger.step_over(is_pausing));
                    // This matters only after an interruption in a macro.
                    let is_inside = is_passed(debugger.get_pc());
                    if reason != StopReason::Goal || !is_inside {
                        return reason;
                    }
                }
            }
        }
    }

    /// Carry out a request.
    ///
    /// # Arguments
    /// * `action` - What the editor wants.
    ///
    /// # Returns
    /// The reply, and an event to send after it.
    ///
    /// # Errors
    /// Fails with a reason for the user.
    fn execute(
        &mut self,
        action: Action,
    ) -> Result<(Reply, Option<Event>), String> {
        let reply = match action {
            Action::Initialize => Reply::Capabilities,
            Action::Launch {
                program,
                is_stopping,
            } => {
                self.is_launched = true;
                self.is_stopping = is_stopping;
                if let Some(program) = program {
                    self.start_program(&program)?;
                }
                return Ok((Reply::Done, Some(Event::Initialized)));
            }
            Action::Attach { is_stopping } => {
                self.is_stopping = is_stopping;
                return Ok((Reply::Done, Some(Event::Initialized)));
            }
            Action::SetBreakpoints { path, lines } => {
                Reply::Breakpoints(self.set_breakpoints(&path, &lines))
            }
            Action::FinishConfiguration => {
                return Ok((Reply::Done, self.begin()));
            }
            Action::ListThreads => Reply::Thread(THREAD_NAME.to_string()),
            Action::ListFrames { start, count } => {
                let frames = self.get_views().get_frames();
                let wanted = frames.iter().skip(start);
                Reply::Frames {
                    frames: wanted
                        .take(count.unwrap_or(usize::MAX))
                        .cloned()
                        .collect(),
                    total: frames.len(),
                }
            }
            Action::ListScopes { frame } => {
                let scopes = self.get_views().list_scopes(frame);
                Reply::Scopes(scopes.ok_or("this frame has gone")?)
            }
            Action::ListVariables { group } => {
                self.get_views();
                let debugger = &*self.debugger;
                let views = self.views.as_mut();
                let variables = views
                    .and_then(|views| views.list_variables(debugger, group));
                Reply::Variables(variables.ok_or("these values have gone")?)
            }
            Action::Continue => self.start_run(Run::Endless)?,
            Action::StepIn => {
                let pc = self.debugger.get_pc();
                let macros = self.debugger.symbols.count_macro_starts(pc);
                if self.run.is_none() && self.entered_macros < macros {
                    // Nothing runs: the user only looks into the macro.
                    self.entered_macros += 1;
                    self.views = None;
                    let cause = StopCause::Step;
                    let event = Event::Stopped { cause, text: None };
                    return Ok((Reply::Done, Some(event)));
                }
                self.start_run(Run::StepIn)?
            }
            Action::StepOver => {
                let pc = self.debugger.get_pc();
                let symbols = &self.debugger.symbols;
                self.start_run(Run::StepOver {
                    depth: self.debugger.get_calls().len(),
                    line: symbols.find_line_code(pc),
                    macro_code: symbols
                        .find_macro_code(pc, self.entered_macros),
                })?
            }
            Action::StepOut => match self.debugger.get_calls().len() {
                0 => return Err("there is no call to return from".into()),
                depth => self.start_run(Run::StepOut { depth })?,
            },
            Action::Pause => {
                let is_running = self.run.take().is_some();
                let event = self.describe_stop(StopReason::Pause);
                return Ok((Reply::Done, is_running.then_some(event)));
            }
            Action::Disconnect { is_ending } => {
                let is_ending = is_ending.unwrap_or(self.is_launched);
                self.ending = Some(if is_ending {
                    Ending::Quit
                } else {
                    Ending::Detach
                });
                Reply::Done
            }
        };
        Ok((reply, None))
    }

    /// Get what the editor sees while the machine stands.
    ///
    /// # Returns
    /// The views. They are made when they are needed first.
    fn get_views(&mut self) -> &mut Views {
        self.views.get_or_insert_with(|| {
            Views::new(self.debugger, self.entered_macros)
        })
    }

    /// Load a program and stop at its beginning.
    ///
    /// # Arguments
    /// * `path` - File of the program.
    ///
    /// # Errors
    /// Fails if the machine cannot start it.
    fn start_program(&mut self, path: &str) -> Result<(), String> {
        for tool in self.tools.iter_mut() {
            let link = &mut self.link;
            let text = tool
                .start_program(self.debugger, path, &mut || link.is_ending())
                .map_err(|error| error.to_string())?;
            if let Some(text) = text {
                self.link.send_event(&Event::Output(text));
                return Ok(());
            }
        }
        Err(format!("this machine cannot start {path}"))
    }

    /// Begin to run after the editor has set all breakpoints.
    ///
    /// # Returns
    /// An event if the machine stays paused.
    fn begin(&mut self) -> Option<Event> {
        let pc = self.debugger.get_pc();
        let cause = if self.is_stopping {
            StopCause::Entry
        } else if self.debugger.get_breakpoints().contains(&pc) {
            return Some(self.describe_stop(StopReason::Breakpoint));
        } else {
            self.run = Some(Run::Endless);
            return None;
        };
        Some(Event::Stopped { cause, text: None })
    }

    /// Let the machine run.
    ///
    /// # Arguments
    /// * `run` - Where to go.
    ///
    /// # Returns
    /// The reply.
    ///
    /// # Errors
    /// Fails if it is running already.
    fn start_run(&mut self, run: Run) -> Result<Reply, String> {
        if self.run.is_some() {
            return Err("the machine is running".to_string());
        }
        self.views = None;
        self.run = Some(run);
        Ok(Reply::Done)
    }

    /// Describe why the machine has stopped.
    ///
    /// # Arguments
    /// * `reason` - Why.
    ///
    /// # Returns
    /// The event for the editor.
    fn describe_stop(&mut self, reason: StopReason) -> Event {
        self.views = None;
        self.entered_macros = self.count_entered_macros(reason);
        let cause = match reason {
            StopReason::Goal => StopCause::Step,
            StopReason::Breakpoint => StopCause::Breakpoint,
            StopReason::Pause | StopReason::Request => StopCause::Pause,
        };
        let request = self.debugger.take_new_request();
        Event::Stopped {
            cause,
            text: request.map(|request| request.describe()),
        }
    }

    /// Decide which macros are shown as entered at the next instruction.
    ///
    /// # Arguments
    /// * `reason` - Why the machine has stopped.
    ///
    /// # Returns
    /// Their number from the outermost one. It is 0 except for a breakpoint
    /// that the user has set inside of a macro.
    fn count_entered_macros(&self, reason: StopReason) -> usize {
        if reason != StopReason::Breakpoint {
            return 0;
        }
        let pc = self.debugger.get_pc();
        let symbols = &self.debugger.symbols;
        let macros = symbols.count_macro_starts(pc);
        let has_breakpoint = |place: &SourcePlace| {
            let location = place.file.location.as_deref();
            let breakpoints = location
                .and_then(|path| self.breakpoints.get(&resolve_links(path)));
            breakpoints.is_some_and(|all| all.contains(&(pc, place.line)))
        };
        let place = symbols.find_place(pc);
        let mut places = place.into_iter().chain(symbols.list_macro_uses(pc));
        let level = places.position(|place| has_breakpoint(&place));
        level.map_or(0, |level| macros.saturating_sub(level))
    }

    /// Replace the breakpoints in a source file.
    ///
    /// # Arguments
    /// * `path` - The file, as the editor knows it.
    /// * `lines` - The lines.
    ///
    /// # Returns
    /// What has become of each of them.
    fn set_breakpoints(
        &mut self,
        path: &str,
        lines: &[usize],
    ) -> Vec<Breakpoint> {
        let path = resolve_links(Path::new(path));
        self.remove_breakpoints(&path);
        let mut addresses = Vec::new();
        let mut breakpoints = Vec::new();
        for line in lines {
            let found = self.find_code(&path, *line);
            breakpoints.push(match found {
                Ok((line, places)) => {
                    let places = places.into_iter();
                    addresses.extend(places.map(|place| (place, line)));
                    Breakpoint::Set(line)
                }
                Err(reason) => Breakpoint::Unset(reason),
            });
        }
        for (address, _) in &addresses {
            self.debugger.add_breakpoint(*address);
        }
        self.breakpoints.insert(path, addresses);
        breakpoints
    }

    /// Find the code of a line.
    ///
    /// # Arguments
    /// * `path` - The file.
    /// * `line` - The line, counted from 1.
    ///
    /// # Returns
    /// The line that has code, which can be a later one, and its addresses.
    ///
    /// # Errors
    /// Fails if no program that is loaded has code there.
    fn find_code(
        &self,
        path: &Path,
        line: usize,
    ) -> Result<(usize, Vec<u16>), String> {
        let symbols = &self.debugger.symbols;
        let file = symbols
            .get_files()
            .find(|file| {
                let location = file.location.as_deref();
                location.is_some_and(|other| resolve_links(other) == path)
            })
            .ok_or("this file has no code in the program")?;
        let (place, addresses) = symbols
            .find_code(&file.path, line)
            .map_err(|_| "there is no code at or behind this line")?;
        Ok((place.line, addresses))
    }

    /// Remove the breakpoints of a source file.
    ///
    /// # Arguments
    /// * `path` - The file.
    ///
    /// # Details
    /// Those that somebody else has set, or that another file has at the same
    /// address, stay.
    fn remove_breakpoints(&mut self, path: &Path) {
        for (address, _) in self.breakpoints.remove(path).unwrap_or_default() {
            let is_used = self.foreign_breakpoints.contains(&address)
                || self
                    .breakpoints
                    .values()
                    .flatten()
                    .any(|(other, _)| *other == address);
            if !is_used {
                self.debugger.remove_breakpoint(address);
            }
        }
    }
}

/// Find the real place of a file, to compare it with others.
///
/// # Arguments
/// * `path` - A path to the file.
///
/// # Returns
/// The path without links, or the same path if there is no such file.
fn resolve_links(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}
