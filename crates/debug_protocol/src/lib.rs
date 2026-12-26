//! The Debug Adapter Protocol, with which editors such as VS Code talk to
//! debuggers.
//!
//! This library turns messages into Rust types and back. It knows neither the
//! emulator nor the Z80. Only what our debugger can do is translated; the rest
//! is refused politely.
//!
//! The protocol: <https://microsoft.github.io/debug-adapter-protocol>

mod answers;
mod framing;
mod link;
mod requests;

pub use answers::{
    Breakpoint, Ending, Event, Reply, Scope, SourceFrame, StopCause, Variable,
};
pub use link::ProtocolLink;
pub use requests::{Action, Request};

/// What the first message of an editor begins with.
pub const GREETING: &str = "Content-Length:";
