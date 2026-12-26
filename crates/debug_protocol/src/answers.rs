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
    /// The value of an expression, or an empty text after a command.
    Value(String),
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
    /// The line at which it is set, which can be behind the one asked for.
    /// Otherwise the reason why it has no effect.
    pub line: Result<usize, String>,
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

/// A variable is a name with a value, here usually a register.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Variable {
    /// The name.
    pub name: String,
    /// Its value as the user sees it.
    pub value: String,
    /// Group with its parts, if it has any.
    pub parts: Option<usize>,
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
                "supportTerminateDebuggee": true,
                "supportsSetVariable": true,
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
                    .map(|variable| {
                        json!({
                            "name": variable.name,
                            "value": variable.value,
                            "variablesReference": variable.parts.unwrap_or(0),
                        })
                    })
                    .collect();
                json!({"variables": variables})
            }
            Self::Changed(value) => json!({"value": value}),
            Self::Value(value) => {
                json!({"result": value, "variablesReference": 0})
            }
            Self::Endings(endings) => {
                let targets: Vec<Value> =
                    endings.iter().map(Ending::build_body).collect();
                json!({"targets": targets})
            }
        }
    }
}

impl Breakpoint {
    /// Build the description of a breakpoint.
    ///
    /// # Returns
    /// A JSON object.
    fn build_body(&self) -> Value {
        match &self.line {
            Ok(line) => {
                json!({"id": self.number, "verified": true, "line": line})
            }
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
mod tests {
    use super::*;

    /// Verify the messages that VS Code depends on.
    #[test]
    fn verify_answers() {
        let message = Reply::Done.build_message(5, "next");
        assert_eq!(message["request_seq"], 5);
        assert_eq!(message["command"], "next");
        assert_eq!(message["success"], true);

        let message = Reply::Failed("no {x}".into()).build_message(6, "a");
        assert_eq!(message["success"], false);
        assert_eq!(message["message"], "no {x}");
        assert_eq!(message["body"]["error"]["format"], "no |x|");

        assert_eq!(message["body"]["error"]["showUser"], true);
        let message = Reply::Failed("x".into()).build_message(6, "evaluate");
        assert_eq!(message["body"]["error"]["showUser"], false);

        let frame = |place| SourceFrame {
            number: 3,
            name: "main".to_string(),
            place,
        };
        let reply = Reply::Frames {
            frames: vec![frame(Some(("/a/b.asm".into(), 9))), frame(None)],
            total: 12,
        };
        let message = reply.build_message(1, "stackTrace");
        let frames = &message["body"]["stackFrames"];
        assert_eq!(message["body"]["totalFrames"], 12);
        assert_eq!(frames[0]["source"]["name"], "b.asm");
        assert_eq!(frames[0]["source"]["path"], "/a/b.asm");
        assert_eq!(frames[0]["line"], 9);
        assert_eq!(frames[1]["presentationHint"], "subtle");
        assert!(frames[1].get("source").is_none());

        let event = Event::Stopped {
            cause: StopCause::Breakpoint,
            text: None,
        };
        let message = event.build_message();
        assert_eq!(message["event"], "stopped");
        assert_eq!(message["body"]["reason"], "breakpoint");
        assert_eq!(message["body"]["threadId"], 1);
    }
}
