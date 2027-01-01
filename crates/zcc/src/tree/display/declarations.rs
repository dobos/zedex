//! Showing declarations.
//!
//! `{}` writes a declaration in one line, `draw_tree` draws it with one line
//! for each part.

use std::fmt::{self, Display, Formatter};

use super::files::{
    build_structure_node, build_value_nodes, write_enumeration,
};
use super::statements::{build_group, build_variables_node};
use super::{Node, write_list};
use crate::tree::{
    Attribute, Declaration, DeclarationKind, Direction, Function, Parameter,
};

impl Declaration {
    /// Draw the tree of the declaration.
    ///
    /// # Returns
    /// Several lines, each with a line end.
    pub fn draw_tree(&self) -> String {
        let node = match &self.kind {
            DeclarationKind::Function(function) => {
                let words = get_function_words(function);
                build_function_node(function, &format!("{words}function"))
            }
            DeclarationKind::FunctionType(function) => {
                build_function_node(function, "type of a function pointer")
            }
            DeclarationKind::Variables(variables) => {
                build_variables_node(variables)
            }
            DeclarationKind::Structure(structure) => {
                build_structure_node(structure)
            }
            DeclarationKind::Enumeration(values) => Node {
                label: "enum".to_string(),
                children: build_value_nodes(values),
            },
            DeclarationKind::Alias(alias) => Node::new(
                format!("typedef {} = {}", alias.name, alias.wanted),
                &[],
            ),
            DeclarationKind::Section(section) => Node {
                label: if section.is_override {
                    format!("override section {}", section.name)
                } else {
                    format!("section {}", section.name)
                },
                children: build_attribute_nodes(&section.attributes),
            },
            DeclarationKind::Override(changed) => Node {
                label: format!("override {}", changed.name),
                children: build_attribute_nodes(&changed.attributes),
            },
        };
        let mut text = String::new();
        node.draw("", "", &mut text);
        text
    }
}

/// Build the drawing of a function.
///
/// # Arguments
/// * `function` - The function, or the type of one.
/// * `word` - What it is.
///
/// # Returns
/// Its node, with all parts below it.
fn build_function_node(function: &Function, word: &str) -> Node {
    let mut children = build_attribute_nodes(&function.attributes);
    children.push(Node::new(format!("result {}", function.result), &[]));
    children.extend(function.parameters.iter().map(|parameter| Node {
        label: format!(
            "parameter {}{}{}",
            parameter.direction,
            parameter.wanted,
            describe_name(parameter)
        ),
        children: build_attribute_nodes(&parameter.attributes),
    }));
    if let Some(statements) = &function.body {
        children.push(build_group("body", statements));
    }
    Node {
        label: format!("{word} {}", function.name),
        children,
    }
}

/// Describe the name of a parameter.
///
/// # Arguments
/// * `parameter` - The parameter.
///
/// # Returns
/// The name with a space in front, or an empty text if it has none.
fn describe_name(parameter: &Parameter) -> String {
    if parameter.name.is_empty() {
        return String::new();
    }
    format!(" {}", parameter.name)
}

/// Build the drawings of attributes.
///
/// # Arguments
/// * `attributes` - The attributes.
///
/// # Returns
/// One node with a single line for each.
pub(super) fn build_attribute_nodes(attributes: &[Attribute]) -> Vec<Node> {
    let build_line =
        |attribute| Node::new(format!("attribute {attribute}"), &[]);
    attributes.iter().map(build_line).collect()
}

/// Get the words in front of a function.
///
/// # Arguments
/// * `function` - The function.
///
/// # Returns
/// The words with a space behind each, or an empty text.
fn get_function_words(function: &Function) -> &'static str {
    let is_external = function.body.is_none();
    match (function.is_override, is_external, function.is_inline) {
        (false, true, _) => "extern ",
        (false, false, true) => "inline ",
        (false, false, false) => "",
        (true, true, _) => "override extern ",
        (true, false, true) => "override inline ",
        (true, false, false) => "override ",
    }
}

/// Write attributes in front of something.
///
/// # Arguments
/// * `formatter` - Where to write.
/// * `attributes` - The attributes. Without any, nothing is written.
///
/// # Returns
/// Nothing, if everything was written.
///
/// # Errors
/// Fails if the text cannot be written.
pub(super) fn write_attributes(
    formatter: &mut Formatter<'_>,
    attributes: &[Attribute],
) -> fmt::Result {
    if attributes.is_empty() {
        return Ok(());
    }
    formatter.write_str("[")?;
    write_list(formatter, attributes)?;
    formatter.write_str("] ")
}

impl Display for Declaration {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match &self.kind {
            DeclarationKind::Function(function) => {
                write!(formatter, "{function}")
            }
            DeclarationKind::FunctionType(function) => {
                write_attributes(formatter, &function.attributes)?;
                let Function { result, name, .. } = function;
                write!(formatter, "function {result} {name}(")?;
                write_list(formatter, &function.parameters)?;
                formatter.write_str(");")
            }
            DeclarationKind::Variables(variables) => {
                write!(formatter, "{variables};")
            }
            DeclarationKind::Structure(structure) => {
                write!(formatter, "{structure}")
            }
            DeclarationKind::Enumeration(values) => {
                write_enumeration(formatter, values)
            }
            DeclarationKind::Alias(alias) => write!(formatter, "{alias}"),
            DeclarationKind::Section(section) => {
                write!(formatter, "{section}")
            }
            DeclarationKind::Override(changed) => {
                write_attributes(formatter, &changed.attributes)?;
                write!(formatter, "override {};", changed.name)
            }
        }
    }
}

impl Display for Function {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        write_attributes(formatter, &self.attributes)?;
        let words = get_function_words(self);
        write!(formatter, "{words}{} {}(", self.result, self.name)?;
        write_list(formatter, &self.parameters)?;
        let Some(statements) = &self.body else {
            return formatter.write_str(");");
        };
        formatter.write_str(") { ")?;
        for statement in statements {
            write!(formatter, "{statement} ")?;
        }
        formatter.write_str("}")
    }
}

impl Display for Parameter {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        write_attributes(formatter, &self.attributes)?;
        let name = describe_name(self);
        write!(formatter, "{}{}{name}", self.direction, self.wanted)
    }
}

impl Display for Direction {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Copy => "",
            Self::In => "in ",
            Self::Out => "out ",
        })
    }
}

impl Display for Attribute {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        if self.is_removed {
            formatter.write_str("!")?;
        }
        formatter.write_str(&self.name)?;
        if self.values.is_empty() {
            return Ok(());
        }
        formatter.write_str("(")?;
        write_list(formatter, &self.values)?;
        formatter.write_str(")")
    }
}
