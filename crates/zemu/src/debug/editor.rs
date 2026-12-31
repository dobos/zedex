//! A conversation between an editor and the debugger.
//!
//! While the machine runs, each request interrupts it for a moment. The run
//! then goes on where it was, unless the request has ended it.

mod evaluation;
mod views;

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use zedex::vscode::debug::{
    Action, Breakpoint, Event, ProtocolLink, Reply, StopCause,
};

use super::console::SharedLink;
use super::console::session::{Ending, describe_consequence};
use crate::debug::symbols::{LineCode, MacroCode, SourcePlace};
use crate::debug::{
    Debugger, Goal, LineMode, Place, RunTime, StopReason, Tool,
};
use crate::device::drive::{DriveAction, Request};
use crate::host::display::LiveDisplay;
use crate::host::files::FileAccess;
use crate::target::PROCESSOR_NAME;
use views::{Views, resolve_path};

/// A run is what the machine does until it stops.
#[derive(Clone, Debug)]
enum Run {
    /// It runs until a breakpoint.
    Endless,
    /// It goes to the first statement of the program.
    Enter,
    /// It goes to the next line, also in calls.
    StepIn,
    /// It goes to the next line, over calls.
    StepOver {
        /// Number of calls when the step began.
        depth: usize,
        /// Code of the line where it began.
        line: Option<LineCode>,
        /// Code of the macro that is passed over, if there is one.
        macro_code: Option<MacroCode>,
    },
    /// It returns from a routine.
    StepOut {
        /// Number of calls when the step began.
        depth: usize,
    },
}

/// A file breakpoint is a line at which the user wants to stop.
#[derive(Clone, Debug)]
struct FileBreakpoint {
    /// The line that the user has chosen.
    wanted_line: usize,
    /// What has become of it, for the editor.
    state: Breakpoint,
    /// Places of its code.
    places: Vec<Place>,
}

/// An adapter carries out the requests of an editor until it leaves.
///
/// What the user types is carried out in `evaluation.rs`.
pub struct Adapter<'a> {
    debugger: &'a mut Debugger,
    tools: &'a mut [Box<dyn Tool>],
    display: Option<&'a LiveDisplay>,
    files: &'a FileAccess,
    link: SharedLink,
    /// What the machine is doing, or nothing if it stands.
    run: Option<Run>,
    /// What the editor has seen since the machine stopped.
    views: Option<Views>,
    /// Time of the machine when it began to run.
    start_time: RunTime,
    /// What the program needs, until the user was told.
    request: Option<Request>,
    /// True if the editor can be told that something has changed.
    has_changed_event: bool,
    /// True if the editor has started the emulator for itself.
    is_launched: bool,
    /// True to stay paused at the beginning.
    is_stopping: bool,
    /// Number of macros that begin at the next instruction and that the user
    /// has entered, from the outermost one.
    entered_macros: usize,
    /// The breakpoints in each source file.
    breakpoints: BTreeMap<PathBuf, Vec<FileBreakpoint>>,
    /// Number of the last breakpoint.
    breakpoint_number: usize,
    /// Breakpoints that somebody else has set.
    foreign_breakpoints: BTreeSet<Place>,
    ending: Option<Ending>,
}

impl<'a> Adapter<'a> {
    /// Create an adapter.
    ///
    /// # Arguments
    /// * `debugger` - The debugger.
    /// * `tools` - Commands that the machine adds.
    /// * `display` - Live display of the machine, if there is one.
    /// * `files` - Access to the files of the user.
    /// * `link` - The connection to the editor.
    ///
    /// # Returns
    /// The adapter.
    pub fn new(
        debugger: &'a mut Debugger,
        tools: &'a mut [Box<dyn Tool>],
        display: Option<&'a LiveDisplay>,
        files: &'a FileAccess,
        link: ProtocolLink,
    ) -> Self {
        Self {
            foreign_breakpoints: list_breakpoints(debugger),
            start_time: debugger.get_run_time(),
            debugger,
            tools,
            display,
            files,
            link: Rc::new(RefCell::new(link)),
            request: None,
            has_changed_event: false,
            run: None,
            views: None,
            is_launched: false,
            is_stopping: false,
            entered_macros: 0,
            breakpoints: BTreeMap::new(),
            breakpoint_number: 0,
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
            let request = self.link.borrow_mut().take_request();
            let Some(request) = request else {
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
            self.link.borrow_mut().send_reply(&request, &reply);
            if let Some(event) = event {
                self.send_event(&event);
            }
            self.announce_request();
        };
        for path in self.breakpoints.keys().cloned().collect::<Vec<_>>() {
            self.remove_breakpoints(&path);
        }
        ending
    }

    /// Run the machine until it stops or a request arrives.
    fn go_on(&mut self) {
        self.views = None;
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
            let mut event = self.describe_stop(reason);
            if let (Run::Enter, Event::Stopped { cause, .. }) =
                (&run, &mut event)
                && *cause == StopCause::Step
            {
                *cause = StopCause::Entry;
            }
            self.send_event(&event);
            self.announce_request();
        }
        // The caller waits for the next request now.
    }

