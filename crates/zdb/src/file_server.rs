//! Files of this computer that the debugger in the emulator may use.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::SystemTime;
use std::{env, fs};

use zedex::shell::transfer::{
    FileReply, FileRequest, LOCAL_PREFIX, get_debug_path, list_source_places,
};

/// Start of the lines in a debug file that name the source files.
const SOURCE_FILE_WORD: &str = "file ";

/// A file server gives the emulator the files that the user has named.
///
/// The emulator may run on a computer that the user does not trust, so it
/// cannot read or write any other file. Only the source files of a debug file
/// that it has read follow without being named.
#[derive(Default)]
pub struct FileServer {
    /// All commands that were sent.
    lines: Vec<String>,
    /// Source files of the debug files that were read, in all places where
    /// they can be, each with the directory of its debug file.
    sources: BTreeSet<(PathBuf, PathBuf)>,
    /// Files that the emulator has written. What they say is not trusted.
    written_files: BTreeSet<PathBuf>,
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
    pub fn answer_request(&mut self, request: &FileRequest) -> FileReply {
        let refusal = FileReply::Failed(
            "zdb refuses, because no command has named this file, and it is \
             no source file below the current directory or that of the debug \
             file"
                .to_string(),
        );
        match request {
            FileRequest::Check(name) => check_file(Path::new(name)),
            FileRequest::Read(name) => {
                if !self.is_named(name, true) && !self.is_source(name) {
                    return refusal;
                }
                match fs::read(name) {
                    Ok(bytes) => {
                        self.remember_sources(Path::new(name), &bytes);
                        FileReply::Contents(bytes)
                    }
                    Err(error) => FileReply::Failed(error.to_string()),
                }
            }
            FileRequest::Write(name, bytes) => {
                if !self.is_named(name, false) {
                    return refusal;
                }
                match fs::write(name, bytes) {
                    Ok(()) => {
                        self.written_files.extend(fs::canonicalize(name));
                        FileReply::Stored
                    }
                    Err(error) => FileReply::Failed(error.to_string()),
                }
            }
        }
    }

    /// Remember the source files that a debug file names.
    ///
    /// # Arguments
    /// * `path` - A file that was read. Others than debug files are ignored,
    ///   and those that the emulator has written.
    /// * `bytes` - Its contents.
    fn remember_sources(&mut self, path: &Path, bytes: &[u8]) {
        let is_written = fs::canonicalize(path)
            .is_ok_and(|path| self.written_files.contains(&path));
        if is_written || get_debug_path(path) != path {
            return;
        }
        let directory = match path.parent() {
            Some(directory) if !directory.as_os_str().is_empty() => directory,
            _ => Path::new("."),
        };
        let text = String::from_utf8_lossy(bytes);
        let names = text.lines().filter_map(|line| {
            line.strip_prefix(SOURCE_FILE_WORD)?.split_once(' ')
        });
        for (_, name) in names {
            for place in list_source_places(path, Path::new(name)) {
                self.sources.insert((place, directory.to_path_buf()));
            }
        }
    }

    /// Check whether a debug file has named a source file that may be read.
    ///
    /// # Arguments
    /// * `name` - The file.
    ///
    /// # Returns
    /// True if it did and the file is below the current directory or that of
    /// the debug file. Links to files elsewhere do not count.
    fn is_source(&self, name: &str) -> bool {
        let name = Path::new(name);
        let Ok(path) = fs::canonicalize(name) else {
            return false;
        };
        let is_below = |directory: &Path| {
            fs::canonicalize(directory)
                .is_ok_and(|directory| path.starts_with(directory))
        };
        self.sources
            .iter()
            .filter(|(source, _)| source == name)
            .any(|(_, directory)| {
                is_below(directory)
                    || env::current_dir().is_ok_and(|path| is_below(&path))
            })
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
#[path = "../tests/unit/test_file_server.rs"]
mod tests;
