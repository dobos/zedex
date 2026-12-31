//! What the debugger tells an editor.

use std::path::PathBuf;

use serde_json::{Value, json};

/// Number of the only thread: a machine has one CPU.
const THREAD: usize = 1;

/// A reply answers a request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    /// The request was carried out, and there is nothing to tell.
    Done,
    /// What the debugger can do.
    Capabilities,
    /// The breakpoints, in the order in which they were asked for.
    Breakpoints(Vec<Breakpoint>),
    /// The only thread, with its name.
    Thread(String),
    /// Some of the frames, the innermost one first.
    Frames {
        /// The frames that were asked for.
        frames: Vec<SourceFrame>,
        /// Number of all frames.
        total: usize,
    },
    /// Groups of variables.
    Scopes(Vec<Scope>),
    /// Variables.
    Variables(Vec<Variable>),
    /// The new value of a variable.
    Changed(String),
    /// The value of an expression. Its name does not matter.
    Value(Variable),
    /// Endings for a command.
    Endings(Vec<Ending>),
    /// The request was not carried out, for this reason.
    Failed(String),
}

/// A breakpoint tells what has become of one that was asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Breakpoint {
    /// Number for later events.
    pub number: usize,
    /// The line at which it is set, which can be behind the one asked for;
    /// nothing if the user has typed the place instead. Otherwise the reason
    /// why it has no effect.
    pub line: Result<Option<usize>, String>,
}

/// An ending is what can stand at the end of an unfinished command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ending {
    /// The text.
    pub text: String,
    /// The part of the command, at its end, that the text replaces.
    pub replaced: String,
}

/// A source frame is a line at which a routine stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceFrame {
    /// Number for further requests.
    pub number: usize,
    /// What the user sees.
    pub name: String,
    /// File and line, or nothing if there is no source.
    pub place: Option<(PathBuf, usize)>,
}

/// A scope is a group of variables that belongs to a frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scope {
    /// What the user sees.
    pub name: String,
    /// Number of the group for further requests, from 1.
    pub group: usize,
}

/// A variable is a name with a value, such as a register or a variable of a
/// compiled program.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Variable {
    /// The name.
    pub name: String,
    /// Its value as the user sees it.
    pub value: String,
    /// Group with its parts, if it has any.
    pub parts: Option<usize>,
    /// Number of the parts if this is an array. The editor then asks for a
    /// long one in pieces.
    pub elements: Option<usize>,
    /// Its type, if it has one.
    pub kind: Option<String>,
    /// What the user can write to watch it, if that is possible.
    pub expression: Option<String>,
}

/// A stop cause tells the editor why the machine stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StopCause {
    /// The program has not begun.
    Entry,
    /// A step is complete.
    Step,
    /// There is a breakpoint.
    Breakpoint,
    /// The user wanted it, or the program waits for something.
    Pause,
}

/// An event is a message that nobody asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// The names of the program are known: now breakpoints can be set.
    Initialized,
    /// The machine has stopped.
    Stopped {
        /// Why.
        cause: StopCause,
        /// More about it for the user.
        text: Option<String>,
    },
    /// The machine runs, although the editor has not asked for it.
    Continued,
    /// Registers, memory or names have changed while the machine stands.
    Changed,
    /// Something else has become of a breakpoint.
    BreakpointChanged(Breakpoint),
    /// The program needs a medium, such as a tape. This event is no part of
    /// the protocol; the extension for VS Code knows it.
    MediumWanted {
        /// What the program wants.
        text: String,
        /// A command that serves it. The path of a file follows.
        command: String,
        /// The whole path of the file, if one is known.
        file: Option<String>,
        /// Ending of the names of such files, without a dot.
        ending: String,
        /// True if the file is written.
        is_saving: bool,
    },
    /// The debugger leaves.
    Terminated,
    /// Text for the console of the editor.
    Output(String),
}

impl Reply {
    /// Build the message.
    ///
    /// # Arguments
    /// * `number` - Number of the request.
    /// * `name` - Name of the request.
    ///
    /// # Returns
    /// The message, still without a number of its own.
    pub(crate) fn build_message(&self, number: i64, name: &str) -> Value {
        let mut message = json!({
            "type": "response",
            "request_seq": number,
            "command": name,
            "success": !matches!(self, Self::Failed(_)),
        });
        if let Self::Failed(reason) = self {
            // For these, the editor shows the reason where the user types.
            let is_shown = ["evaluate", "completions"].contains(&name);
            message["message"] = json!(reason);
            message["body"] = json!({
                "error": {
                    "id": 1,
                    // Braces would be taken for variables.
                    "format": reason.replace(['{', '}'], "|"),
                    "showUser": !is_shown,
                }
            });
        } else {
            message["body"] = self.build_body();
        }
        message
    }

