//! What an editor asks for.

use serde_json::Value;

/// A request is a message from the editor that needs a reply.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    /// Number that the reply has to repeat.
    pub(crate) number: i64,
    /// Name in the protocol, which the reply has to repeat.
    pub(crate) name: String,
    /// What to do, or why the request cannot be understood.
    pub action: Result<Action, String>,
}

/// An action is what the editor wants.
///
/// Lines count from 1. Frames and groups of variables have the numbers that
/// earlier replies have given them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Tell what the debugger can do.
    Initialize {
        /// True if the editor understands `Event::Changed`.
        has_changed_event: bool,
    },
    /// Start a program.
    Launch {
        /// File of the program, or nothing to start the machine as it is.
        program: Option<String>,
        /// True to stop at its first instruction.
        is_stopping: bool,
    },
    /// Debug a machine that is running already.
    Attach {
        /// True to leave the machine paused.
        is_stopping: bool,
    },
    /// Replace all breakpoints in one source file.
    SetBreakpoints {
        /// The file.
        path: String,
        /// Lines with a breakpoint.
        lines: Vec<usize>,
    },
    /// Replace all breakpoints that the user has typed. The protocol calls
    /// them function breakpoints, but the text can be any place.
    SetTypedBreakpoints {
        /// The texts.
        texts: Vec<String>,
    },
    /// Begin to run, because all breakpoints are set.
    FinishConfiguration,
    /// List the threads.
    ListThreads,
    /// List the routines that have not returned.
    ListFrames {
        /// First frame that is wanted, from 0.
        start: usize,
        /// Number of frames, or nothing for all.
        count: Option<usize>,
    },
    /// List the groups of variables of a frame.
    ListScopes {
        /// The frame.
        frame: usize,
    },
    /// List the variables of a group.
    ListVariables {
        /// The group.
        group: usize,
        /// First element of an array that is wanted, from 0.
        start: usize,
        /// Number of elements, or nothing for all.
        count: Option<usize>,
    },
    /// Change a variable.
    SetVariable {
        /// The group to which it belongs.
        group: usize,
        /// Its name.
        name: String,
        /// The new value as the user has entered it.
        value: String,
    },
    /// Carry out a command that the user has entered in the console.
    RunCommand {
        /// The command.
        text: String,
        /// The frame that the user has selected, if there is one.
        frame: Option<usize>,
    },
    /// Get the value of an expression, for example to watch it.
    Evaluate {
        /// The expression.
        text: String,
        /// The frame that the user has selected, if there is one.
        frame: Option<usize>,
        /// True if it stands under the mouse. The user has not asked for it
        /// then, so it is better to show nothing than something misleading.
        is_hovered: bool,
    },
    /// List what can stand at the end of an unfinished command.
    Complete {
        /// The command up to the place where the user types.
        text: String,
    },
    /// Run.
    Continue,
    /// Go to the next line, over calls.
    StepOver,
    /// Go to the next line, also in calls.
    StepIn,
    /// Run until the routine returns.
    StepOut,
    /// Stop the running machine.
    Pause,
    /// End the connection.
    Disconnect {
        /// True to end the emulator, false to let it run on. Nothing if the
        /// editor leaves it to the debugger.
        is_ending: Option<bool>,
    },
}

impl Request {
    /// Read a message.
    ///
    /// # Arguments
    /// * `message` - The message.
    ///
    /// # Returns
    /// The request, or nothing if the message is something else.
    pub(crate) fn from_message(message: &Value) -> Option<Self> {
        if message["type"] != "request" {
            return None;
        }
        let name = message["command"].as_str()?.to_string();
        Some(Self {
            number: message["seq"].as_i64()?,
            action: parse_action(&name, &message["arguments"]),
            name,
        })
    }
}

