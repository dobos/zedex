//! All files of a program.
//!
//! The main file imports others, and these import more. To find all of them,
//! there is a list that grows while it is read, called a *worklist*:
//!
//! 1. Put the main file on the list.
//! 2. Take the next file of the list and go through its imports.
//! 3. Each file that is not on the list yet is added at its end.
//! 4. Go on with 2 until the end of the list is reached.
//!
//! If `a.zc` and `b.zc` import each other, `a.zc` adds `b.zc`. When `b.zc`
//! asks for `a.zc`, that is on the list already, so nothing happens. This way
//! a circle comes to an end, and every file is read once.
//!
//! One file can have several paths, such as `b.zc` and `lib/../b.zc`. The
//! operating system knows the real one, and only that decides whether two
//! files are the same. Messages show the path that was found first.
//!
//! A file with mistakes does not stop the others, so that one run shows the
//! mistakes in all of them.

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::directives::Definitions;
use crate::inheritance::complete_overrides;
use crate::lexer::read_tokens;
use crate::libraries::find_elsewhere;
use crate::messages::{
    MessageKind, Place, Problem, apply_levels, combine_problems, has_errors,
};
use crate::parser::parse_partly;
use crate::tree::{File, Import};

/// A program is a main file with everything that it imports.
#[derive(Debug)]
pub struct Program {
    /// All files, each once. The main file is the first one.
    pub sources: Vec<Source>,
}

/// A source is one file of a program.
#[derive(Debug)]
pub struct Source {
    /// Its path, seen from the current directory.
    pub path: PathBuf,
    /// What is in it, without the parts that have a mistake.
    pub file: File,
    /// All its mistakes and warnings, in the order of the source.
    pub problems: Vec<Problem>,
    /// Whether it belongs to a library: it was found with `<...>`, or a file
    /// of a library imports it.
    pub is_library: bool,
    /// The first import of it: the file, by its place on the list, and the
    /// place there. Nothing for the main file.
    pub importer: Option<(usize, Place)>,
}

/// A reader looks for files and reads them.
struct Reader<'a> {
    definitions: &'a Definitions,
    libraries: &'a [PathBuf],
    /// The real paths of all files that were read.
    known: BTreeSet<PathBuf>,
    /// The worklist.
    sources: Vec<Source>,
}

impl Program {
    /// Read a program.
    ///
    /// # Arguments
    /// * `path` - The main file.
    /// * `definitions` - Names from the command line, for all files.
    /// * `libraries` - Where files in `<...>` are searched, in this order, as
    ///   `list_directories` gives them.
    ///
    /// # Returns
    /// All its files, also if there are mistakes in them.
    ///
    /// # Errors
    /// Fails if the main file cannot be read. For any other file, that is a
    /// mistake of the one that imports it.
    pub fn read(
        path: &Path,
        definitions: &Definitions,
        libraries: &[PathBuf],
    ) -> io::Result<Self> {
        let mut reader = Reader {
            definitions,
            libraries,
            known: BTreeSet::new(),
            sources: vec![],
        };
        reader.add_file(path, false, None)?;
        let mut index = 0;
        while index < reader.sources.len() {
            reader.add_imports(index);
            index += 1;
        }
        Ok(Self::new(reader.sources))
    }

    /// Build a program from files that were read.
    ///
    /// # Arguments
    /// * `sources` - All files. The main file is the first one.
    ///
    /// # Returns
    /// The program. Functions with `override` have all their attributes.
    pub fn new(mut sources: Vec<Source>) -> Self {
        complete_overrides(&mut sources);
        Self { sources }
    }

    /// Check whether the program cannot be compiled.
    ///
    /// # Returns
    /// True if a file has a mistake. Warnings do not count.
    pub fn has_errors(&self) -> bool {
        let mut sources = self.sources.iter();
        sources.any(|source| has_errors(&source.problems))
    }

    /// Draw the trees of all files.
    ///
    /// # Returns
    /// Several lines, each with a line end. Above each file is its path.
    pub fn draw_tree(&self) -> String {
        let draw_source = |source: &Source| {
            let path = source.path.display();
            format!("=== {path} ===\n\n{}", source.file.draw_tree())
        };
        let trees = self.sources.iter().map(draw_source);
        trees.collect::<Vec<_>>().join("\n")
    }
}

