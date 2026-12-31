//! Reading commands from a terminal, with editing and a command history.

use std::error::Error;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use rustyline::completion::{Completer, Pair};
use rustyline::error::ReadlineError;
use rustyline::highlight::Highlighter;
use rustyline::hint::Hinter;
use rustyline::history::FileHistory;
use rustyline::validate::Validator;
use rustyline::{CompletionType, Config, Context, Editor, Helper};

use crate::shell::completion::{Completion, complete_line};

/// History file if none is given, in the current directory.
pub const DEFAULT_HISTORY: &str = ".zdb_history";

/// Number of commands kept in the history file.
const HISTORY_SIZE: usize = 1000;

/// A line helper passes on what the user has typed when Tab is pressed.
struct LineHelper {
    lines: Sender<String>,
    completions: Receiver<Completion>,
}

impl Completer for LineHelper {
    type Candidate = Pair;

    fn complete(
        &self,
        line: &str,
        position: usize,
        _context: &Context<'_>,
    ) -> rustyline::Result<(usize, Vec<Pair>)> {
        let _ = self.lines.send(line[..position].to_string());
        let completion = self.completions.recv().unwrap_or_default();
        let build_pair = |word: String| {
            // In a directory, the names of the files are enough.
            let name_start = word
                .trim_end_matches('/')
                .rfind('/')
                .map_or(0, |index| index + 1);
            Pair {
                display: word[name_start..].to_string(),
                replacement: word,
            }
        };
        let pairs = completion.words.into_iter().map(build_pair).collect();
        Ok((completion.start, pairs))
    }
}

impl Hinter for LineHelper {
    type Hint = String;
}

impl Highlighter for LineHelper {}

impl Validator for LineHelper {}

impl Helper for LineHelper {}

/// A terminal lets a person edit commands and recall earlier ones.
pub struct Terminal {
    editor: Editor<LineHelper, FileHistory>,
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
        let config = Config::builder()
            .max_history_size(HISTORY_SIZE)?
            .completion_type(CompletionType::List)
            .build();
        let mut editor = Editor::with_config(config)?;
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
    /// * `ask_debugger` - Function that completes a command when the user
    ///   presses Tab.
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
        ask_debugger: &mut dyn FnMut(&str) -> Completion,
    ) -> Option<String> {
        let mut initial = (suggestion, "");
        let line = loop {
            let result = self.edit_line(prompt, initial, ask_debugger);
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

    /// Let the user edit a line.
    ///
    /// # Arguments
    /// * `prompt` - Text that asks for the line.
    /// * `initial` - Text before and behind the cursor.
    /// * `ask_debugger` - Function that completes a command.
    ///
    /// # Returns
    /// The line.
    ///
    /// # Errors
    /// Fails if the user pressed Ctrl+C or Ctrl+D, or the terminal cannot be
    /// used.
    ///
    /// # Details
    /// The editor runs in a thread of its own, and this one waits for what
    /// it asks. So the function can use everything that belongs to the
    /// caller, which the editor cannot keep.
    fn edit_line(
        &mut self,
        prompt: &str,
        initial: (&str, &str),
        ask_debugger: &mut dyn FnMut(&str) -> Completion,
    ) -> rustyline::Result<String> {
        let (line_sender, lines) = mpsc::channel();
        let (completion_sender, completions) = mpsc::channel();
        self.editor.set_helper(Some(LineHelper {
            lines: line_sender,
            completions,
        }));
        let editor = &mut self.editor;
        thread::scope(|scope| {
            let thread = scope.spawn(move || {
                let result = editor.readline_with_initial(prompt, initial);
                // Without the helper, the loop below ends.
                editor.set_helper(None);
                result
            });
            for line in lines {
                let completion = complete_line(&line, ask_debugger);
                let _ = completion_sender.send(completion);
            }
            thread.join().expect("the editor does not panic")
        })
    }

    /// Check whether the user pressed Ctrl+C, and forget it.
    ///
    /// # Returns
    /// True if the key was pressed since the last check.
    pub fn take_interrupt(&self) -> bool {
        self.is_interrupted.swap(false, Ordering::Relaxed)
    }
}
