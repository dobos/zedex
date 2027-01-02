//! Showing what the checker found, for `--show names`.

use std::fmt::Write;

use super::Checker;
use super::names::{Symbol, SymbolKind};
use super::scopes::Local;
use super::sections::Placement;
use super::types::{KnownKind, KnownType};
use super::values::is_constant_number;
use crate::lexer::write_escaped;
use crate::tree::{Function, Storage};

/// How far a name in a function stands to the right of the function, and each
/// inner block to the right of the outer one.
const INDENTATION: usize = 4;

impl Checker<'_> {
    /// Draw a list of all names, file by file.
    ///
    /// # Returns
    /// Several lines, each with a line end. A `?` stands for something with a
    /// mistake.
    pub fn draw_names(&self) -> String {
        let mut files = Vec::new();
        for (source, file) in self.program.sources.iter().enumerate() {
            let mut text = format!("=== {} ===\n\n", file.path.display());
            for (index, symbol) in self.symbols.iter().enumerate() {
                if symbol.source == source && !symbol.is_built_in {
                    self.draw_symbol(index, symbol, &mut text);
                }
            }
            files.push(text);
        }
        files.join("\n")
    }

    /// Draw a symbol with all that belongs to it.
    ///
    /// # Arguments
    /// * `index` - The symbol.
    /// * `symbol` - The same.
    /// * `text` - Where the lines are added.
    fn draw_symbol(&self, index: usize, symbol: &Symbol, text: &mut String) {
        let name = symbol.name;
        let known = self.types.get(&index).and_then(Option::as_ref);
        let value = self.values.get(&index).copied().flatten();
        let (word, description) = match symbol.kind {
            SymbolKind::Function(function) => {
                let word = get_word(function);
                (word, format!("{} {name}", function.result))
            }
            SymbolKind::Overridden(function) => {
                ("overridden", format!("{} {name}", function.result))
            }
            SymbolKind::FunctionType(function) => {
                ("pointer", format!("{} {name}", function.result))
            }
            SymbolKind::Variable(variables, _) => {
                let is_read_only = known.is_some_and(KnownType::is_read_only);
                let word = match variables.storage {
                    Storage::External => "extern",
                    _ if is_read_only => "const",
                    _ => "variable",
                };
                (word, describe_variable(word, name, known, value))
            }
            SymbolKind::EnumValue(..) => {
                let value = value.map(|value| value.to_string());
                let value = value.unwrap_or("?".to_string());
                ("enum", format!("{name} = {value}"))
            }
            SymbolKind::Structure(_) => {
                let layout = self.layouts.get(&index).cloned().flatten();
                let size = layout.map(|layout| layout.size.to_string());
                let size = size.unwrap_or("?".to_string());
                let unit = if size == "1" { "byte" } else { "bytes" };
                ("struct", format!("{name}: {size} {unit}"))
            }
            SymbolKind::Alias(_) => {
                ("typedef", describe_variable("typedef", name, known, None))
            }
            SymbolKind::Section(_) => {
                // Also for an override, which only has some of the entries.
                let index = self.sections.get(name);
                let area = index.and_then(|index| self.areas.get(index));
                let range = area.and_then(|a| a.start.zip(a.size));
                let range = range.map(|(start, size)| {
                    format!("0x{start:04X} to 0x{:04X}", start + size - 1)
                });
                let range = range.unwrap_or("?".to_string());
                ("section", format!("{name}: {range}"))
            }
        };
        let placement = match self.placements.get(&index) {
            Some(Placement::Address(address)) => {
                format!("  at 0x{address:04X}")
            }
            Some(Placement::Fixed(section, address)) => {
                let name = self.symbols[*section].name;
                format!("  in {name} at 0x{address:04X}")
            }
            Some(Placement::Section(section)) => {
                format!("  in {}", self.symbols[*section].name)
            }
            None => String::new(),
        };
        writeln!(text, "{word:<12}{description}{placement}")
            .unwrap_or_default();
        if let Some(Some(layout)) = self.layouts.get(&index) {
            for field in &layout.fields {
                let known = &field.known;
                let line =
                    format!("{:>4}  {known} {}", field.offset, field.name);
                writeln!(text, "    {line}").unwrap_or_default();
            }
        }
        for local in self.locals.get(&index).into_iter().flatten() {
            draw_local(local, text);
        }
    }
}

/// Get the word for a function.
///
/// # Arguments
/// * `function` - The function.
///
/// # Returns
/// The word.
fn get_word(function: &Function) -> &'static str {
    match (&function.body, function.is_naked, function.is_inline) {
        (None, ..) => "extern",
        (_, true, true) => "naked inline",
        (_, true, false) => "naked",
        (_, false, true) => "inline",
        (_, false, false) => "function",
    }
}

/// Describe something with a type.
///
/// # Arguments
/// * `word` - The word in front of it. If it is `const`, the type does not
///   repeat it.
/// * `name` - Its name.
/// * `known` - Its type, or nothing after a mistake.
/// * `value` - Its value, if it is known.
///
/// # Returns
/// Words such as `u8 SIZE = 5`.
fn describe_variable(
    word: &str,
    name: &str,
    known: Option<&KnownType>,
    value: Option<i64>,
) -> String {
    let Some(known) = known else {
        return format!("? {name}");
    };
    let mut text = known.to_string();
    if word == "const"
        && let Some(rest) = text.strip_prefix("const ")
    {
        text = rest.to_string();
    }
    text = format!("{text} {name}");
    match (value, &known.kind) {
        (Some(value), KnownKind::Bool) => format!("{text} = {}", value != 0),
        (Some(value), KnownKind::Char) => {
            format!("{text} = '{}'", write_escaped(&[value as u8]))
        }
        (Some(value), _) => format!("{text} = {value}"),
        (None, _) if word == "const" && is_constant_number(known) => {
            format!("{text} = ?")
        }
        (None, _) => text,
    }
}

/// Draw a parameter or local variable.
///
/// # Arguments
/// * `local` - The local.
/// * `text` - Where the line is added.
fn draw_local(local: &Local, text: &mut String) {
    let space = " ".repeat(local.depth * INDENTATION);
    let description = describe_variable(
        local.word,
        &local.name,
        local.known.as_ref(),
        local.value,
    );
    writeln!(text, "{space}{:<12}{description}", local.word)
        .unwrap_or_default();
}
