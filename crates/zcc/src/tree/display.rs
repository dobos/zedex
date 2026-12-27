//! Showing trees, for people and for tests.
//!
//! `{}` writes an expression with brackets around every operation, so that
//! one sees what belongs together: `a + b * c` becomes `(a + (b * c))`.
//! Statements are written in one line. `draw_tree` draws both with one line
//! for each part.

use std::fmt::{self, Display, Formatter};

use super::{
    Argument, BinaryOperation, Expression, ExpressionKind, NewVariable,
    Statement, StatementKind, StepOperation, Type, TypeKind, UnaryOperation,
    Variables,
};

/// A node is a part of a drawing: a line of text with others below it.
struct Node {
    label: String,
    children: Vec<Node>,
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

impl Statement {
    /// Draw the tree of the statement.
    ///
    /// # Returns
    /// Several lines, each with a line end.
    pub fn draw_tree(&self) -> String {
        let mut text = String::new();
        build_statement_node(self).draw("", "", &mut text);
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

    /// Draw the node and everything below it.
    ///
    /// # Arguments
    /// * `first` - What stands in front of its own line.
    /// * `others` - What stands in front of the lines below it.
    /// * `text` - Where the lines are added.
    fn draw(&self, first: &str, others: &str, text: &mut String) {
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

/// Build the drawing of a statement.
///
/// # Arguments
/// * `statement` - The statement.
///
/// # Returns
/// Its node, with all parts below it.
fn build_statement_node(statement: &Statement) -> Node {
    use StatementKind as Kind;
    match &statement.kind {
        Kind::Block(statements) => Node {
            label: "block".to_string(),
            children: statements.iter().map(build_statement_node).collect(),
        },
        Kind::Variables(declared) => {
            let word = if declared.is_static { "static " } else { "" };
            let build_variable = |variable: &NewVariable| {
                let value: Vec<_> = variable.value.iter().collect();
                Node::new(&variable.name, &value)
            };
            Node {
                label: format!("new {word}{}", declared.wanted),
                children: declared
                    .variables
                    .iter()
                    .map(build_variable)
                    .collect(),
            }
        }
        Kind::Action(action) => build_node(action),
        Kind::Return(value) => {
            Node::new("return", &value.iter().collect::<Vec<_>>())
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
        _ => Node::new(expression, &[]),
    }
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

impl Display for Statement {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        use StatementKind as Kind;
        match &self.kind {
            Kind::Block(statements) => {
                formatter.write_str("{ ")?;
                for statement in statements {
                    write!(formatter, "{statement} ")?;
                }
                formatter.write_str("}")
            }
            Kind::Variables(declared) => write!(formatter, "{declared};"),
            Kind::Action(action) => {
                // The brackets around the whole action say nothing.
                let text = action.to_string();
                let inner = text
                    .strip_prefix('(')
                    .and_then(|text| text.strip_suffix(')'))
                    .filter(|_| {
                        !matches!(action.kind, ExpressionKind::Call(..))
                    });
                write!(formatter, "{};", inner.unwrap_or(&text))
            }
            Kind::Return(Some(value)) => write!(formatter, "return {value};"),
            Kind::Return(None) => formatter.write_str("return;"),
        }
    }
}

impl Display for Variables {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        let word = if self.is_static { "static " } else { "" };
        write!(formatter, "{word}{} ", self.wanted)?;
        write_list(formatter, &self.variables)
    }
}

impl Display for NewVariable {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.name)?;
        match &self.value {
            Some(value) => write!(formatter, " = {value}"),
            None => Ok(()),
        }
    }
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
                write!(formatter, "'{}'", byte.escape_ascii())
            }
            Kind::Text(text) => {
                write!(formatter, "\"{}\"", text.escape_ascii())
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
            Self::NewResult(wanted, name) => {
                write!(formatter, "out {wanted} {name}")
            }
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
    fn get_signs(self) -> (&'static str, &'static str) {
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
            TypeKind::U8 => "u8",
            TypeKind::I8 => "i8",
            TypeKind::U16 => "u16",
            TypeKind::I16 => "i16",
            TypeKind::Named(name) => name,
            TypeKind::Pointer(_) | TypeKind::Array(..) => "",
        };
        let word = if element.is_constant { "const " } else { "" };
        write!(formatter, "{word}{name}{sizes}")
    }
}