impl Reader<'_> {
    /// Read a file, if it is a new one.
    ///
    /// # Arguments
    /// * `path` - The file.
    /// * `is_library` - Whether it belongs to a library.
    /// * `importer` - The file that imports it, and where.
    ///
    /// # Errors
    /// Fails if it cannot be read.
    fn add_file(
        &mut self,
        path: &Path,
        is_library: bool,
        importer: Option<(usize, Place)>,
    ) -> io::Result<()> {
        if !self.known.insert(fs::canonicalize(path)?) {
            return Ok(());
        }
        let text = fs::read(path)?;
        let (tokens, mut problems) = read_tokens(&text);
        let (file, found) = parse_partly(&tokens, self.definitions);
        // With wrong tokens, the parser would only repeat the mistakes.
        if problems.is_empty() {
            problems = found;
        }
        let problems = apply_levels(problems, &file.levels);
        self.sources.push(Source {
            path: path.to_path_buf(),
            file,
            problems,
            is_library,
            importer,
        });
        Ok(())
    }

    /// Read all files that a file imports. Those that are missing are noted.
    ///
    /// # Arguments
    /// * `index` - The file that imports them.
    fn add_imports(&mut self, index: usize) {
        let imports = self.sources[index].file.imports.clone();
        let mut problems = Vec::new();
        for import in &imports {
            let result = self.add_import(index, import);
            if let Err(problem) = result {
                problems.push(problem);
            }
        }
        let source = &mut self.sources[index];
        let found = std::mem::take(&mut source.problems);
        source.problems = combine_problems(found, problems);
    }

    /// Read the file of an import.
    ///
    /// # Arguments
    /// * `index` - The file that imports it.
    /// * `import` - The import.
    ///
    /// # Errors
    /// Fails if there is no such file, or if it cannot be read.
    fn add_import(
        &mut self,
        index: usize,
        import: &Import,
    ) -> Result<(), Problem> {
        let source = &self.sources[index];
        let directory = source.path.parent().unwrap_or(Path::new(""));
        let name = String::from_utf8_lossy(&import.path);
        let place = import.place;
        let own_path = Some(directory.join(&*name));
        let own_path = own_path.filter(|path| path.is_file());
        let mut directories = self.libraries.iter();
        let library_path = directories.find_map(|library| {
            Some(library.join(&*name)).filter(|path| path.is_file())
        });
        let (found, other) = if import.is_library {
            (library_path, own_path)
        } else {
            (own_path, library_path)
        };
        let Some(path) = found else {
            let text = self.describe_missing(import, &name, other.is_some());
            let kind = MessageKind::MissingFile;
            return Err(Problem::new(place, kind, text));
        };
        let is_library = source.is_library || import.is_library;
        let importer = Some((index, place));
        self.add_file(&path, is_library, importer).map_err(|error| {
            Problem::new(
                place,
                MessageKind::UnreadableFile,
                format!("cannot read {}: {error}", path.display()),
            )
        })
    }

    /// Describe that a file is missing.
    ///
    /// # Arguments
    /// * `import` - The import.
    /// * `name` - Its path as text.
    /// * `is_elsewhere` - Whether it is there if it is written with the other
    ///   kind of brackets.
    ///
    /// # Returns
    /// The text, with the way out if it is known.
    fn describe_missing(
        &self,
        import: &Import,
        name: &str,
        is_elsewhere: bool,
    ) -> String {
        match (import.is_library, is_elsewhere) {
            (true, true) => format!(
                "no library has {name}, but it is beside this file; that is \
                 written \"{name}\""
            ),
            (false, true) => format!(
                "{name} is not beside this file, but in a library; that is \
                 written <{name}>"
            ),
            (false, false) => {
                format!("there is no file {name}, seen from this file")
            }
            (true, false) if self.libraries.is_empty() => format!(
                "{name} cannot be searched, because no directory is given \
                 with -L"
            ),
            (true, false) => {
                let paths = self.libraries.iter();
                let paths = paths.map(|path| path.display().to_string());
                let paths = paths.collect::<Vec<_>>().join(", ");
                if let Some(path) = find_elsewhere(self.libraries, name) {
                    return format!(
                        "{name} is not for this platform, but there is {}; \
                         --platform selects it",
                        path.display()
                    );
                }
                format!("no library has {name}; searched in {paths}")
            }
        }
    }
}
