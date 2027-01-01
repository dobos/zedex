//! Showing whole files, and declarations that create no code.
//!
//! `{}` writes a file with one line for each declaration, `draw_tree` draws
//! them one below the other.

use std::fmt::{self, Display, Formatter};

use super::declarations::{build_attribute_nodes, write_attributes};
use super::{Node, write_list};
use crate::tree::{
    Alias, Allowance, BufferChange, Field, File, Import, Level, LevelChange,
    NamedValue, OverflowChange, Section, Structure, UsedSection,
};

impl File {
    /// Draw the trees of all declarations.
    ///
    /// # Returns
    /// Several lines, each with a line end.
    pub fn draw_tree(&self) -> String {
        let mut parts = Vec::new();
        let mut head = String::new();
        for change in &self.levels {
            head += &format!("{change}\n");
        }
        for allowance in &self.allowances {
            head += &format!("{allowance}\n");
        }
        for change in &self.overflows {
            head += &format!("{change}\n");
        }
        for change in &self.buffers {
            head += &format!("{change}\n");
        }
        for import in &self.imports {
            head += &format!("{import}\n");
        }
        if let Some(section) = &self.section {
            head += &format!("{section}\n");
        }
        if !head.is_empty() {
            parts.push(head);
        }
        let trees = self.declarations.iter().map(|part| part.draw_tree());
        parts.extend(trees);
        parts.join("\n")
    }
}

/// Build the drawings of names with values.
///
/// # Arguments
/// * `values` - The names, each with its value.
///
/// # Returns
/// One node for each.
pub(super) fn build_value_nodes(values: &[NamedValue]) -> Vec<Node> {
    let build_value = |named: &NamedValue| {
        let value: Vec<_> = named.value.iter().collect();
        Node::new(&named.name, &value)
    };
    values.iter().map(build_value).collect()
}

/// Build the drawing of a struct.
///
/// # Arguments
/// * `structure` - The struct.
///
/// # Returns
/// Its node, with a line for each field.
pub(super) fn build_structure_node(structure: &Structure) -> Node {
    let mut children = build_attribute_nodes(&structure.attributes);
    let build_field = |field| Node::new(format!("field {field}"), &[]);
    children.extend(structure.fields.iter().map(build_field));
    Node {
        label: format!("struct {}", structure.name),
        children,
    }
}

impl Display for Allowance {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        write!(formatter, "#pragma {} on", self.kind.get_word())
    }
}

impl Display for OverflowChange {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        let word = self.overflow.get_word();
        write!(formatter, "#pragma stroverflow({word})")
    }
}

impl Display for BufferChange {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        let word = self.origin.get_word();
        write!(formatter, "#pragma strbuffer({word})")
    }
}

impl Display for File {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        for change in &self.levels {
            writeln!(formatter, "{change}")?;
        }
        for allowance in &self.allowances {
            writeln!(formatter, "{allowance}")?;
        }
        for change in &self.overflows {
            writeln!(formatter, "{change}")?;
        }
        for change in &self.buffers {
            writeln!(formatter, "{change}")?;
        }
        for import in &self.imports {
            writeln!(formatter, "{import}")?;
        }
        if let Some(section) = &self.section {
            writeln!(formatter, "{section}")?;
        }
        for declaration in &self.declarations {
            writeln!(formatter, "{declaration}")?;
        }
        Ok(())
    }
}

impl Display for Import {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        let path = String::from_utf8_lossy(&self.path);
        if self.is_library {
            write!(formatter, "import <{path}>;")
        } else {
            write!(formatter, "import \"{path}\";")
        }
    }
}

impl Display for UsedSection {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        write!(formatter, "use section {};", self.name)
    }
}

impl Display for Section {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        write_attributes(formatter, &self.attributes)?;
        if self.is_override {
            formatter.write_str("override ")?;
        }
        if self.is_external {
            formatter.write_str("extern ")?;
        }
        write!(formatter, "section {};", self.name)
    }
}

impl Display for Alias {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        write!(formatter, "typedef {} {};", self.wanted, self.name)
    }
}

impl Display for Structure {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        write_attributes(formatter, &self.attributes)?;
        write!(formatter, "struct {} {{ ", self.name)?;
        for field in &self.fields {
            write!(formatter, "{field}; ")?;
        }
        formatter.write_str("}")
    }
}

impl Display for Field {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} {}", self.wanted, self.name)
    }
}

/// Write the constants of an `enum`.
///
/// # Arguments
/// * `formatter` - Where to write.
/// * `values` - The constants.
///
/// # Returns
/// Nothing, if everything was written.
///
/// # Errors
/// Fails if the text cannot be written.
pub(super) fn write_enumeration(
    formatter: &mut Formatter<'_>,
    values: &[NamedValue],
) -> fmt::Result {
    formatter.write_str("enum { ")?;
    write_list(formatter, values)?;
    formatter.write_str(" }")
}

impl Display for LevelChange {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        let level = match self.level {
            Level::Error => "error",
            Level::On => "on",
            Level::Off => "off",
            Level::Default => "default",
        };
        let number = self.kind as u16;
        write!(formatter, "#pragma warning(C{number:04}, {level})")
    }
}