    /// Tell the editor something.
    ///
    /// # Arguments
    /// * `event` - What has happened.
    fn send_event(&self, event: &Event) {
        self.link.borrow_mut().send_event(event);
    }

    /// Tell the user what the program needs, if this is new.
    fn announce_request(&mut self) {
        let Some(request) = self.request.take() else {
            return;
        };
        let text = request.describe();
        let suggestion = self
            .tools
            .iter()
            .find_map(|tool| tool.suggest_command(&request));
        let hint = match &suggestion {
            Some(suggestion) => {
                format!("a command for this: {}\n", suggestion.build_line())
            }
            None => String::new(),
        };
        let consequence = describe_consequence(&request);
        self.send_event(&Event::Output(format!(
            "{text}\n{consequence}\n{hint}"
        )));
        if let Some(suggestion) = suggestion {
            let file = suggestion.file.map(|file| {
                resolve_path(Path::new(&file)).display().to_string()
            });
            self.send_event(&Event::MediumWanted {
                text,
                // The editor asks before it replaces a file.
                command: suggestion.replacing_command,
                file,
                ending: suggestion.ending,
                is_saving: request.action == DriveAction::Save,
            });
        }
    }

    /// Stop the running machine.
    ///
    /// # Returns
    /// The event for the editor, or nothing if the machine stands already.
    fn leave_run(&mut self) -> Option<Event> {
        self.run
            .take()
            .map(|_| self.describe_stop(StopReason::Pause))
    }