/// Find out what to do.
///
/// # Arguments
/// * `name` - Name of the request.
/// * `arguments` - Its arguments; null if there are none.
///
/// # Returns
/// The action.
///
/// # Errors
/// Fails if the request is unknown or lacks something.
fn parse_action(name: &str, arguments: &Value) -> Result<Action, String> {
    let is_stopping = arguments["stopOnEntry"].as_bool().unwrap_or(false);
    Ok(match name {
        "initialize" => Action::Initialize {
            has_changed_event: arguments["supportsInvalidatedEvent"]
                .as_bool()
                .unwrap_or(false),
        },
        "launch" => Action::Launch {
            program: arguments["program"].as_str().map(String::from),
            is_stopping,
        },
        "attach" => Action::Attach { is_stopping },
        "setBreakpoints" => Action::SetBreakpoints {
            path: arguments["source"]["path"]
                .as_str()
                .ok_or("setBreakpoints needs a file")?
                .to_string(),
            lines: list_lines(&arguments["breakpoints"])?,
        },
        "setFunctionBreakpoints" => Action::SetTypedBreakpoints {
            texts: list_breakpoints(&arguments["breakpoints"])
                .iter()
                .map(|breakpoint| read_text(breakpoint, "name"))
                .collect::<Result<_, _>>()?,
        },
        "configurationDone" => Action::FinishConfiguration,
        "threads" => Action::ListThreads,
        "stackTrace" => Action::ListFrames {
            start: parse_number(&arguments["startFrame"]).unwrap_or(0),
            // 0 also means all.
            count: parse_number(&arguments["levels"]).filter(|n| *n > 0),
        },
        "scopes" => Action::ListScopes {
            frame: parse_number(&arguments["frameId"])
                .ok_or("scopes needs a frame")?,
        },
        "variables" => Action::ListVariables {
            group: parse_number(&arguments["variablesReference"])
                .ok_or("variables needs a reference")?,
            start: parse_number(&arguments["start"]).unwrap_or(0),
            // 0 also means all.
            count: parse_number(&arguments["count"]).filter(|n| *n > 0),
        },
        "setVariable" => Action::SetVariable {
            group: parse_number(&arguments["variablesReference"])
                .ok_or("setVariable needs a reference")?,
            name: read_text(arguments, "name")?,
            value: read_text(arguments, "value")?,
        },
        "evaluate" => {
            let text = read_text(arguments, "expression")?;
            let frame = parse_number(&arguments["frameId"]);
            if arguments["context"] == "repl" {
                Action::RunCommand { text, frame }
            } else {
                Action::Evaluate {
                    text,
                    frame,
                    is_hovered: arguments["context"] == "hover",
                }
            }
        }
        "completions" => Action::Complete {
            text: take_line_start(
                &read_text(arguments, "text")?,
                parse_number(&arguments["line"]).unwrap_or(1),
                parse_number(&arguments["column"])
                    .ok_or("completions needs a column")?,
            ),
        },
        "continue" => Action::Continue,
        "next" => Action::StepOver,
        "stepIn" => Action::StepIn,
        "stepOut" => Action::StepOut,
        "pause" => Action::Pause,
        "disconnect" => Action::Disconnect {
            is_ending: arguments["terminateDebuggee"].as_bool(),
        },
        _ => return Err(format!("the emulator does not support {name} yet")),
    })
}

/// Read a text that must be there.
///
/// # Arguments
/// * `arguments` - Arguments of a request.
/// * `name` - Name of the text.
///
/// # Returns
/// The text.
///
/// # Errors
/// Fails if it is missing.
fn read_text(arguments: &Value, name: &str) -> Result<String, String> {
    let text = arguments[name].as_str().map(String::from);
    text.ok_or_else(|| format!("{name} is missing"))
}

/// Cut a text at the place where the user types.
///
/// # Arguments
/// * `text` - The text, which can have several lines.
/// * `line` - The line, from 1.
/// * `column` - The column, from 1, in units of UTF-16.
///
/// # Returns
/// The part of this line in front of the place.
fn take_line_start(text: &str, line: usize, column: usize) -> String {
    let line = text.split('\n').nth(line.saturating_sub(1));
    let mut size = 0;
    line.unwrap_or_default()
        .chars()
        .take_while(|character| {
            size += character.len_utf16();
            size < column
        })
        .collect()
}

/// Read a number that cannot be negative.
///
/// # Arguments
/// * `value` - The value.
///
/// # Returns
/// The number, or nothing if it is something else.
fn parse_number(value: &Value) -> Option<usize> {
    value
        .as_u64()
        .and_then(|number| usize::try_from(number).ok())
}

/// List breakpoints.
///
/// # Arguments
/// * `breakpoints` - The list; null if there are none.
///
/// # Returns
/// Their descriptions.
fn list_breakpoints(breakpoints: &Value) -> &[Value] {
    breakpoints.as_array().map_or(&[], Vec::as_slice)
}

/// Read the lines of breakpoints.
///
/// # Arguments
/// * `breakpoints` - The list; null if there are none.
///
/// # Returns
/// The lines.
///
/// # Errors
/// Fails if one has no line.
fn list_lines(breakpoints: &Value) -> Result<Vec<usize>, String> {
    list_breakpoints(breakpoints)
        .iter()
        .map(|breakpoint| {
            parse_number(&breakpoint["line"])
                .ok_or_else(|| "a breakpoint needs a line".to_string())
        })
        .collect()
}

#[cfg(test)]
#[path = "../../../tests/unit/vscode/debug/test_requests.rs"]
mod tests;