    /// Build the part of the message that depends on the request.
    ///
    /// # Returns
    /// A JSON object.
    fn build_body(&self) -> Value {
        match self {
            Self::Done | Self::Failed(_) => json!({}),
            Self::Capabilities => json!({
                "supportsConfigurationDoneRequest": true,
                "supportsFunctionBreakpoints": true,
                "supportTerminateDebuggee": true,
                "supportsSetVariable": true,
                "supportsEvaluateForHovers": true,
                "supportsCompletionsRequest": true,
                "completionTriggerCharacters": [" ", ".", "$"],
            }),
            Self::Breakpoints(breakpoints) => {
                let breakpoints: Vec<Value> =
                    breakpoints.iter().map(Breakpoint::build_body).collect();
                json!({"breakpoints": breakpoints})
            }
            Self::Thread(name) => {
                json!({"threads": [{"id": THREAD, "name": name}]})
            }
            Self::Frames { frames, total } => {
                let frames: Vec<Value> =
                    frames.iter().map(SourceFrame::build_body).collect();
                json!({"stackFrames": frames, "totalFrames": total})
            }
            Self::Scopes(scopes) => {
                let scopes: Vec<Value> = scopes
                    .iter()
                    .map(|scope| {
                        json!({
                            "name": scope.name,
                            "variablesReference": scope.group,
                            "expensive": false,
                        })
                    })
                    .collect();
                json!({"scopes": scopes})
            }
            Self::Variables(variables) => {
                let variables: Vec<Value> = variables
                    .iter()
                    .map(|variable| variable.build_body("value"))
                    .collect();
                json!({"variables": variables})
            }
            Self::Changed(value) => json!({"value": value}),
            Self::Value(value) => value.build_body("result"),
            Self::Endings(endings) => {
                let targets: Vec<Value> =
                    endings.iter().map(Ending::build_body).collect();
                json!({"targets": targets})
            }
        }
    }
}

impl Variable {
    /// Build the description of a variable.
    ///
    /// # Arguments
    /// * `value_name` - What the protocol calls the value here.
    ///
    /// # Returns
    /// A JSON object.
    fn build_body(&self, value_name: &str) -> Value {
        let mut body = json!({
            value_name: self.value,
            "variablesReference": self.parts.unwrap_or(0),
        });
        if !self.name.is_empty() {
            body["name"] = json!(self.name);
        }
        if let Some(elements) = self.elements {
            body["indexedVariables"] = json!(elements);
        }
        if let Some(kind) = &self.kind {
            body["type"] = json!(kind);
        }
        if let Some(expression) = &self.expression {
            body["evaluateName"] = json!(expression);
        }
        body
    }
}

impl Breakpoint {
    /// Build the description of a breakpoint.
    ///
    /// # Returns
    /// A JSON object.
    fn build_body(&self) -> Value {
        match &self.line {
            Ok(Some(line)) => {
                json!({"id": self.number, "verified": true, "line": line})
            }
            Ok(None) => json!({"id": self.number, "verified": true}),
            Err(reason) => json!({
                "id": self.number, "verified": false, "message": reason
            }),
        }
    }
}

impl Ending {
    /// Build the description of an ending.
    ///
    /// # Returns
    /// A JSON object.
    ///
    /// # Details
    /// There is no `start`, because editors count it in different ways.
    /// The end of the replaced part is where the user types.
    fn build_body(&self) -> Value {
        json!({
            "label": self.text,
            "length": self.replaced.encode_utf16().count(),
        })
    }
}

impl SourceFrame {
    /// Build the description of a frame.
    ///
    /// # Returns
    /// A JSON object.
    fn build_body(&self) -> Value {
        let mut body = json!({
            "id": self.number,
            "name": self.name,
            "line": 0,
            "column": 0,
        });
        match &self.place {
            Some((path, line)) => {
                let name = path.file_name().unwrap_or_default();
                body["line"] = json!(line);
                body["column"] = json!(1);
                body["source"] = json!({
                    "name": name.to_string_lossy(),
                    "path": path.to_string_lossy(),
                });
            }
            None => body["presentationHint"] = json!("subtle"),
        }
        body
    }
}

impl Event {
    /// Build the message.
    ///
    /// # Returns
    /// The message, still without a number of its own.
    pub(crate) fn build_message(&self) -> Value {
        let (name, body) = match self {
            Self::Initialized => ("initialized", json!({})),
            Self::Stopped { cause, text } => {
                let cause = match cause {
                    StopCause::Entry => "entry",
                    StopCause::Step => "step",
                    StopCause::Breakpoint => "breakpoint",
                    StopCause::Pause => "pause",
                };
                let mut body = json!({
                    "reason": cause,
                    "threadId": THREAD,
                    "allThreadsStopped": true,
                });
                if let Some(text) = text {
                    body["description"] = json!(text);
                    body["text"] = json!(text);
                }
                ("stopped", body)
            }
            Self::Continued => (
                "continued",
                json!({"threadId": THREAD, "allThreadsContinued": true}),
            ),
            Self::Changed => ("invalidated", json!({"areas": ["all"]})),
            Self::BreakpointChanged(breakpoint) => (
                "breakpoint",
                json!({
                    "reason": "changed",
                    "breakpoint": breakpoint.build_body(),
                }),
            ),
            Self::MediumWanted {
                text,
                command,
                file,
                ending,
                is_saving,
            } => (
                "zedex.mediumWanted",
                json!({
                    "text": text, "command": command, "file": file,
                    "ending": ending, "isSaving": is_saving,
                }),
            ),
            Self::Terminated => ("terminated", json!({})),
            Self::Output(text) => {
                ("output", json!({"category": "stdout", "output": text}))
            }
        };
        json!({"type": "event", "event": name, "body": body})
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/vscode/debug/test_responses.rs"]
mod tests;
