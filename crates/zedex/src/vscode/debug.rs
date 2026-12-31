//! The Debug Adapter Protocol, with which editors such as VS Code talk to
//! debuggers.
//!
//! Messages become Rust types and back. Only what our debugger can do is
//! translated; the rest is refused politely.
//!
//! The protocol: <https://microsoft.github.io/debug-adapter-protocol>

mod framing;
mod link;
mod requests;
mod responses;

pub use link::ProtocolLink;
pub use requests::{Action, Request};
pub use responses::{
    Breakpoint, Ending, Event, Reply, Scope, SourceFrame, StopCause, Variable,
};

/// What the first message of an editor begins with.
pub const GREETING: &str = "Content-Length:";
