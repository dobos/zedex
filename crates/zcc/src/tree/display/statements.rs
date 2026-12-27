//! Showing statements.
//!
//! `{}` writes a statement in one line, with brackets around every operation.
//! `draw_tree` draws it with one line for each part.

use std::fmt::{self, Display, Formatter};
use std::slice;

use super::declarations::{build_attribute_nodes, write_attributes};
use super::{Node, build_node, write_list};
use crate::tree::{
    Case, Expression, ExpressionKind, ForLoop, NewVariable, Statement,
    StatementKind, Storage, Variables,
};

/// An expression without the brackets around the whole of it. They say
/// nothing where it stands alone.
struct Bare<'a>(&'a Expression);

impl Display for Bare<'_> {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        let text = self.0.to_string();
        let is_call = matches!(self.0.kind, ExpressionKind::Call(..));
        let inner = text
            .strip_prefix('(')
            .and_then(|text| text.strip_suffix(')'))
            .filter(|_| !is_call);
        formatter.write_str(inner.unwrap_or(&text))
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

/// Build the drawing of statements that belong together.
///
/// # Arguments
/// * `label` - What they are for.
/// * `statements` - The statements. If it is a single block, those in it.
///
/// # Returns
/// A node with the statements below it.
pub(super) fn build_group(label: &str, statements: &[Statement]) -> Node {
    let statements = match statements {
        [
            Statement {
                kind: StatementKind::Block(inner),
                ..
            },
        ] => inner,
        _ => statements,
    };
    Node {
        label: label.to_string(),
        children: statements.iter().map(build_statement_node).collect(),
    }
}

/// Describe for which values a case runs.
///
/// # Arguments
/// * `case` - The case.
///
/// # Returns
/// A text such as `case 1, 2`, or `default`.
fn describe_case(case: &Case) -> String {
    if case.values.is_empty() {
        return "default".to_string();
    }
    let values = case.values.iter().map(ToString::to_string);
    format!("case {}", values.collect::<Vec<_>>().join(", "))
}

