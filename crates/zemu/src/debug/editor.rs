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
use crate::debug::text::parse_breakpoint;
use crate::debug::{
    Condition, Debugger, Goal, LineMode, Place, RunTime, StopReason, Tool,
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
    StepIn {
        /// Code of the line where it began.
        line: Option<LineCode>,
    },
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

/// A breakpoint list is what the editor replaces as a whole.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum BreakpointList {
    /// The breakpoints at the lines of a source file.
    File(PathBuf),
    /// Those that the user has typed.
    Typed,
}

/// A wanted place is where the user wants to stop.
#[derive(Clone, Debug)]
enum WantedPlace {
    /// A line in a source file.
    Line(PathBuf, usize),
    /// A text as after the command `break`.
    Text(String),
}

/// Found code is what a wanted place means in the program that is loaded.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct FoundCode {
    /// The line that has code, which can be a later one. Nothing for a text.
    line: Option<usize>,
    /// Places of the code.
    places: Vec<Place>,
    /// What has to be true to stop there.
    condition: Option<Condition>,
}

/// An editor breakpoint is one that the editor knows.
#[derive(Clone, Debug)]
struct EditorBreakpoint {
    /// Where the user wants to stop.
    wanted: WantedPlace,
    /// What has become of it, for the editor.
    state: Breakpoint,
    /// Its code. Without a place if it has no effect.
    code: FoundCode,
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
    /// All breakpoints of the editor.
    breakpoints: BTreeMap<BreakpointList, Vec<EditorBreakpoint>>,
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
        for list in self.breakpoints.keys().cloned().collect::<Vec<_>>() {
            self.remove_breakpoints(&list);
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
            if let (Run::StepIn { line: Some(line) }, StopReason::Goal) =
                (&run, reason)
            {
                let pc = self.debugger.locate(self.debugger.get_pc());
                let symbols = &self.debugger.symbols;
                self.entered_macros = symbols.count_entered_macros(pc, line);
            }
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
            Run::Enter | Run::StepIn { .. } => debugger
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
                    debugger.is_passed(
                        debugger.get_pc(),
                        line.as_ref(),
                        macro_code.as_ref(),
                    )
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
                let path = resolve_links(Path::new(&path));
                let build = |line| WantedPlace::Line(path.clone(), line);
                let wanted = lines.into_iter().map(build).collect();
                Reply::Breakpoints(
                    self.set_breakpoints(&BreakpointList::File(path), wanted),
                )
            }
            Action::SetTypedBreakpoints { texts } => {
                let wanted = texts.into_iter().map(WantedPlace::Text);
                Reply::Breakpoints(
                    self.set_breakpoints(
                        &BreakpointList::Typed,
                        wanted.collect(),
                    ),
                )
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
                let line = self.debugger.symbols.find_line_code(pc);
                self.start_run(Run::StepIn { line })?
            }
            Action::StepOver => {
                let pc = self.debugger.locate(self.debugger.get_pc());
                let symbols = &self.debugger.symbols;
                self.start_run(Run::StepOver {
                    depth: self.debugger.get_calls().len(),
                    line: symbols.find_visible_line(pc, self.entered_macros),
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
            let list =
                location.map(|path| BreakpointList::File(resolve_links(path)));
            let breakpoints = list.and_then(|list| self.breakpoints.get(&list));
            breakpoints.into_iter().flatten().any(|breakpoint| {
                let mut places = breakpoint.code.places.iter();
                places.any(|place| place.is_reached(map, address))
                    && breakpoint.code.line == Some(place.line)
            })
        };
        let place = symbols.find_place(pc);
        let mut places = place.into_iter().chain(symbols.list_macro_uses(pc));
        let level = places.position(|place| has_breakpoint(&place));
        level.map_or(0, |level| macros.saturating_sub(level))
    }

    /// Replace the breakpoints of a list.
    ///
    /// # Arguments
    /// * `list` - The list.
    /// * `wanted` - Where the user wants to stop now.
    ///
    /// # Returns
    /// What has become of each of them.
    fn set_breakpoints(
        &mut self,
        list: &BreakpointList,
        wanted: Vec<WantedPlace>,
    ) -> Vec<Breakpoint> {
        self.remove_breakpoints(list);
        let mut states = Vec::new();
        for wanted in wanted {
            self.breakpoint_number += 1;
            let number = self.breakpoint_number;
            states.push(self.place_breakpoint(list, wanted, number));
        }
        states
    }

    /// Add a breakpoint to a list, and set it if its code is known.
    ///
    /// # Arguments
    /// * `list` - The list.
    /// * `wanted` - Where the user wants to stop.
    /// * `number` - Number of the breakpoint.
    ///
    /// # Returns
    /// What has become of it.
    fn place_breakpoint(
        &mut self,
        list: &BreakpointList,
        wanted: WantedPlace,
        number: usize,
    ) -> Breakpoint {
        let found = self.find_code(&wanted);
        let found = found.and_then(|code| match self.has_conflict(&code) {
            false => Ok(code),
            true => Err("another breakpoint at this address has another \
                         condition"
                .to_string()),
        });
        let line = found.as_ref().map(|code| code.line);
        let state = Breakpoint {
            number,
            line: line.map_err(String::clone),
        };
        let code = found.unwrap_or_default();
        let breakpoint = EditorBreakpoint {
            wanted,
            state: state.clone(),
            code: code.clone(),
        };
        let breakpoints = self.breakpoints.entry(list.clone()).or_default();
        breakpoints.push(breakpoint);
        for place in code.places {
            self.refresh_breakpoint(place);
        }
        state
    }

    /// Check whether a place has a breakpoint with another condition.
    ///
    /// # Arguments
    /// * `code` - Code that shall get a breakpoint.
    ///
    /// # Returns
    /// True if there is one. The debugger has only one condition for each
    /// place.
    fn has_conflict(&self, code: &FoundCode) -> bool {
        let is_other = |condition: Option<Condition>| {
            condition.is_some() && condition != code.condition
        };
        code.condition.is_some()
            && code.places.iter().any(|place| {
                let present = self.debugger.get_breakpoints().get(place);
                present.is_some_and(|condition| is_other(*condition))
                    || self.list_conditions(*place).into_iter().any(is_other)
            })
    }

    /// List the conditions that the editor has for a place.
    ///
    /// # Arguments
    /// * `place` - The place.
    ///
    /// # Returns
    /// One entry for each breakpoint of the editor there.
    fn list_conditions(&self, place: Place) -> Vec<Option<Condition>> {
        let breakpoints = self.breakpoints.values().flatten();
        breakpoints
            .filter(|breakpoint| breakpoint.code.places.contains(&place))
            .map(|breakpoint| breakpoint.code.condition)
            .collect()
    }

    /// Give the debugger what the editor wants at a place.
    ///
    /// # Arguments
    /// * `place` - The place. If somebody else has set a breakpoint there,
    ///   it stays as it is.
    ///
    /// # Details
    /// A line and a text can mean the same place. The machine always stops
    /// there if one of them has no condition.
    fn refresh_breakpoint(&mut self, place: Place) {
        if self.foreign_breakpoints.contains(&place) {
            return;
        }
        let conditions = self.list_conditions(place);
        match conditions.first() {
            None => {
                self.debugger.remove_breakpoint(place);
            }
            Some(first) => {
                let is_free = conditions.contains(&None);
                let condition = first.filter(|_| !is_free);
                self.debugger.set_breakpoint(place, condition);
            }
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
        for list in self.breakpoints.keys().cloned().collect::<Vec<_>>() {
            let breakpoints = &self.breakpoints[&list];
            let is_moved = breakpoints.iter().any(|breakpoint| {
                let found = self.find_code(&breakpoint.wanted);
                found.unwrap_or_default() != breakpoint.code
            });
            if !is_moved {
                continue;
            }
            let breakpoints = breakpoints.clone();
            self.remove_breakpoints(&list);
            for breakpoint in breakpoints {
                let EditorBreakpoint { wanted, state, .. } = breakpoint;
                let new = self.place_breakpoint(&list, wanted, state.number);
                if new != state {
                    self.send_event(&Event::BreakpointChanged(new));
                }
            }
        }
    }

    /// Find the code of a wanted place.
    ///
    /// # Arguments
    /// * `wanted` - The place.
    ///
    /// # Returns
    /// The code.
    ///
    /// # Errors
    /// Fails if no program that is loaded has code there, or if the text is
    /// no place.
    fn find_code(&self, wanted: &WantedPlace) -> Result<FoundCode, String> {
        match wanted {
            WantedPlace::Line(path, line) => self.find_line(path, *line),
            WantedPlace::Text(text) => self.find_text(text),
        }
    }

    /// Find the code of a line.
    ///
    /// # Arguments
    /// * `path` - The file.
    /// * `line` - The line, counted from 1.
    ///
    /// # Returns
    /// The code of this line or a later one.
    ///
    /// # Errors
    /// Fails if no program that is loaded has code there.
    fn find_line(&self, path: &Path, line: usize) -> Result<FoundCode, String> {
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
        Ok(FoundCode {
            line: Some(place.line),
            places: locations.into_iter().map(Place::from).collect(),
            condition: None,
        })
    }

    /// Find what the user has typed.
    ///
    /// # Arguments
    /// * `text` - A text as after the command `break`, such as `draw`,
    ///   `3:C123` or `8100 if 3:C000`.
    ///
    /// # Returns
    /// The code.
    ///
    /// # Errors
    /// Fails if the text is no place, or if it names a register: the editor
    /// keeps the text for later, when the register has another value.
    fn find_text(&self, text: &str) -> Result<FoundCode, String> {
        if text.contains('$') {
            let reason = "a register has another value each time; enter break \
                          in the debug console instead";
            return Err(reason.into());
        }
        let words: Vec<&str> = text.split_whitespace().collect();
        let (place, rest) = words.split_first().ok_or("there is no text")?;
        let (places, condition) = parse_breakpoint(self.debugger, place, rest)?;
        Ok(FoundCode {
            line: None,
            places,
            condition,
        })
    }

    /// Remove the breakpoints of a list.
    ///
    /// # Arguments
    /// * `list` - The list.
    ///
    /// # Details
    /// Those that somebody else has set, or that another list has at the same
    /// place, stay.
    fn remove_breakpoints(&mut self, list: &BreakpointList) {
        let removed = self.breakpoints.remove(list).unwrap_or_default();
        for breakpoint in removed {
            for place in breakpoint.code.places {
                self.refresh_breakpoint(place);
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
