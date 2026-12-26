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
    /// The request was not carried out, for this reason.
    Failed(String),
}

/// A breakpoint tells what has become of one that was asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Breakpoint {
    /// It is set at this line, which can be behind the one asked for.
    Set(usize),
    /// It has no effect, for this reason.
    Unset(String),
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
            message["message"] = json!(reason);
            message["body"] = json!({
                "error": {
                    "id": 1,
                    // Braces would be taken for variables.
                    "format": reason.replace(['{', '}'], "|"),
                    "showUser": true,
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
            }),
            Self::Breakpoints(breakpoints) => {
                let breakpoints: Vec<Value> = breakpoints
                    .iter()
                    .map(|breakpoint| match breakpoint {
                        Breakpoint::Set(line) => {
                            json!({"verified": true, "line": line})
                        }
                        Breakpoint::Unset(reason) => {
                            json!({"verified": false, "message": reason})
                        }
                    })
                    .collect();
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
        }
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
            Self::Output(text) => {
                ("output", json!({"category": "console", "output": text}))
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
