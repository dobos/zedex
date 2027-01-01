//! Showing the checked program, for `--show types`.
//!
//! The statements of each function are a tree, with their lines in front. Each
//! part of an expression has its type behind a colon. A conversion is a line of
//! its own, so one sees where a number is widened.

use std::fmt::Write;

use super::Checker;
use super::checked::{CheckedKind, CheckedPart, CheckedStatement};
use super::scopes::Local;
use super::typed::{CallForm, Typed, TypedKind};
use super::types::KnownKind;
use crate::lexer::write_escaped;
use crate::tree::display::Node;
use crate::tree::list_assembly_lines;

impl Checker<'_> {
    /// Draw all functions and start values with their types, file by file.
    ///
    /// # Returns
    /// Several lines, each with a line end. Statements with a mistake are left
    /// out.
    pub fn draw_types(&self) -> String {
        let mut files = Vec::new();
        for (source, file) in self.program.sources.iter().enumerate() {
            let mut text = format!("=== {} ===\n", file.path.display());
            for (index, symbol) in self.symbols.iter().enumerate() {
                if symbol.source != source {
                    continue;
                }
                let nodes = if let Some(value) = self.start_values.get(&index) {
                    vec![build_node(value)]
                } else if let Some(statements) = self.statements.get(&index) {
                    let locals = self.locals.get(&index);
                    let locals = locals.map(Vec::as_slice).unwrap_or_default();
                    build_nodes(statements, locals)
                } else {
                    continue;
                };
                let label =
                    format!("{}, line {}", symbol.name, symbol.place.line);
                writeln!(text).unwrap_or_default();
                Node::from_label(label, nodes).draw("", "", &mut text);
            }
            files.push(text);
        }
        files.join("\n")
    }
}

/// Build the drawings of statements.
///
/// # Arguments
/// * `statements` - The statements.
/// * `locals` - The locals of their function.
///
/// # Returns
/// A node for each of them.
fn build_nodes(statements: &[CheckedStatement], locals: &[Local]) -> Vec<Node> {
    let statements = statements.iter();
    let nodes = statements.map(|statement| {
        let (label, parts) = build_statement(&statement.kind, locals);
        Node::from_label(
            format!("line {}: {label}", statement.place.line),
            parts,
        )
    });
    nodes.collect()
}

/// Build the drawing of a statement.
///
/// # Arguments
/// * `kind` - What it does.
/// * `locals` - The locals of its function.
///
/// # Returns
/// Its label and the nodes below it.
fn build_statement(
    kind: &CheckedKind,
    locals: &[Local],
) -> (String, Vec<Node>) {
    let build_part = |label: &str, statement: &CheckedStatement| {
        let nodes = build_nodes(std::slice::from_ref(statement), locals);
        Node::from_label(label.to_string(), nodes)
    };
    let build_condition = |value: &Typed| {
        Node::from_label("condition".to_string(), vec![build_node(value)])
    };
    let (label, parts) = match kind {
        CheckedKind::Block(statements) => {
            ("block", build_nodes(statements, locals))
        }
        CheckedKind::Variables(variables) => {
            let nodes = variables.iter().map(|variable| {
                let local = &locals[variable.local];
                let word = if variable.is_static { "static " } else { "" };
                let known = local.known.as_ref();
                let known = known.map(ToString::to_string).unwrap_or_default();
                let value = variable.value.iter().map(build_node).collect();
                let label = format!("{word}{}: {known}", local.name);
                Node::from_label(label, value)
            });
            ("variables", nodes.collect())
        }
        CheckedKind::Action(value) => ("action", vec![build_node(value)]),
        CheckedKind::Return(value) => {
            ("return", value.iter().map(build_node).collect())
        }
        CheckedKind::If(branches, otherwise) => {
            let mut nodes = Vec::new();
            for branch in branches {
                nodes.push(build_condition(&branch.condition));
                nodes.push(build_part("then", &branch.body));
            }
            if let Some(body) = otherwise {
                nodes.push(build_part("else", body));
            }
            ("if", nodes)
        }
        CheckedKind::Loop(parts) => {
            let mut nodes = vec![build_part("body", &parts.body)];
            if !parts.steps.is_empty() {
                let steps = build_nodes(&parts.steps, locals);
                nodes.push(Node::from_label("steps".to_string(), steps));
            }
            // In the order in which the first round needs them.
            if let Some(condition) = &parts.condition {
                let index = if parts.is_body_first { nodes.len() } else { 0 };
                nodes.insert(index, build_condition(condition));
            }
            ("loop", nodes)
        }
        CheckedKind::Switch(value, cases) => {
            let mut nodes = vec![build_node(value)];
            for case in cases {
                let values = case.values.iter().map(ToString::to_string);
                let values = values.collect::<Vec<_>>().join(", ");
                let label = if values.is_empty() {
                    "default".to_string()
                } else {
                    format!("case {values}")
                };
                let statements = build_nodes(&case.statements, locals);
                nodes.push(Node::from_label(label, statements));
            }
            ("switch", nodes)
        }
        CheckedKind::Break => ("break", vec![]),
        CheckedKind::Continue => ("continue", vec![]),
        CheckedKind::Goto(Some(value)) => {
            return (format!("goto case {value}"), vec![]);
        }
        CheckedKind::Goto(None) => ("goto default", vec![]),
        CheckedKind::Assembly(assembly) => {
            let mut label = "asm".to_string();
            if let Some(changes) = &assembly.changes {
                label += &format!(", changes {}", changes.join(", "));
            }
            let parts = assembly.parts.iter();
            let texts = parts.map(|part| match part {
                CheckedPart::Text(text) => text.clone(),
                CheckedPart::Local(local) if !locals[*local].is_static => {
                    format!("+{}", locals[*local].name)
                }
                CheckedPart::Local(local) => locals[*local].name.clone(),
                CheckedPart::Name(name) => name.clone(),
            });
            let lines = list_assembly_lines(&texts.collect::<String>());
            let nodes =
                lines.into_iter().map(|line| Node::from_label(line, vec![]));
            return (label, nodes.collect());
        }
    };
    (label.to_string(), parts)
}

/// Build the drawing of an expression.
///
/// # Arguments
/// * `value` - The expression.
///
/// # Returns
/// Its node, with all parts below it.
pub(super) fn build_node(value: &Typed) -> Node {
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
        Kind::Name(text, _) | Kind::Function(text) => (text.clone(), vec![]),
        Kind::StringConstant(characters) => {
            (format!("\"{}\"", write_escaped(characters)), vec![])
        }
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
        Kind::Call(name, _, CallForm::Pointer(_)) => {
            (format!("call *{name}"), value.list_parts())
        }
        Kind::Call(name, arguments, _) => {
            (format!("call {name}"), arguments.iter().collect())
        }
        Kind::Concatenation(pieces) => {
            ("join".to_string(), pieces.iter().collect())
        }
        Kind::FormattedValue(inner, _) => ("value".to_string(), vec![inner]),
        Kind::AlignedString(inner, width) => {
            (format!("width {width}"), vec![inner])
        }
        Kind::Copy(inner) => ("copy".to_string(), vec![inner]),
        Kind::StringPieces(inner) => ("pieces".to_string(), vec![inner]),
        Kind::IgnoredResult => ("out".to_string(), vec![]),
        Kind::StringSize(_) => ("size of a str".to_string(), vec![]),
    };
    let children = parts.into_iter().map(build_node).collect();
    Node::from_label(format!("{label}: {}", value.known), children)
}
