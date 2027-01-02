//! Round 1: the names of the whole program.
//!
//! Everything that is declared outside of functions goes on one list, file by
//! file. Beside it is a table that finds the place on the list for a name.
//!
//! All files share their names, so a name can only be there once. If it is
//! declared again, the first one counts, and the other one is reported. It is
//! on the list all the same, so that mistakes in it are found.
//!
//! A function or section with `override` is on the list, too, but its name is
//! not taken. What it means is found in `overrides`, when all names are known.
//!
//! A few functions belong to the compiler, see `built_in`. They come first, so
//! that nobody else can take their names.
//!
//! Sections have a table of their own. Their names only stand where nothing
//! else is possible, such as in `[section(CODE)]`, so `code` can still be the
//! name of a variable.

use super::Checker;
use super::built_in::INITIALIZER;
use crate::messages::{MessageKind, Place};
use crate::program::{Program, Source};
use crate::tree::{
    Alias, Declaration, DeclarationKind, Function, NamedValue, Section,
    Structure, Variables,
};

/// A symbol is something with a name that the whole program knows.
#[derive(Clone, Copy)]
pub(super) struct Symbol<'a> {
    /// Its name.
    pub name: &'a str,
    /// The file with its declaration.
    pub source: usize,
    /// Where its name is.
    pub place: Place,
    /// What it is.
    pub kind: SymbolKind<'a>,
    /// Whether it is from the compiler. Then no file has it.
    pub is_built_in: bool,
}