/// Build the drawing of new variables.
///
/// # Arguments
/// * `declared` - The variables.
///
/// # Returns
/// A node with their attributes and names below it.
pub(super) fn build_variables_node(declared: &Variables) -> Node {
    let mut children = build_attribute_nodes(&declared.attributes);
    children.extend(declared.variables.iter().map(|variable| {
        let value: Vec<_> = variable.value.iter().collect();
        Node::new(&variable.name, &value)
    }));
    Node {
        label: format!("new {}{}", declared.storage, declared.wanted),
        children,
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
        Kind::Variables(declared) => build_variables_node(declared),
        Kind::Action(action) => build_node(action),
        Kind::Return(value) => {
            Node::new("return", &value.iter().collect::<Vec<_>>())
        }
        Kind::If(branches, other) => {
            let mut children = Vec::new();
            for (index, branch) in branches.iter().enumerate() {
                let parts = [
                    build_node(&branch.condition),
                    build_group("then", slice::from_ref(&*branch.body)),
                ];
                if index == 0 {
                    children.extend(parts);
                } else {
                    children.push(Node {
                        label: "else if".to_string(),
                        children: parts.into(),
                    });
                }
            }
            if let Some(body) = other {
                children.push(build_group("else", slice::from_ref(&**body)));
            }
            Node {
                label: "if".to_string(),
                children,
            }
        }
        Kind::While(condition, body) => Node {
            label: "while".to_string(),
            children: vec![
                build_node(condition),
                build_group("repeat", slice::from_ref(&**body)),
            ],
        },
        Kind::DoWhile(body, condition) => Node {
            label: "do while".to_string(),
            children: vec![
                build_group("repeat", slice::from_ref(&**body)),
                build_node(condition),
            ],
        },
        Kind::For(parts) => {
            let condition: Vec<_> = parts.condition.iter().collect();
            Node {
                label: "for".to_string(),
                children: vec![
                    build_group("start", &parts.start),
                    Node::new("condition", &condition),
                    build_group("step", &parts.steps),
                    build_group("repeat", slice::from_ref(&*parts.body)),
                ],
            }
        }
        Kind::Switch(value, cases) => {
            let mut node = Node::new("switch", &[value]);
            node.children.extend(cases.iter().map(|case| {
                build_group(&describe_case(case), &case.statements)
            }));
            node
        }
        Kind::Break => Node::new("break", &[]),
        Kind::Continue => Node::new("continue", &[]),
        Kind::Goto(Some(value)) => Node::new("goto case", &[value]),
        Kind::Goto(None) => Node::new("goto default", &[]),
        Kind::Assembly(attributes, text) => {
            let text = String::from_utf8_lossy(text);
            let lines = text.lines().map(str::trim);
            let lines = lines.filter(|line| !line.is_empty());
            let mut children = build_attribute_nodes(attributes);
            children.extend(lines.map(|line| Node::new(line, &[])));
            Node {
                label: "asm".to_string(),
                children,
            }
        }
    }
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
            Kind::Action(action) => write!(formatter, "{};", Bare(action)),
            Kind::Return(Some(value)) => write!(formatter, "return {value};"),
            Kind::Return(None) => formatter.write_str("return;"),
            Kind::If(branches, other) => {
                let texts = branches.iter().map(|branch| {
                    let condition = Bare(&branch.condition);
                    format!("if ({condition}) {}", branch.body)
                });
                let texts: Vec<_> = texts.collect();
                formatter.write_str(&texts.join(" else "))?;
                match other {
                    Some(body) => write!(formatter, " else {body}"),
                    None => Ok(()),
                }
            }
            Kind::While(condition, body) => {
                write!(formatter, "while ({}) {body}", Bare(condition))
            }
            Kind::DoWhile(body, condition) => {
                write!(formatter, "do {body} while ({});", Bare(condition))
            }
            Kind::For(parts) => write!(formatter, "{parts}"),
            Kind::Switch(value, cases) => {
                write!(formatter, "switch ({}) {{ ", Bare(value))?;
                for case in cases {
                    write!(formatter, "{}: ", describe_case(case))?;
                    for statement in &case.statements {
                        write!(formatter, "{statement} ")?;
                    }
                }
                formatter.write_str("}")
            }
            Kind::Break => formatter.write_str("break;"),
            Kind::Continue => formatter.write_str("continue;"),
            Kind::Goto(Some(value)) => {
                write!(formatter, "goto case {value};")
            }
            Kind::Goto(None) => formatter.write_str("goto default;"),
            Kind::Assembly(attributes, text) => {
                write_attributes(formatter, attributes)?;
                write!(formatter, "asm {{{}}}", String::from_utf8_lossy(text))
            }
        }
    }
}

impl Display for Variables {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        write_attributes(formatter, &self.attributes)?;
        write!(formatter, "{}{} ", self.storage, self.wanted)?;
        write_list(formatter, &self.variables)
    }
}

impl Display for Storage {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Normal => "",
            Self::Static => "static ",
            Self::External => "extern ",
        })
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

impl Display for ForLoop {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        // Each is written with its own ; which is not wanted here.
        let join_statements = |statements: &[Statement]| {
            let texts = statements.iter().map(ToString::to_string);
            let texts: Vec<_> = texts.collect();
            let texts = texts.iter().map(|text| text.trim_end_matches(';'));
            texts.collect::<Vec<_>>().join(", ")
        };
        write!(formatter, "for ({};", join_statements(&self.start))?;
        if let Some(condition) = &self.condition {
            write!(formatter, " {}", Bare(condition))?;
        }
        let steps = join_statements(&self.steps);
        let space = if steps.is_empty() { "" } else { " " };
        write!(formatter, ";{space}{steps}) {}", self.body)
    }
}
