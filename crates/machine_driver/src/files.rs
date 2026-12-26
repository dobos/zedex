//! Files of the user, on this computer or on that of the debugger client.
//!
//! In commands, a file name without a prefix or with `local:` belongs to the
//! computer where the user is, and one with `remote:` to the computer where
//! the emulator runs. Without a client both are the same.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

use terminal::transfer::{
    FileReply, FileRequest, LOCAL_PREFIX, REMOTE_PREFIX, get_debug_path,
    list_source_places,
};

use crate::client_link::ClientLink;

/// A place is the computer on which a file is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    /// The computer on which the emulator runs.
    Emulator,
    /// The computer of the debugger client.
    Client,
}

/// A user file knows on which computer it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserFile {
    place: Place,
    path: PathBuf,
}

impl UserFile {
    /// Name a file on the computer on which the emulator runs.
    ///
    /// # Arguments
    /// * `path` - Its path, for example from the command line.
    ///
    /// # Returns
    /// The file. It may not exist.
    pub fn new(path: &Path) -> Self {
        Self {
            place: Place::Emulator,
            path: path.to_path_buf(),
        }
    }

    /// Get the path if the file is on the computer of the emulator.
    ///
    /// # Returns
    /// The path, or nothing if only the client can reach the file.
    pub fn get_own_path(&self) -> Option<&Path> {
        (self.place == Place::Emulator).then_some(self.path.as_path())
    }

    /// Get the debug file that belongs to this program.
    ///
    /// # Returns
    /// The file next to it. It may not exist.
    pub fn get_debug_file(&self) -> Self {
        Self {
            place: self.place,
            path: get_debug_path(&self.path),
        }
    }

    /// List the places where a source file can be, if this is a debug file.
    ///
    /// # Arguments
    /// * `source` - Path of the source as in the debug file.
    ///
    /// # Returns
    /// The files, the most likely one first. They may not exist.
    pub fn list_source_files(&self, source: &str) -> Vec<Self> {
        list_source_places(&self.path, Path::new(source))
            .into_iter()
            .map(|path| Self {
                place: self.place,
                path,
            })
            .collect()
    }

    /// Get another file in the same directory.
    ///
    /// # Arguments
    /// * `name` - Its name.
    ///
    /// # Returns
    /// The file. It may not exist.
    pub fn get_neighbour(&self, name: &str) -> Self {
        Self {
            place: self.place,
            path: self.path.with_file_name(name),
        }
    }
}

/// A file access reads and writes the files of the user.
///
/// Copies of it are handles for the same access. All commands, tools and
/// drives of a machine share one.
#[derive(Clone, Default)]
pub struct FileAccess {
    link: Arc<Mutex<Option<ClientLink>>>,
}

impl FileAccess {
    /// Get the link to the client.
    ///
    /// # Returns
    /// The link, or nothing if no client is connected. Nobody else can use it
    /// meanwhile.
    pub(crate) fn get_link(&self) -> MutexGuard<'_, Option<ClientLink>> {
        self.link.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Find out which file the user means.
    ///
    /// # Arguments
    /// * `name` - The name as it was entered, with or without a prefix.
    ///
    /// # Returns
    /// The file. It may not exist.
    pub fn locate(&self, name: &str) -> UserFile {
        if let Some(path) = name.strip_prefix(REMOTE_PREFIX) {
            return UserFile::new(Path::new(path));
        }
        let place = match *self.get_link() {
            Some(_) => Place::Client,
            None => Place::Emulator,
        };
        let path = name.strip_prefix(LOCAL_PREFIX).unwrap_or(name);
        UserFile {
            place,
            path: PathBuf::from(path),
        }
    }

    /// Propose a file in the current directory.
    ///
    /// # Arguments
    /// * `name` - Its name.
    ///
    /// # Returns
    /// A file at the place of the user, or on the computer of the emulator
    /// if the client cannot transfer files.
    pub fn propose(&self, name: &str) -> UserFile {
        let has_files = self.get_link().as_ref().map(ClientLink::has_files);
        if has_files == Some(false) {
            UserFile::new(Path::new(name))
        } else {
            self.locate(&format!("{LOCAL_PREFIX}{name}"))
        }
    }

    /// Describe a file as the user would enter it.
    ///
    /// # Arguments
    /// * `file` - The file.
    ///
    /// # Returns
    /// Its path, with a prefix if it is not at the place of the user.
    pub fn describe(&self, file: &UserFile) -> String {
        let path = file.path.display().to_string();
        let is_other_place =
            file.place == Place::Emulator && self.get_link().is_some();
        // Without the prefix, such a name would mean something else.
        let is_ambiguous =
            path.starts_with(LOCAL_PREFIX) || path.starts_with(REMOTE_PREFIX);
        if is_other_place {
            format!("{REMOTE_PREFIX}{path}")
        } else if is_ambiguous {
            format!("{LOCAL_PREFIX}{path}")
        } else {
            path
        }
    }

