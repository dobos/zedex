//! Reading commands from a terminal, with editing and a command history.

use std::error::Error;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use rustyline::error::ReadlineError;
use rustyline::{Config, DefaultEditor};

/// History file if none is given, in the current directory.
pub const DEFAULT_HISTORY: &str = ".zdb_history";

/// Number of commands kept in the history file.
const HISTORY_SIZE: usize = 1000;

/// A terminal lets a person edit commands and recall earlier ones.
pub struct Terminal {
    editor: DefaultEditor,
    history_path: PathBuf,
    /// Set when the user presses Ctrl+C while the machine runs.
    is_interrupted: Arc<AtomicBool>,
}

impl Terminal {
    /// Open the terminal in which the program runs.
    ///
    /// # Arguments
    /// * `history_path` - File that keeps the history. It is created with
    ///   the first command if it does not exist.
    ///
    /// # Returns
    /// The terminal.
    ///
    /// # Errors
    /// Fails if the terminal cannot be used or the file cannot be read.
    pub fn open(history_path: PathBuf) -> Result<Self, Box<dyn Error>> {
        let config = Config::builder().max_history_size(HISTORY_SIZE)?.build();
        let mut editor = DefaultEditor::with_config(config)?;
        match editor.load_history(&history_path) {
            Ok(()) => {}
            Err(ReadlineError::Io(error))
                if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => {
                let name = history_path.display();
                return Err(format!("history file {name}: {error}").into());
            }
        }
        let is_interrupted = Arc::new(AtomicBool::new(false));
        let signal = Arc::clone(&is_interrupted);
        ctrlc::set_handler(move || signal.store(true, Ordering::Relaxed))?;
        Ok(Self {
            editor,
            history_path,
            is_interrupted,
        })
    }

    /// Let the user enter a line and add it to the history.
    ///
    /// # Arguments
    /// * `prompt` - Text that asks for the line.
    /// * `suggestion` - Text that the user finds in the line and can edit.
    ///
    /// # Returns
    /// The line, or nothing if the user pressed Ctrl+D.
    ///
    /// # Details
    /// Ctrl+C discards the line. The history file is written after every
    /// command, so that nothing is lost if the program is killed.
    pub fn read_line(
        &mut self,
        prompt: &str,
        suggestion: &str,
    ) -> Option<String> {
        let mut initial = (suggestion, "");
        let line = loop {
            let result = self.editor.readline_with_initial(prompt, initial);
            match result {
                Ok(line) => break line.trim().to_string(),
                Err(ReadlineError::Interrupted) => initial = ("", ""),
                Err(ReadlineError::Eof) => return None,
                Err(error) => {
                    eprintln!("terminal: {error}");
                    return None;
                }
            }
        };
        if !line.is_empty() {
            let result = self
                .editor
                .add_history_entry(&line)
                .and_then(|_| self.editor.append_history(&self.history_path));
            if let Err(error) = result {
                let name = self.history_path.display();
                eprintln!("history file {name}: {error}");
            }
        }
        // A key pressed before this command must not stop the next run.
        self.is_interrupted.store(false, Ordering::Relaxed);
        Some(line)
    }

    /// Check whether the user pressed Ctrl+C, and forget it.
    ///
    /// # Returns
    /// True if the key was pressed since the last check.
    pub fn take_interrupt(&self) -> bool {
        self.is_interrupted.swap(false, Ordering::Relaxed)
    }
}
