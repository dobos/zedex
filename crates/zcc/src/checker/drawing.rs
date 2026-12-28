//! Showing the typed trees, for `--show types`.
//!
//! Each part has its type behind a colon. A conversion is a line of its own,
//! so one sees where a number is widened.

use std::fmt::Write;

use super::Checker;
use super::typed::{Typed, TypedKind};
use super::types::KnownKind;
use crate::lexer::write_escaped;
use crate::tree::display::Node;

impl Checker<'_> {
    /// Draw all expressions with their types, file by file.
    ///
    /// # Returns
    /// Several lines, each with a line end. Expressions with a mistake are
    /// left out.
    pub fn draw_types(&self) -> String {
        let mut files = Vec::new();
        for (source, file) in self.program.sources.iter().enumerate() {
            let mut text = format!("=== {} ===\n", file.path.display());
            for (index, symbol) in self.symbols.iter().enumerate() {
                if symbol.source != source {
                    continue;
                }
                for tree in self.trees.get(&index).into_iter().flatten() {
                    let line = tree.place.line;
                    writeln!(text, "\n{}, line {line}:", symbol.name)
                        .unwrap_or_default();
                    text += &tree.draw_tree();
                }
            }
            files.push(text);
        }
        files.join("\n")
    }
}

impl Typed {
    /// Draw the tree of the expression.
    ///
    /// # Returns
    /// Several lines, each with a line end.
    pub fn draw_tree(&self) -> String {
        let mut text = String::new();
        build_node(self).draw("", "", &mut text);
        text
    }
}

/// Build the drawing of an expression.
///
/// # Arguments
/// * `value` - The expression.
///
/// # Returns
/// Its node, with all parts below it.
fn build_node(value: &Typed) -> Node {
    use TypedKind as Kind;
    let (label, parts): (String, Vec<&Typed>) = match &value.kind {
        Kind::Constant(number) => {
            let label = match value.known.kind {
                KnownKind::Bool => (*number != 0).to_string(),
                KnownKind::Char => {
                    format!("'{}'", write_escaped(&[*number as u8]))
                }
                _ => number.to_string(),
            };
            (label, vec![])
        }
        Kind::Fraction(text) => {
            // Its type would only say what one sees.
            return Node::from_label(text.clone(), vec![]);
        }
        Kind::Name(text) => (text.clone(), vec![]),
        Kind::Text(text) => (format!("\"{}\"", write_escaped(text)), vec![]),
        Kind::List(values) => ("{ }".to_string(), values.iter().collect()),
        Kind::Unary(operation, inner) => {
            (format!("{operation} (one value)"), vec![inner])
        }
        Kind::Binary(operation, left, right) => {
            (operation.to_string(), vec![left, right])
        }
        Kind::Assign(operation, target, inner) => {
            let sign = operation.map_or_else(String::new, |o| o.to_string());
            (format!("{sign}="), vec![target, inner])
        }
        Kind::Step(operation, target) => {
            let (before, after) = operation.get_signs();
            (format!("{before}x{after}"), vec![target])
        }
        Kind::Conditional(condition, yes, no) => {
            ("? :".to_string(), vec![condition, yes, no])
        }
        Kind::Convert(inner) => ("convert".to_string(), vec![inner]),
        Kind::Element(array, index) => ("[ ]".to_string(), vec![array, index]),
        Kind::Field(inner, name) => (format!(".{name}"), vec![inner]),
        Kind::Call(name, arguments) => {
            (format!("call {name}"), arguments.iter().collect())
        }
        Kind::IgnoredResult => ("out".to_string(), vec![]),
    };
    let children = parts.into_iter().map(build_node).collect();
    Node::from_label(format!("{label}: {}", value.known), children)
}
