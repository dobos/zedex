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
                Action::Evaluate { text, frame }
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
    let breakpoints = breakpoints.as_array().map_or(&[][..], Vec::as_slice);
    breakpoints
        .iter()
        .map(|breakpoint| {
            parse_number(&breakpoint["line"])
                .ok_or_else(|| "a breakpoint needs a line".to_string())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Verify the arguments of requests as VS Code sends them.
    #[test]
    fn verify_requests() {
        let parse = |name: &str, arguments: Value| {
            let message = json!({
                "seq": 7, "type": "request", "command": name,
                "arguments": arguments
            });
            let request = Request::from_message(&message).unwrap();
            assert_eq!((request.number, request.name.as_str()), (7, name));
            request.action
        };
        assert_eq!(
            parse("launch", json!({"program": "a.tap", "stopOnEntry": true})),
            Ok(Action::Launch {
                program: Some("a.tap".to_string()),
                is_stopping: true
            })
        );
        let arguments = json!({
            "source": {"path": "/a.asm"},
            "breakpoints": [{"line": 3}, {"line": 9, "column": 2}]
        });
        assert_eq!(
            parse("setBreakpoints", arguments),
            Ok(Action::SetBreakpoints {
                path: "/a.asm".to_string(),
                lines: vec![3, 9]
            })
        );
        assert_eq!(
            parse("stackTrace", json!({"threadId": 1, "levels": 0})),
            Ok(Action::ListFrames {
                start: 0,
                count: None
            })
        );
        assert_eq!(
            parse("disconnect", Value::Null),
            Ok(Action::Disconnect { is_ending: None })
        );
        let text = "a\n\u{1F600} symbols";
        let place = json!({"text": text, "line": 2, "column": 6});
        assert_eq!(
            parse("completions", place),
            Ok(Action::Complete {
                text: "\u{1F600} sy".to_string()
            })
        );
        let command = json!({"expression": "calls", "context": "repl"});
        assert_eq!(
            parse("evaluate", command),
            Ok(Action::RunCommand {
                text: "calls".to_string(),
                frame: None
            })
        );
        let watch =
            json!({"expression": "hl", "context": "watch", "frameId": 2});
        assert_eq!(
            parse("evaluate", watch),
            Ok(Action::Evaluate {
                text: "hl".to_string(),
                frame: Some(2)
            })
        );
        assert!(parse("setVariable", json!({"name": "HL"})).is_err());
        assert!(parse("scopes", json!({"frameId": -1})).is_err());
        assert!(parse("setBreakpoints", json!({})).is_err());
        assert!(parse("unknown", json!({})).is_err());
        let reply = json!({"seq": 1, "type": "response"});
        assert_eq!(Request::from_message(&reply), None);
    }
}
