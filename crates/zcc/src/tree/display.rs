//! Showing trees, for people and for tests.
//!
//! `{}` writes an expression with brackets around every operation, so that
//! one sees what belongs together: `a + b * c` becomes `(a + (b * c))`.
//! `draw_tree` draws it with one line for each part. The same for statements
//! is in `statements`, for declarations in
//! `declarations` and `files`.

use std::fmt::{self, Display, Formatter};

use crate::lexer::write_escaped;

use super::{
    Argument, BinaryOperation, Expression, ExpressionKind, Format,
    StepOperation, StringPart, StringValue, Type, TypeKind, UnaryOperation,
};

mod declarations;
mod files;
mod statements;

/// A node is a part of a drawing: a line of text with others below it.
pub(crate) struct Node {
    label: String,
    children: Vec<Node>,
}

impl Display for Format {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.letter)?;
        self.number.map_or(Ok(()), |n| write!(formatter, "{n}"))
    }
}

impl Expression {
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

impl Node {
    /// Create a node.
    ///
    /// # Arguments
    /// * `label` - Its own text.
    /// * `parts` - The expressions below it.
    ///
    /// # Returns
    /// The node.
    fn new(label: impl Display, parts: &[&Expression]) -> Self {
        Self {
            label: label.to_string(),
            children: parts.iter().map(|part| build_node(part)).collect(),
        }
    }

    /// Create a node whose parts are drawn already.
    ///
    /// # Arguments
    /// * `label` - Its own text.
    /// * `children` - The nodes below it.
    ///
    /// # Returns
    /// The node.
    pub(crate) fn from_label(label: String, children: Vec<Node>) -> Self {
        Self { label, children }
    }