    /// Read a file.
    ///
    /// # Arguments
    /// * `file` - The file.
    ///
    /// # Returns
    /// Its contents.
    ///
    /// # Errors
    /// Fails with a message that names the file.
    pub fn read(&self, file: &UserFile) -> Result<Vec<u8>, String> {
        let result = match file.place {
            Place::Emulator => {
                fs::read(&file.path).map_err(|error| error.to_string())
            }
            Place::Client => {
                match self.ask_client(&FileRequest::Read(get_name(file))) {
                    Ok(FileReply::Contents(bytes)) => Ok(bytes),
                    other => Err(explain_failure(other)),
                }
            }
        };
        result.map_err(|error| format!("{}: {error}", self.describe(file)))
    }

    /// Write a file. An existing file is replaced.
    ///
    /// # Arguments
    /// * `file` - The file.
    /// * `bytes` - New contents.
    ///
    /// # Errors
    /// Fails with a message that names the file.
    pub fn write(&self, file: &UserFile, bytes: &[u8]) -> Result<(), String> {
        let result = match file.place {
            Place::Emulator => {
                fs::write(&file.path, bytes).map_err(|error| error.to_string())
            }
            Place::Client => {
                let request =
                    FileRequest::Write(get_name(file), bytes.to_vec());
                match self.ask_client(&request) {
                    Ok(FileReply::Stored) => Ok(()),
                    other => Err(explain_failure(other)),
                }
            }
        };
        result.map_err(|error| format!("{}: {error}", self.describe(file)))
    }

    /// Find out when a file was changed.
    ///
    /// # Arguments
    /// * `file` - The file.
    ///
    /// # Returns
    /// The time, or nothing if there is no such file.
    ///
    /// # Errors
    /// Fails if the client cannot be asked.
    pub fn check(&self, file: &UserFile) -> Result<Option<SystemTime>, String> {
        if file.place == Place::Emulator {
            let metadata = fs::metadata(&file.path);
            let time = metadata.and_then(|metadata| metadata.modified());
            return Ok(time.ok());
        }
        match self.ask_client(&FileRequest::Check(get_name(file))) {
            Ok(FileReply::Time(time)) => {
                Ok(Some(SystemTime::UNIX_EPOCH + Duration::from_millis(time)))
            }
            Ok(FileReply::Missing) => Ok(None),
            other => {
                let error = explain_failure(other);
                Err(format!("{}: {error}", self.describe(file)))
            }
        }
    }

    /// Send a request to the client.
    ///
    /// # Arguments
    /// * `request` - The request.
    ///
    /// # Returns
    /// The reply.
    ///
    /// # Errors
    /// Fails if there is no client or it cannot transfer files.
    fn ask_client(&self, request: &FileRequest) -> Result<FileReply, String> {
        match &mut *self.get_link() {
            None => Err("this file needs zdb, which is not connected".into()),
            Some(link) if !link.has_files() => Err(format!(
                "only zdb can transfer files; use {REMOTE_PREFIX} for a file \
                 on the computer of the emulator"
            )),
            Some(link) => link.exchange(request),
        }
    }
}

/// Get the name with which the client is asked for a file.
///
/// # Arguments
/// * `file` - The file.
///
/// # Returns
/// Its path as text. It came as text from the client.
fn get_name(file: &UserFile) -> String {
    file.path.display().to_string()
}

/// Explain why the client did not do what was asked.
///
/// # Arguments
/// * `result` - Its reply, or why there is none.
///
/// # Returns
/// The reason.
fn explain_failure(result: Result<FileReply, String>) -> String {
    match result {
        Ok(FileReply::Failed(reason)) | Err(reason) => reason,
        Ok(FileReply::Missing) => "there is no such file".to_string(),
        Ok(_) => "zdb gave a reply that does not fit".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Verify that both prefixes work without a client.
    #[test]
    fn verify_prefixes() {
        let files = FileAccess::default();
        let file = files.locate("a/b.tap");
        assert_eq!(files.locate("local:a/b.tap"), file);
        assert_eq!(files.locate("remote:a/b.tap"), file);
        assert_eq!(files.describe(&file), "a/b.tap");
        assert_eq!(files.describe(&file.get_debug_file()), "a/b.dbg");
        assert_eq!(files.describe(&file.get_neighbour("c")), "a/c");
        let file = files.locate("local:remote:x");
        assert_eq!(files.describe(&file), "local:remote:x");
        assert_eq!(files.check(&files.locate("missing")), Ok(None));
    }
}
