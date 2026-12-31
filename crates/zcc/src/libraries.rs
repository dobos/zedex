//! Where files of libraries are searched.
//!
//! A library can have several versions of a file: one in pure ZC, and faster
//! ones for a processor, a machine or a ROM. Each directory has what works for
//! everything below it:
//!
//! ```text
//! library/generic/multiply.zc                  for every processor
//! library/z80/multiply.zc                      for every Z80
//! library/z80/spectrum48/hardware.zc           for this machine
//! library/z80/spectrum48/original/rom.zc       for this ROM
//! ```
//!
//! With `-L library --platform z80/spectrum48/original`, the search begins at
//! the last one and goes up, and the first hit counts:
//!
//! ```text
//! library/z80/spectrum48/original
//! library/z80/spectrum48
//! library/z80
//! library/generic
//! library
//! ```
//!
//! The last directory is for full paths, `import <generic/multiply.zc>`, and
//! for libraries without versions. With several `-L`, all this is done for one
//! after the other.

use std::fs;
use std::path::{Path, PathBuf};

use zedex::shell::options::UsageError;

/// The directory with what works for every processor.
const GENERIC: &str = "generic";

/// How deep directories are searched for the text of a message.
const MAXIMUM_DEPTH: usize = 4;

/// List the directories in which files of libraries are searched.
///
/// # Arguments
/// * `libraries` - The directories of all `-L`.
/// * `platform` - The value of `--platform`, such as `z80/spectrum48`.
///
/// # Returns
/// The directories, in the order of the search.
///
/// # Errors
/// Fails if no library has a directory for the platform. Otherwise a wrong
/// letter would silently lead to slower functions.
pub fn list_directories(
    libraries: &[PathBuf],
    platform: Option<&str>,
) -> Result<Vec<PathBuf>, UsageError> {
    let mut levels = vec![];
    if let Some(platform) = platform {
        let parts: Vec<_> = platform.split('/').collect();
        let is_part = |part: &&str| !["", ".", ".."].contains(part);
        let is_known = |library: &PathBuf| library.join(platform).is_dir();
        if !parts.iter().all(is_part) || !libraries.iter().any(is_known) {
            return Err(UsageError::new(describe_platforms(
                libraries, platform,
            )));
        }
        let counts = (1..=parts.len()).rev();
        levels.extend(counts.map(|count| parts[..count].join("/")));
    }
    levels.push(GENERIC.to_string());
    let list_levels = |library: &PathBuf| {
        let levels = levels.iter().map(|level| library.join(level));
        let mut found: Vec<_> = levels.filter(|path| path.is_dir()).collect();
        found.push(library.clone());
        found
    };
    Ok(libraries.iter().flat_map(list_levels).collect())
}

/// Describe that no library has a platform.
///
/// # Arguments
/// * `libraries` - The directories of all `-L`.
/// * `platform` - What was asked for.
///
/// # Returns
/// The text, with the platforms that there are.
fn describe_platforms(libraries: &[PathBuf], platform: &str) -> String {
    let mut names = vec![];
    for library in libraries {
        let directories = list_subdirectories(library, MAXIMUM_DEPTH);
        let paths = directories.iter().map(|path| path.strip_prefix(library));
        let paths = paths.flatten().filter(|path| !path.starts_with(GENERIC));
        names.extend(paths.map(|path| {
            path.display()
                .to_string()
                .replace(std::path::MAIN_SEPARATOR, "/")
        }));
    }
    if names.is_empty() {
        return format!(
            "--platform {platform} needs a directory of this name in a \
             library, and -L with the library"
        );
    }
    format!(
        "no library has the platform {platform}; there are {}",
        names.join(", ")
    )
}

/// List all directories inside of another one.
///
/// # Arguments
/// * `directory` - The outer one.
/// * `depth` - How deep they are searched.
///
/// # Returns
/// The directories in the order of their names, each before what is in it.
/// What cannot be read is left out.
fn list_subdirectories(directory: &Path, depth: usize) -> Vec<PathBuf> {
    let Some(depth) = depth.checked_sub(1) else {
        return vec![];
    };
    let entries = fs::read_dir(directory).into_iter().flatten().flatten();
    // A link could lead to a circle, and does not count as a directory here.
    let entries = entries
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()));
    let mut paths: Vec<_> = entries.map(|entry| entry.path()).collect();
    paths.sort();
    let paths = paths.into_iter().flat_map(|path| {
        let mut all = list_subdirectories(&path, depth);
        all.insert(0, path);
        all
    });
    paths.collect()
}

/// Find a file that only other platforms have.
///
/// # Arguments
/// * `directories` - Where it was searched.
/// * `name` - Its name.
///
/// # Returns
/// The first one, or nothing.
pub fn find_elsewhere(directories: &[PathBuf], name: &str) -> Option<PathBuf> {
    let mut paths = directories.iter().flat_map(|directory| {
        let inner = list_subdirectories(directory, MAXIMUM_DEPTH);
        inner.into_iter().map(|path| path.join(name))
    });
    paths.find(|path| path.is_file())
}

#[cfg(test)]
#[path = "../tests/unit/test_libraries.rs"]
mod tests;
