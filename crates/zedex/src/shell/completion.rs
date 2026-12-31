//! Endings for a line that is not finished, offered when the user presses
//! Tab.
//!
//! The debugger knows the commands and names. The program in whose terminal
//! the user types adds the files, because these are on its computer.

use std::fs;

use crate::shell::system::SHELL_MARK;
use crate::shell::transfer::{LOCAL_PREFIX, REMOTE_PREFIX, TRANSFER_MARK};

/// End of a request, because spaces at the end of a line can get lost.
const REQUEST_END: char = '.';
/// Word in a reply if a file is possible.
const FILES_WORD: &str = "files";
/// Word in a reply if no file is possible.
const NO_FILES_WORD: &str = "nofiles";

/// A completion lists what can stand at the end of a line.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Completion {
    /// Offset of the unfinished word in the line, in bytes.
    pub start: usize,
    /// Words that can replace it. They contain no spaces.
    pub words: Vec<String>,
    /// True if the name of a file is possible, too.
    pub has_files: bool,
}

impl Completion {
    /// Encode a request for a completion as a line for the debugger.
    ///
    /// # Arguments
    /// * `line` - What the user has typed so far.
    ///
    /// # Returns
    /// The line, without a line end.
    pub fn encode_request(line: &str) -> String {
        format!("{TRANSFER_MARK}complete {line}{REQUEST_END}")
    }

    /// Decode a request.
    ///
    /// # Arguments
    /// * `line` - A line that the debugger has received.
    ///
    /// # Returns
    /// What the user has typed, or nothing if the line is something else.
    pub fn decode_request(line: &str) -> Option<&str> {
        line.strip_prefix(TRANSFER_MARK)?
            .strip_prefix("complete ")?
            .strip_suffix(REQUEST_END)
    }

    /// Encode the completion as a line for the client.
    ///
    /// # Returns
    /// The line, without a line end.
    pub fn encode(&self) -> String {
        let files = if self.has_files {
            FILES_WORD
        } else {
            NO_FILES_WORD
        };
        let words = self.words.join(" ");
        format!("{TRANSFER_MARK}completion {} {files} {words}", self.start)
    }

    /// Decode a completion.
    ///
    /// # Arguments
    /// * `line` - A line that the client has received.
    ///
    /// # Returns
    /// The completion, or nothing if the line is something else.
    pub fn decode(line: &str) -> Option<Self> {
        let line = line.strip_prefix(TRANSFER_MARK)?;
        let mut words = line.strip_prefix("completion ")?.split_whitespace();
        let start = words.next()?.parse().ok()?;
        let has_files = match words.next()? {
            FILES_WORD => true,
            NO_FILES_WORD => false,
            _ => return None,
        };
        Some(Self {
            start,
            words: words.map(String::from).collect(),
            has_files,
        })
    }
}

/// Complete a line with words of the debugger and files of this computer.
///
/// # Arguments
/// * `line` - What the user has typed so far.
/// * `ask_debugger` - Function that completes a command without the files.
///
/// # Returns
/// The completion. All files are among its words, and directories end with a
/// slash. A single word ends with a space, so that the user can go on, but
/// not behind a slash or a colon.
pub fn complete_line(
    line: &str,
    ask_debugger: &mut dyn FnMut(&str) -> Completion,
) -> Completion {
    let mut completion = if line.trim_start().starts_with(SHELL_MARK) {
        let is_end = |character: char| {
            character.is_whitespace() || character == SHELL_MARK
        };
        Completion {
            start: line.rfind(is_end).map_or(0, |index| index + 1),
            words: Vec::new(),
            has_files: true,
        }
    } else {
        ask_debugger(line)
    };
    let Some(partial) = line.get(completion.start..) else {
        return Completion::default();
    };
    if completion.has_files && !partial.starts_with(REMOTE_PREFIX) {
        let (prefix, path) = match partial.strip_prefix(LOCAL_PREFIX) {
            Some(path) => (LOCAL_PREFIX, path),
            None => ("", partial),
        };
        let files = list_files(path).into_iter();
        completion
            .words
            .extend(files.map(|file| format!("{prefix}{file}")));
    }
    if let [word] = completion.words.as_mut_slice()
        && !word.ends_with(['/', ':'])
    {
        word.push(' ');
    }
    completion
}

/// List the files whose path begins with a text.
///
/// # Arguments
/// * `start` - The text.
///
/// # Returns
/// The paths in alphabetical order, with a slash behind directories. Hidden
/// files are only listed if their name was begun.
fn list_files(start: &str) -> Vec<String> {
    let (directory, name_start) = match start.rfind('/') {
        Some(index) => start.split_at(index + 1),
        None => ("", start),
    };
    let place = if directory.is_empty() { "." } else { directory };
    let Ok(entries) = fs::read_dir(place) else {
        return Vec::new();
    };
    let mut files: Vec<String> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let is_wanted = name.starts_with(name_start)
                && (!name.starts_with('.') || !name_start.is_empty());
            // This follows links, unlike the type in the entry.
            let slash = if entry.path().is_dir() { "/" } else { "" };
            is_wanted.then(|| format!("{directory}{name}{slash}"))
        })
        .collect();
    files.sort();
    files
}

#[cfg(test)]
#[path = "../../tests/unit/shell/test_completion.rs"]
mod tests;