    /// Draw the node and everything below it.
    ///
    /// # Arguments
    /// * `first` - What stands in front of its own line.
    /// * `others` - What stands in front of the lines below it.
    /// * `text` - Where the lines are added.
    pub(crate) fn draw(&self, first: &str, others: &str, text: &mut String) {
        text.push_str(first);
        text.push_str(&self.label);
        text.push('\n');
        let last = self.children.len().saturating_sub(1);
        for (index, child) in self.children.iter().enumerate() {
            let (corner, line) = if index == last {
                ("└─ ", "   ")
            } else {
                ("├─ ", "│  ")
            };
            let first = format!("{others}{corner}");
            child.draw(&first, &format!("{others}{line}"), text);
        }
    }
}

/// Build the drawing of an expression.
///
/// # Arguments
/// * `expression` - The expression.
///
/// # Returns
/// Its node, with all parts below it.
fn build_node(expression: &Expression) -> Node {
    use ExpressionKind as Kind;
    match &expression.kind {
        Kind::Unary(operation, value) => {
            Node::new(format!("{operation} (one value)"), &[value])
        }
        Kind::Binary(operation, left, right) => {
            Node::new(operation, &[left, right])
        }
        Kind::Assign(operation, target, value) => {
            let sign = operation.map_or_else(String::new, |o| o.to_string());
            Node::new(format!("{sign}="), &[target, value])
        }
        Kind::Step(operation, target) => {
            let (before, after) = operation.get_signs();
            Node::new(format!("{before}x{after}"), &[target])
        }
        Kind::Conditional(condition, yes, no) => {
            Node::new("? :", &[condition, yes, no])
        }
        Kind::Cast(wanted, value) => {
            Node::new(format!("cast to {wanted}"), &[value])
        }
        Kind::ValueSize(value) => Node::new("sizeof", &[value]),
        Kind::Element(array, index) => Node::new("[ ]", &[array, index]),
        Kind::Field(value, name) => Node::new(format!(".{name}"), &[value]),
        Kind::PointedField(value, name) => {
            Node::new(format!("->{name}"), &[value])
        }
        Kind::List(values) => {
            Node::new("{ }", &values.iter().collect::<Vec<_>>())
        }
        Kind::Call(function, arguments) => {
            let mut node = match &function.kind {
                Kind::Name(name) => Node::new(format!("call {name}"), &[]),
                _ => Node::new("call", &[function]),
            };
            node.children.extend(arguments.iter().map(
                |argument| match argument {
                    Argument::Value(value) => build_node(value),
                    Argument::Result(place) => Node::new("out", &[place]),
                    _ => Node::new(argument, &[]),
                },
            ));
            node
        }
        Kind::InterpolatedString(parts) => {
            let children = parts.iter().filter_map(|part| match part {
                StringPart::Characters(characters) if characters.is_empty() => {
                    None
                }
                StringPart::Characters(characters) => {
                    let label = format!("\"{}\"", write_escaped(characters));
                    Some(Node::from_label(label, vec![]))
                }
                StringPart::Value(part) => Some(build_string_value(part)),
            });
            Node::from_label("$".to_string(), children.collect())
        }
        _ => Node::new(expression, &[]),
    }
}

/// Build the node of a value in a string.
///
/// # Arguments
/// * `part` - The value.
///
/// # Returns
/// The node of the value. What happens to it afterwards is above it: first the
/// format, and then the width.
fn build_string_value(part: &StringValue) -> Node {
    let mut node = build_node(&part.value);
    if let Some(format) = part.format {
        node = Node::from_label(format!("format {format}"), vec![node]);
    }
    if let Some(width) = &part.width {
        let children = vec![node, build_node(width)];
        node = Node::from_label("width".to_string(), children);
    }
    node
}

/// Write a string with values.
///
/// # Arguments
/// * `formatter` - Where to write.
/// * `parts` - Its parts.
///
/// # Returns
/// Nothing, if everything was written.
///
/// # Errors
/// Fails if the text cannot be written.
fn write_interpolated_string(
    formatter: &mut Formatter<'_>,
    parts: &[StringPart],
) -> fmt::Result {
    formatter.write_str("$\"")?;
    for part in parts {
        match part {
            StringPart::Characters(characters) => {
                let text = write_escaped(characters);
                let text = text.replace('{', "{{").replace('}', "}}");
                formatter.write_str(&text)?;
            }
            StringPart::Value(part) => {
                write!(formatter, "{{{}", part.value)?;
                if let Some(width) = &part.width {
                    write!(formatter, ",{width}")?;
                }
                if let Some(format) = part.format {
                    write!(formatter, ":{format}")?;
                }
                formatter.write_str("}")?;
            }
        }
    }
    formatter.write_str("\"")
}

/// Write several things with commas between them.
///
/// # Arguments
/// * `formatter` - Where to write.
/// * `items` - The things.
///
/// # Returns
/// Nothing, if everything was written.
///
/// # Errors
/// Fails if the text cannot be written.
fn write_list(
    formatter: &mut Formatter<'_>,
    items: &[impl Display],
) -> fmt::Result {
    for (index, item) in items.iter().enumerate() {
        let comma = if index == 0 { "" } else { ", " };
        write!(formatter, "{comma}{item}")?;
    }
    Ok(())
}

impl Display for Expression {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        use ExpressionKind as Kind;
        match &self.kind {
            Kind::Number(value) => write!(formatter, "{value}"),
            Kind::Fraction(text) | Kind::Name(text) => {
                formatter.write_str(text)
            }
            Kind::Character(byte) => {
                write!(formatter, "'{}'", write_escaped(&[*byte]))
            }
            Kind::StringConstant(characters) => {
                write!(formatter, "\"{}\"", write_escaped(characters))
            }
            Kind::InterpolatedString(parts) => {
                write_interpolated_string(formatter, parts)
            }
            Kind::Truth(value) => write!(formatter, "{value}"),
            Kind::List(values) => {
                formatter.write_str("{")?;
                write_list(formatter, values)?;
                formatter.write_str("}")
            }
            Kind::Unary(operation, value) => {
                write!(formatter, "({operation}{value})")
            }
            Kind::Binary(operation, left, right) => {
                write!(formatter, "({left} {operation} {right})")
            }
            Kind::Assign(operation, target, value) => {
                let sign =
                    operation.map_or_else(String::new, |o| o.to_string());
                write!(formatter, "({target} {sign}= {value})")
            }
            Kind::Step(operation, target) => {
                let (before, after) = operation.get_signs();
                write!(formatter, "({before}{target}{after})")
            }
            Kind::Conditional(condition, yes, no) => {
                write!(formatter, "({condition} ? {yes} : {no})")
            }
            Kind::Cast(wanted, value) => {
                write!(formatter, "(({wanted}){value})")
            }
            Kind::TypeSize(measured) => write!(formatter, "sizeof({measured})"),
            Kind::ValueSize(value) => write!(formatter, "sizeof({value})"),
            Kind::Element(array, index) => {
                write!(formatter, "{array}[{index}]")
            }
            Kind::Field(value, name) => write!(formatter, "{value}.{name}"),
            Kind::PointedField(value, name) => {
                write!(formatter, "{value}->{name}")
            }
            Kind::Call(function, arguments) => {
                write!(formatter, "{function}(")?;
                write_list(formatter, arguments)?;
                formatter.write_str(")")
            }
        }
    }
}