/// A symbol kind says what a symbol is, with its part of the tree.
#[derive(Clone, Copy)]
pub(super) enum SymbolKind<'a> {
    /// A function.
    Function(&'a Function),
    /// A function for which there is another one with `override`. It is as if
    /// it were not there.
    Overridden(&'a Function),
    /// The type of a function pointer.
    FunctionType(&'a Function),
    /// A variable or a `const`. The declaration can have others, too.
    Variable(&'a Variables, &'a NamedValue),
    /// A constant of an `enum`, and the symbol of the one in front of it.
    EnumValue(Option<usize>, &'a NamedValue),
    /// A `struct`.
    Structure(&'a Structure),
    /// A `typedef`.
    Alias(&'a Alias),
    /// A section.
    Section(&'a Section),
}

impl SymbolKind<'_> {
    /// Describe the kind for a message.
    ///
    /// # Returns
    /// The word with its article.
    pub fn describe(self) -> &'static str {
        match self {
            Self::Function(_) | Self::Overridden(_) => "a function",
            Self::Variable(variables, _) if variables.wanted.is_read_only() => {
                "a constant"
            }
            Self::Variable(..) => "a variable",
            Self::EnumValue(..) => "a constant",
            Self::Structure(_) | Self::Alias(_) | Self::FunctionType(_) => {
                "a type"
            }
            Self::Section(_) => "a section",
        }
    }
}

impl<'a> Checker<'a> {
    /// Collect the names of all files.
    pub(super) fn collect_names(&mut self) {
        self.add_built_in(&INITIALIZER);
        let program: &'a Program = self.program;
        for (source, file) in program.sources.iter().enumerate() {
            self.position.source = source;
            for declaration in &file.file.declarations {
                self.add_declaration(declaration);
            }
        }
    }

    /// Add a function of the compiler to the list.
    ///
    /// # Arguments
    /// * `function` - The function.
    fn add_built_in(&mut self, function: &'a Function) {
        self.names.insert(&function.name, self.symbols.len());
        self.symbols.push(Symbol {
            name: &function.name,
            source: 0,
            place: function.place,
            kind: SymbolKind::Function(function),
            is_built_in: true,
        });
    }

    /// Add all names of a declaration to the list.
    ///
    /// # Arguments
    /// * `declaration` - The declaration.
    fn add_declaration(&mut self, declaration: &'a Declaration) {
        match &declaration.kind {
            DeclarationKind::Function(function) => {
                let kind = SymbolKind::Function(function);
                self.add_symbol(&function.name, function.place, kind);
            }
            DeclarationKind::FunctionType(function) => {
                let kind = SymbolKind::FunctionType(function);
                self.add_symbol(&function.name, function.place, kind);
            }
            DeclarationKind::Variables(variables) => {
                for variable in &variables.variables {
                    let kind = SymbolKind::Variable(variables, variable);
                    self.add_symbol(&variable.name, variable.place, kind);
                }
            }
            DeclarationKind::Structure(structure) => {
                let kind = SymbolKind::Structure(structure);
                self.add_symbol(&structure.name, structure.place, kind);
            }
            DeclarationKind::Enumeration(values) => {
                let mut previous = None;
                for value in values {
                    let kind = SymbolKind::EnumValue(previous, value);
                    previous = Some(self.symbols.len());
                    self.add_symbol(&value.name, value.place, kind);
                }
            }
            DeclarationKind::Alias(alias) => {
                let kind = SymbolKind::Alias(alias);
                self.add_symbol(&alias.name, alias.place, kind);
            }
            DeclarationKind::Section(section) => {
                let kind = SymbolKind::Section(section);
                self.add_symbol(&section.name, section.place, kind);
            }
            DeclarationKind::Override(changed) => {
                let source = self.position.source;
                self.attribute_overrides.push((source, changed));
            }
        }
    }

    /// Add a name to the list. If there is one already, that is reported.
    ///
    /// # Arguments
    /// * `name` - The name.
    /// * `place` - Where it is, in the current file.
    /// * `kind` - What has the name.
    fn add_symbol(
        &mut self,
        name: &'a str,
        place: Place,
        kind: SymbolKind<'a>,
    ) {
        let index = self.symbols.len();
        self.symbols.push(Symbol {
            name,
            source: self.position.source,
            place,
            kind,
            is_built_in: false,
        });
        match kind {
            SymbolKind::Function(own) if own.is_override => {
                self.function_overrides.push(index);
                return;
            }
            SymbolKind::Section(own) if own.is_override => {
                self.section_overrides.push(index);
                return;
            }
            _ => {}
        }
        let table = if matches!(kind, SymbolKind::Section(_)) {
            &mut self.sections
        } else {
            &mut self.names
        };
        if let Some(first) = table.get(name).copied() {
            if self.symbols[first].is_built_in {
                let text = format!(
                    "{name} is a function of the compiler already, which sets \
                     the variables of this program; it needs another name, or \
                     override to take its place"
                );
                self.report(place, MessageKind::TakenName, text);
                return;
            }
            let source = self.symbols[first].source;
            if self.is_other_version(source) {
                self.report_versions(source, place);
                return;
            }
            let reason = if matches!(kind, SymbolKind::Section(_)) {
                format!("[size(...)] override section {name}; changes it")
            } else {
                "all files share their names".to_string()
            };
            let text = format!(
                "{name} is {} already, declared {}; {reason}",
                self.symbols[first].kind.describe(),
                self.locate_symbol(first)
            );
            self.report(place, MessageKind::TakenName, text);
        } else {
            table.insert(name, index);
        }
    }

    /// Check whether another file is a version of the current one.
    ///
    /// # Arguments
    /// * `other` - The other file.
    ///
    /// # Returns
    /// True if both are from a library and have the same name, as
    /// `generic/multiply.zc` and `z80/multiply.zc`.
    fn is_other_version(&self, other: usize) -> bool {
        let own = &self.program.sources[self.position.source];
        let other = &self.program.sources[other];
        own.is_library
            && other.is_library
            && own.path != other.path
            && own.path.file_name() == other.path.file_name()
    }

    /// Report that the program has two versions of a file, once for the
    /// current one.
    ///
    /// # Arguments
    /// * `other` - The other version.
    /// * `place` - The first name that both have, in the current file.
    fn report_versions(&mut self, other: usize, place: Place) {
        let kind = MessageKind::TwoVersions;
        let own = self.position.source;
        if self.problems[own].iter().any(|found| found.kind == kind) {
            return;
        }
        let sources = &self.program.sources;
        let describe = |index: usize| {
            let source: &Source = &sources[index];
            let path = source.path.display();
            let Some((importer, place)) = source.importer else {
                return path.to_string();
            };
            let importer = sources[importer].path.display();
            format!("{path}, imported in {importer}:{}", place.line)
        };
        let text = format!(
            "the program has two versions of a file: {}, and {}",
            describe(other),
            describe(own)
        );
        self.report(place, kind, text);
    }

    /// Describe where a symbol is declared, seen from the current file.
    ///
    /// # Arguments
    /// * `index` - The symbol.
    ///
    /// # Returns
    /// Words such as `in line 5`, or with the file if it is another one.
    pub(super) fn locate_symbol(&self, index: usize) -> String {
        let symbol = &self.symbols[index];
        if symbol.is_built_in {
            return "by the compiler".to_string();
        }
        if symbol.source == self.position.source {
            return format!("in line {}", symbol.place.line);
        }
        let path = self.program.sources[symbol.source].path.display();
        format!("in {path}:{}", symbol.place.line)
    }

    /// Find what a name of the whole program stands for.
    ///
    /// # Arguments
    /// * `name` - The name. It is not that of a section.
    ///
    /// # Returns
    /// Its place on the list and its symbol, or nothing if it is unknown.
    pub(super) fn find_symbol(
        &self,
        name: &str,
    ) -> Option<(usize, Symbol<'a>)> {
        let index = *self.names.get(name)?;
        Some((index, self.symbols[index]))
    }
}