    /// Run the machine a part of the way.
    ///
    /// # Arguments
    /// * `run` - Where to go. The machine may be on its way already.
    ///
    /// # Returns
    /// Why the machine stopped; `Pause` if a request has arrived.
    fn advance(&mut self, run: &Run) -> StopReason {
        let link = &self.link;
        let is_pausing = &mut || link.borrow_mut().has_work();
        let debugger = &mut *self.debugger;
        match run {
            Run::Endless => debugger.run(Goal::Endless, is_pausing),
            Run::Enter | Run::StepIn => debugger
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
                let is_passed = |debugger: &Debugger| {
                    let location = debugger.locate(debugger.get_pc());
                    let code = macro_code.as_ref();
                    code.is_some_and(|code| {
                        debugger.symbols.is_in_macro(location, code)
                    })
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
                    let location = debugger.locate(pc);
                    let code = debugger.symbols.find_line_code(location);
                    let is_new_line = code.as_ref().is_some_and(|code| {
                        let line = line.as_ref();
                        line.is_none_or(|line| line.is_left_for(code, pc))
                    });
                    let is_done =
                        !has_sources || is_new_line && !is_passed(debugger);
                    if reason != StopReason::Goal || is_done {
                        return reason;
                    }
                }
                loop {
                    let reason = debugger
                        .step_line(mode, is_pausing)
                        .unwrap_or_else(|| debugger.step_over(is_pausing));
                    // This matters only after an interruption in a macro.
                    let is_inside = is_passed(debugger);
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
            Action::Initialize { has_changed_event } => {
                self.has_changed_event = has_changed_event;
                Reply::Capabilities
            }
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
            // The processor is the only thread.
            Action::ListThreads => Reply::Thread(PROCESSOR_NAME.to_string()),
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
                self.get_views();
                let debugger = &*self.debugger;
                let views = self.views.as_mut();
                let scopes =
                    views.and_then(|views| views.list_scopes(debugger, frame));
                Reply::Scopes(scopes.ok_or("this frame has gone")?)
            }
            Action::ListVariables {
                group,
                start,
                count,
            } => {
                let end = count.map_or(usize::MAX, |n| start.saturating_add(n));
                self.get_views();
                let debugger = &*self.debugger;
                let views = self.views.as_mut();
                let variables = views.and_then(|views| {
                    views.list_variables(debugger, group, start..end)
                });
                Reply::Variables(variables.ok_or("these values have gone")?)
            }
            Action::SetVariable { group, name, value } => {
                return self.set_variable(group, &name, &value);
            }
            Action::RunCommand { text, frame } => {
                return self.run_command(&text, frame);
            }
            Action::Evaluate {
                text,
                frame,
                is_hovered,
            } => Reply::Value(self.read_value(&text, frame, is_hovered)?),
            Action::Complete { text } => Reply::Endings(self.complete(&text)),
            Action::Continue => self.start_run(Run::Endless)?,
            Action::StepIn => {
                let pc = self.debugger.locate(self.debugger.get_pc());
                let macros = self.debugger.symbols.count_macro_starts(pc);
                if self.run.is_none() && self.entered_macros < macros {
                    // Nothing runs: the user only looks into the macro.
                    self.entered_macros += 1;
                    self.views = None;
                    self.start_time = self.debugger.get_run_time();
                    let cause = StopCause::Step;
                    let event = Event::Stopped { cause, text: None };
                    return Ok((Reply::Done, Some(event)));
                }
                self.start_run(Run::StepIn)?
            }
            Action::StepOver => {
                let pc = self.debugger.locate(self.debugger.get_pc());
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
                return Ok((Reply::Done, self.leave_run()));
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
            let time = self.debugger.get_run_time();
            let time = time.subtract(self.start_time);
            Views::new(self.debugger, self.entered_macros, time)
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
            let link = &self.link;
            let is_pausing = &mut || link.borrow_mut().is_stopping();
            let text = tool
                .start_program(self.debugger, path, is_pausing)
                .map_err(|error| error.to_string())?;
            if let Some(text) = text {
                self.send_event(&Event::Output(text));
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
        let pc = self.debugger.locate(self.debugger.get_pc());
        self.start_time = self.debugger.get_run_time();
        // An earlier user may have seen the request, but this one has not.
        self.debugger.take_new_request();
        self.request = self.debugger.get_machine().get_request().cloned();
        let cause = if let Some(request) = &self.request {
            return Some(Event::Stopped {
                cause: StopCause::Pause,
                text: Some(request.describe()),
            });
        } else if self.is_stopping {
            // The variables of a compiled program are known from its first
            // statement on.
            let symbols = &self.debugger.symbols;
            let has_breakpoint = self.debugger.is_at_breakpoint();
            if self.is_launched
                && !has_breakpoint
                && symbols.is_compiled(pc)
                && symbols.has_other_line(pc)
            {
                self.run = Some(Run::Enter);
                return None;
            }
            StopCause::Entry
        } else if self.debugger.is_at_breakpoint() {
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
        self.start_time = self.debugger.get_run_time();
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
        self.request = self.debugger.take_new_request();
        Event::Stopped {
            cause,
            text: self.request.as_ref().map(Request::describe),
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
        let address = self.debugger.get_pc();
        let pc = self.debugger.locate(address);
        let map = self.debugger.get_machine().get_memory_map();
        let symbols = &self.debugger.symbols;
        let macros = symbols.count_macro_starts(pc);
        let has_breakpoint = |place: &SourcePlace| {
            let location = place.file.location.as_deref();
            let breakpoints = location
                .and_then(|path| self.breakpoints.get(&resolve_links(path)));
            breakpoints.into_iter().flatten().any(|breakpoint| {
                let mut places = breakpoint.places.iter();
                places.any(|place| place.is_reached(map, address))
                    && breakpoint.state.line == Ok(place.line)
            })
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
        let mut breakpoints = Vec::new();
        for line in lines {
            self.breakpoint_number += 1;
            let number = self.breakpoint_number;
            breakpoints.push(self.place_breakpoint(&path, *line, number));
        }
        let states = breakpoints
            .iter()
            .map(|breakpoint| breakpoint.state.clone());
        let states = states.collect();
        self.breakpoints.insert(path, breakpoints);
        states
    }

    /// Set a breakpoint at a line, if it has code.
    ///
    /// # Arguments
    /// * `path` - The file.
    /// * `line` - The line.
    /// * `number` - Number of the breakpoint.
    ///
    /// # Returns
    /// The breakpoint.
    fn place_breakpoint(
        &mut self,
        path: &Path,
        line: usize,
        number: usize,
    ) -> FileBreakpoint {
        let (state, places) = match self.find_code(path, line) {
            Ok((line, places)) => (Ok(line), places),
            Err(reason) => (Err(reason), Vec::new()),
        };
        for place in &places {
            // One of the user can be there already, with a condition.
            if !self.debugger.get_breakpoints().contains_key(place) {
                self.debugger.add_breakpoint(*place);
            }
        }
        FileBreakpoint {
            wanted_line: line,
            state: Breakpoint {
                number,
                line: state,
            },
            places,
        }
    }

    /// Bring the breakpoints up to date after a command.
    ///
    /// # Arguments
    /// * `old` - Places of all breakpoints before the command.
    ///
    /// # Details
    /// The command may have changed breakpoints itself; they belong to
    /// nobody else then. It may also have loaded another program, in which
    /// the lines are at other addresses.
    fn update_breakpoints(&mut self, old: &BTreeSet<Place>) {
        let new = list_breakpoints(self.debugger);
        self.foreign_breakpoints.extend(new.difference(old));
        for place in old.difference(&new) {
            self.foreign_breakpoints.remove(place);
        }
        for path in self.breakpoints.keys().cloned().collect::<Vec<_>>() {
            let breakpoints = &self.breakpoints[&path];
            let is_moved = breakpoints.iter().any(|breakpoint| {
                let found = self.find_code(&path, breakpoint.wanted_line);
                found.map_or_else(
                    |_| !breakpoint.places.is_empty(),
                    |(_, places)| places != breakpoint.places,
                )
            });
            if !is_moved {
                continue;
            }
            let breakpoints = breakpoints.clone();
            self.remove_breakpoints(&path);
            let mut moved = Vec::new();
            for breakpoint in breakpoints {
                let number = breakpoint.state.number;
                let line = breakpoint.wanted_line;
                let placed = self.place_breakpoint(&path, line, number);
                if placed.state != breakpoint.state {
                    let state = placed.state.clone();
                    self.send_event(&Event::BreakpointChanged(state));
                }
                moved.push(placed);
            }
            self.breakpoints.insert(path, moved);
        }
    }

    /// Find the code of a line.
    ///
    /// # Arguments
    /// * `path` - The file.
    /// * `line` - The line, counted from 1.
    ///
    /// # Returns
    /// The line that has code, which can be a later one, and its places.
    ///
    /// # Errors
    /// Fails if no program that is loaded has code there.
    fn find_code(
        &self,
        path: &Path,
        line: usize,
    ) -> Result<(usize, Vec<Place>), String> {
        let symbols = &self.debugger.symbols;
        let file = symbols
            .get_files()
            .find(|file| {
                let location = file.location.as_deref();
                location.is_some_and(|other| resolve_links(other) == path)
            })
            .ok_or("this file has no code in the program")?;
        let (place, locations) = symbols
            .find_code(&file.path, line)
            .map_err(|_| "there is no code at or behind this line")?;
        let places = locations.into_iter().map(Place::from);
        Ok((place.line, places.collect()))
    }

    /// Remove the breakpoints of a source file.
    ///
    /// # Arguments
    /// * `path` - The file.
    ///
    /// # Details
    /// Those that somebody else has set, or that another file has at the same
    /// place, stay.
    fn remove_breakpoints(&mut self, path: &Path) {
        let removed = self.breakpoints.remove(path).unwrap_or_default();
        let others: BTreeSet<Place> = self
            .breakpoints
            .values()
            .flatten()
            .flat_map(|breakpoint| breakpoint.places.iter().copied())
            .chain(self.foreign_breakpoints.iter().copied())
            .collect();
        for breakpoint in removed {
            for place in breakpoint.places {
                if !others.contains(&place) {
                    self.debugger.remove_breakpoint(place);
                }
            }
        }
    }
}

/// List the places of all breakpoints.
///
/// # Arguments
/// * `debugger` - The debugger.
///
/// # Returns
/// The places.
fn list_breakpoints(debugger: &Debugger) -> BTreeSet<Place> {
    debugger.get_breakpoints().keys().copied().collect()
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