impl Display for Argument {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Value(value) => write!(formatter, "{value}"),
            Self::Result(place) => write!(formatter, "out {place}"),
            Self::IgnoredResult => formatter.write_str("out"),
        }
    }
}

impl Display for UnaryOperation {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Negate => "-",
            Self::Invert => "~",
            Self::Not => "!",
            Self::Follow => "*",
            Self::Locate => "&",
        })
    }
}

impl StepOperation {
    /// Get the signs of the operation.
    ///
    /// # Returns
    /// What stands in front of the value, and what behind it.
    pub(crate) fn get_signs(self) -> (&'static str, &'static str) {
        match self {
            Self::IncrementBefore => ("++", ""),
            Self::DecrementBefore => ("--", ""),
            Self::IncrementAfter => ("", "++"),
            Self::DecrementAfter => ("", "--"),
        }
    }
}

impl Display for BinaryOperation {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Multiply => "*",
            Self::Divide => "/",
            Self::Remainder => "%",
            Self::Add => "+",
            Self::Subtract => "-",
            Self::ShiftLeft => "<<",
            Self::ShiftRight => ">>",
            Self::Less => "<",
            Self::LessOrEqual => "<=",
            Self::Greater => ">",
            Self::GreaterOrEqual => ">=",
            Self::Equal => "==",
            Self::NotEqual => "!=",
            Self::And => "&",
            Self::ExclusiveOr => "^",
            Self::Or => "|",
            Self::LogicalAnd => "&&",
            Self::LogicalOr => "||",
        })
    }
}

impl Display for Type {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        // The sizes of u8[2][3] are written from the outer to the inner one,
        // behind the type of a single element.
        let mut element = self;
        let mut sizes = String::new();
        while let TypeKind::Array(inner, size) = &element.kind {
            let size = size.as_ref().map(ToString::to_string);
            sizes += &format!("[{}]", size.unwrap_or_default());
            element = inner;
        }
        if let TypeKind::Pointer(target) = &element.kind {
            let word = if element.is_constant { " const" } else { "" };
            return write!(formatter, "{target}*{word}{sizes}");
        }
        let name = match &element.kind {
            TypeKind::Void => "void",
            TypeKind::Bool => "bool",
            TypeKind::Char => "char",
            TypeKind::U8 => "u8",
            TypeKind::I8 => "i8",
            TypeKind::U16 => "u16",
            TypeKind::I16 => "i16",
            TypeKind::String => "str",
            TypeKind::Named(name) => name,
            TypeKind::Pointer(_) | TypeKind::Array(..) => "",
        };
        let word = if element.is_constant { "const " } else { "" };
        write!(formatter, "{word}{name}{sizes}")
    }
}
