//! Files that travel between `zdb` and the debugger in an emulator.
//!
//! Both talk in lines of text. Lines about files begin with a character that
//! no other line begins with. The debugger asks and `zdb` answers, always
//! with one line each.

use std::path::{Component, Path, PathBuf};

/// First character of the lines about files.
pub const TRANSFER_MARK: char = '\u{1}';
/// Line with which `zdb` tells first of all that it can transfer files.
pub const ANNOUNCEMENT: &str = "\u{1}files";
/// Prefix of files on the computer where the user is, as without a prefix.
pub const LOCAL_PREFIX: &str = "local:";
/// Prefix of files on the computer where the emulator runs.
pub const REMOTE_PREFIX: &str = "remote:";

/// Ending of the names of debug files.
const DEBUG_FILE_ENDING: &str = "dbg";

/// A file request is what the debugger wants from `zdb`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileRequest {
    /// When was this file changed?
    Check(String),
    /// Send the contents of this file.
    Read(String),
    /// Write these contents to a file and replace it if it exists.
    Write(String, Vec<u8>),
}

/// A file reply is the answer to a request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileReply {
    /// The file was changed at this time, in milliseconds since 1970.
    Time(u64),
    /// There is no such file.
    Missing,
    /// The contents of the file.
    Contents(Vec<u8>),
    /// The file was written.
    Stored,
    /// It was not possible. Holds the reason, without the name of the file.
    Failed(String),
}

impl FileRequest {
    /// Encode the request as a line.
    ///
    /// # Returns
    /// The line, without a line end.
    pub fn encode(&self) -> String {
        match self {
            Self::Check(name) => format!("{TRANSFER_MARK}check {name}"),
            Self::Read(name) => format!("{TRANSFER_MARK}read {name}"),
            Self::Write(name, bytes) => {
                format!("{TRANSFER_MARK}write {} {name}", encode_bytes(bytes))
            }
        }
    }

    /// Decode a line.
    ///
    /// # Arguments
    /// * `line` - The line, without a line end.
    ///
    /// # Returns
    /// The request, or nothing if the line is something else.
    pub fn decode(line: &str) -> Option<Self> {
        let line = line.strip_prefix(TRANSFER_MARK)?;
        let (word, rest) = line.split_once(' ')?;
        match word {
            "check" => Some(Self::Check(rest.to_string())),
            "read" => Some(Self::Read(rest.to_string())),
            "write" => {
                let (bytes, name) = rest.split_once(' ')?;
                Some(Self::Write(name.to_string(), decode_bytes(bytes)?))
            }
            _ => None,
        }
    }
}

impl FileReply {
    /// Encode the reply as a line.
    ///
    /// # Returns
    /// The line, without a line end.
    pub fn encode(&self) -> String {
        match self {
            Self::Time(time) => format!("{TRANSFER_MARK}time {time}"),
            Self::Missing => format!("{TRANSFER_MARK}missing "),
            Self::Contents(bytes) => {
                format!("{TRANSFER_MARK}contents {}", encode_bytes(bytes))
            }
            Self::Stored => format!("{TRANSFER_MARK}stored "),
            Self::Failed(reason) => {
                let reason = reason.replace(['\r', '\n'], " ");
                format!("{TRANSFER_MARK}failed {reason}")
            }
        }
    }

    /// Decode a line.
    ///
    /// # Arguments
    /// * `line` - The line. Spaces at its end may be missing.
    ///
    /// # Returns
    /// The reply, or nothing if the line is something else.
    pub fn decode(line: &str) -> Option<Self> {
        let line = line.strip_prefix(TRANSFER_MARK)?;
        let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
        match word {
            "time" => rest.parse().ok().map(Self::Time),
            "missing" => Some(Self::Missing),
            "contents" => decode_bytes(rest).map(Self::Contents),
            "stored" => Some(Self::Stored),
            "failed" => Some(Self::Failed(rest.to_string())),
            _ => None,
        }
    }
}

/// Get the path of the debug file that belongs to a program.
///
/// # Arguments
/// * `program` - File of the program.
///
/// # Returns
/// The path. The file may not exist.
pub fn get_debug_path(program: &Path) -> PathBuf {
    program.with_extension(DEBUG_FILE_ENDING)
}

/// List the places where a source file can be.
///
/// # Arguments
/// * `debug_file` - The debug file that names it.
/// * `source` - Its path as in the debug file, which is relative to the
///   directory where the assembler ran.
///
/// # Returns
/// The paths, the most likely one first: as it is, which means from the
/// current directory, then from the directory of the debug file with fewer
/// and fewer directories of its own.
pub fn list_source_places(debug_file: &Path, source: &Path) -> Vec<PathBuf> {
    let directory = debug_file.parent().unwrap_or(Path::new(""));
    let mut places = vec![source.to_path_buf()];
    let mut rest = source.components();
    while !rest.as_path().as_os_str().is_empty() {
        let part = rest.as_path();
        let is_below = part
            .components()
            .all(|component| matches!(component, Component::Normal(_)));
        let place = directory.join(part);
        if is_below && !places.contains(&place) {
            places.push(place);
        }
        rest.next();
    }
    places
}

/// Encode bytes as text.
///
/// # Arguments
/// * `bytes` - The bytes.
///
/// # Returns
/// Two hexadecimal digits for each byte.
fn encode_bytes(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect()
}

/// Decode bytes from text.
///
/// # Arguments
/// * `text` - Two hexadecimal digits for each byte.
///
/// # Returns
/// The bytes, or nothing if the text is damaged.
fn decode_bytes(text: &str) -> Option<Vec<u8>> {
    let (pairs, rest) = text.as_bytes().as_chunks::<2>();
    let decode_digit = |digit: u8| char::from(digit).to_digit(16);
    let decode_pair = |[high, low]: &[u8; 2]| {
        Some((decode_digit(*high)? * 16 + decode_digit(*low)?) as u8)
    };
    rest.is_empty()
        .then(|| pairs.iter().map(decode_pair).collect())?
}

#[cfg(test)]
#[path = "../../tests/unit/shell/test_transfer.rs"]
mod tests;
