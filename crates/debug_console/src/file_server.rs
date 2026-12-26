//! Files of this computer that the debugger in the emulator may use.

use std::fs;
use std::path::Path;
use std::time::SystemTime;

use terminal::transfer::{
    FileReply, FileRequest, LOCAL_PREFIX, get_debug_path,
};

/// A file server gives the emulator the files that the user has named.
///
/// The emulator may run on a computer that the user does not trust, so it
/// cannot read or write any other file.
#[derive(Default)]
pub struct FileServer {
    /// All commands that were sent.
    lines: Vec<String>,
}

impl FileServer {
    /// Remember which files the user names.
    ///
    /// # Arguments
    /// * `line` - A command that is sent to the emulator.
    pub fn remember_line(&mut self, line: &str) {
        if !self.lines.iter().any(|other| other == line) {
            self.lines.push(line.to_string());
        }
    }

    /// Carry out a request of the emulator.
    ///
    /// # Arguments
    /// * `request` - The request.
    ///
    /// # Returns
    /// The reply.
    ///
    /// # Details
    /// The emulator may ask whether any file exists, because it suggests
    /// names that are still free.
    pub fn answer_request(&self, request: &FileRequest) -> FileReply {
        let refusal = FileReply::Failed(
            "zdb refuses, because no command has named this file".to_string(),
        );
        match request {
            FileRequest::Check(name) => check_file(Path::new(name)),
            FileRequest::Read(name) => {
                if !self.is_named(name, true) {
                    return refusal;
                }
                match fs::read(name) {
                    Ok(bytes) => FileReply::Contents(bytes),
                    Err(error) => FileReply::Failed(error.to_string()),
                }
            }
            FileRequest::Write(name, bytes) => {
                if !self.is_named(name, false) {
                    return refusal;
                }
                match fs::write(name, bytes) {
                    Ok(()) => FileReply::Stored,
                    Err(error) => FileReply::Failed(error.to_string()),
                }
            }
        }
    }

    /// Check whether the user has named a file in a command.
    ///
    /// # Arguments
    /// * `name` - The file.
    /// * `is_reading` - True to allow also the debug file of a program that
    ///   was named.
    ///
    /// # Returns
    /// True if one or more whole words of a command are this name. Names can
    /// contain spaces, and zdb does not know the commands.
    fn is_named(&self, name: &str, is_reading: bool) -> bool {
        self.lines.iter().any(|line| {
            list_word_ranges(line).any(|words| {
                let words = words.strip_prefix(LOCAL_PREFIX).unwrap_or(words);
                words == name
                    || is_reading
                        && get_debug_path(Path::new(words)) == Path::new(name)
            })
        })
    }
}

/// List all parts of a line that begin and end with whole words.
///
/// # Arguments
/// * `line` - The line.
///
/// # Returns
/// The parts, without spaces around them.
fn list_word_ranges(line: &str) -> impl Iterator<Item = &str> {
    let is_space_before =
        |index: usize| line[..index].ends_with(char::is_whitespace);
    let starts = line
        .char_indices()
        .filter(move |(index, character)| {
            !character.is_whitespace()
                && (*index == 0 || is_space_before(*index))
        })
        .map(|(index, _)| index);
    starts.flat_map(move |start| {
        let rest = &line[start..];
        rest.char_indices()
            .filter(|(_, character)| character.is_whitespace())
            .map(|(index, _)| index)
            .chain([rest.len()])
            .map(|end| rest[..end].trim_end())
    })
}

/// Find out when a file was changed.
///
/// # Arguments
/// * `path` - The file.
///
/// # Returns
/// The reply for the emulator.
fn check_file(path: &Path) -> FileReply {
    let time = fs::metadata(path).and_then(|metadata| metadata.modified());
    match time {
        Err(_) => FileReply::Missing,
        Ok(time) => {
            let elapsed = time.duration_since(SystemTime::UNIX_EPOCH);
            let milliseconds = elapsed.map_or(0, |time| time.as_millis());
            FileReply::Time(milliseconds as u64)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Verify that only files from commands are allowed.
    #[test]
    fn verify_names() {
        let mut server = FileServer::default();
        server.remember_line("tape run --stop  my game.tap");
        server.remember_line("load local:a.bin 8000");
        for name in ["my game.tap", "a.bin"] {
            assert!(server.is_named(name, false), "{name}");
        }
        for name in ["my game.dbg", "a.dbg"] {
            assert!(server.is_named(name, true), "{name}");
            assert!(!server.is_named(name, false), "{name}");
        }
        for name in ["game", "y game.tap", "b.bin", "/etc/passwd", ""] {
            assert!(!server.is_named(name, true), "{name}");
        }
        let request = FileRequest::Read("/etc/passwd".to_string());
        let reply = server.answer_request(&request);
        assert!(matches!(reply, FileReply::Failed(_)));
        let request = FileRequest::Check("missing.tap".to_string());
        assert_eq!(server.answer_request(&request), FileReply::Missing);
    }
}
