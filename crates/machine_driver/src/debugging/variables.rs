//! Variables of a compiled program, as its source writes them.
//!
//! What the user asks for, such as `balls[2].x` or `*place`, is read from left
//! to right. Each part goes from a place in memory with a type to another one:
//!
//! ```text
//! balls         8100, Ball[3]
//! balls[2]      810A, Ball        2 * 5 bytes further
//! balls[2].x    810B, u8          1 byte further
//! ```
//!
//! At the end, the type says how to read the bytes there.

use emulator::debugger::variables::{
    SourceVariable, VariablePlace, VariableTable, VariableType,
};
use emulator::debugger::{Debugger, StackFrame};

use super::commands::{CommandResult, check_count};
use super::session::Session;

/// How many elements of an array are shown.
const SHOWN_ELEMENTS: u16 = 16;
/// How many characters of a text are shown.
const SHOWN_CHARACTERS: u16 = 32;
/// How deep structs and arrays inside of each other are shown.
const SHOWN_LEVELS: usize = 8;

/// An object is a part of the memory with a type.
#[derive(Clone, Copy)]
struct Object<'a> {
    /// The table with the type.
    table: &'a VariableTable,
    /// Number of the type.
    kind: usize,
    address: u16,
}

/// An object reader reads expressions and values for one stack frame.
pub struct ObjectReader<'a> {
    debugger: &'a Debugger,
    frame: StackFrame,
}

/// Carry out `variables`.
///
/// # Arguments
/// * `session` - The session.
/// * `arguments` - `global` for those that the whole program knows.
///
/// # Returns
/// Text to show, one line for each variable.
///
/// # Errors
/// Fails if the arguments are wrong or no variable is known.
pub fn show_variables(
    session: &mut Session,
    arguments: &[&str],
) -> CommandResult {
    check_count(arguments, 0, 1)?;
    let is_global = match arguments.first() {
        None => false,
        Some(&"global") => true,
        Some(text) => {
            let message = format!("{text} is not global; print shows one");
            return Err(message.into());
        }
    };
    let reader = ObjectReader::new(session.debugger, session.frame);
    let variables = if is_global {
        reader.list_globals()
    } else {
        reader.list_locals()
    };
    if variables.is_empty() {
        let hint = if is_global {
            "no global variables are known"
        } else {
            "no local variables are known here"
        };
        return Err(hint.into());
    }
    let lines = variables
        .iter()
        .map(|(name, kind, value)| format!("{kind} {name} = {value}\n"));
    Ok(lines.collect())
}

/// Carry out `print`.
///
/// # Arguments
/// * `session` - The session.
/// * `arguments` - An expression, which can contain spaces.
///
/// # Returns
/// Text to show.
///
/// # Errors
/// Fails if the expression is wrong or a variable is not known here.
pub fn print_value(session: &mut Session, arguments: &[&str]) -> CommandResult {
    check_count(arguments, 1, usize::MAX)?;
    let text = arguments.join(" ");
    let reader = ObjectReader::new(session.debugger, session.frame);
    let value = reader.read_expression(&text)?;
    Ok(format!("{value}\n"))
}

impl<'a> ObjectReader<'a> {
    /// Create a reader.
    ///
    /// # Arguments
    /// * `debugger` - The debugger.
    /// * `number` - Number of the frame, 0 for the current routine.
    ///
    /// # Returns
    /// The reader.
    pub fn new(debugger: &'a Debugger, number: usize) -> Self {
        let mut frames = debugger.list_frames();
        // The current routine always has a frame.
        let number = number.min(frames.len() - 1);
        let frame = frames.swap_remove(number);
        Self { debugger, frame }
    }

    /// List the variables of the routine that are known at its place.
    ///
    /// # Returns
    /// Name, type and value of each.
    pub fn list_locals(&self) -> Vec<(String, String, String)> {
        let tables = self.list_tables().into_iter();
        let variables = tables.flat_map(|table| {
            let locals = table.list_locals(self.frame.address);
            locals.into_iter().map(move |variable| (table, variable))
        });
        variables
            .map(|(t, v)| self.describe_variable(t, v))
            .collect()
    }

    /// List the variables that the whole program knows.
    ///
    /// # Returns
    /// Name, type and value of each.
    pub fn list_globals(&self) -> Vec<(String, String, String)> {
        let tables = self.list_tables().into_iter();
        let variables = tables.flat_map(|table| {
            let globals = table.list_globals();
            globals.into_iter().map(move |variable| (table, variable))
        });
        variables
            .map(|(t, v)| self.describe_variable(t, v))
            .collect()
    }

    /// Get the value of an expression.
    ///
    /// # Arguments
    /// * `text` - A variable with `*`, `[...]`, `.` and `->` as in the source.
    ///
    /// # Returns
    /// The value as the user sees it.
    ///
    /// # Errors
    /// Fails if this is something else, or a name is not known here.
    pub fn read_expression(&self, text: &str) -> Result<String, String> {
        let mut rest = text;
        let object = self.read_object(&mut rest, 0)?;
        match rest.trim() {
            "" => Ok(self.format_object(object, 0)),
            rest => Err(format!("{rest} is not expected here")),
        }
    }

    /// List the tables with variables, that of the current code first.
    ///
    /// # Returns
    /// The tables.
    fn list_tables(&self) -> Vec<&'a VariableTable> {
        let symbols = &self.debugger.symbols;
        symbols.list_variable_tables(self.frame.address)
    }

    /// Describe a variable.
    ///
    /// # Arguments
    /// * `table` - The table with its type.
    /// * `variable` - The variable.
    ///
    /// # Returns
    /// Name, type and value.
    fn describe_variable(
        &self,
        table: &'a VariableTable,
        variable: &SourceVariable,
    ) -> (String, String, String) {
        let object = self.locate_variable(table, variable);
        (
            variable.name.clone(),
            table.describe_type(variable.kind),
            self.format_object(object, 0),
        )
    }

    /// Find out where a variable is in memory.
    ///
    /// # Arguments
    /// * `table` - The table with its type.
    /// * `variable` - The variable.
    ///
    /// # Returns
    /// The object.
    fn locate_variable(
        &self,
        table: &'a VariableTable,
        variable: &SourceVariable,
    ) -> Object<'a> {
        let base = self.frame.registers.ix;
        let address = match variable.place {
            VariablePlace::Address(address) => address,
            VariablePlace::Frame(distance) => {
                base.wrapping_add_signed(distance)
            }
            VariablePlace::Reference(distance) => {
                self.read_word(base.wrapping_add_signed(distance))
            }
        };
        Object {
            table,
            kind: variable.kind,
            address,
        }
    }

    /// Read a part of an expression: signs in front, a name or brackets, and
    /// what stands behind it.
    ///
    /// # Arguments
    /// * `rest` - The text from here on. What was read is taken away.
    /// * `level` - In how many brackets this is.
    ///
    /// # Returns
    /// The object.
    ///
    /// # Errors
    /// Fails if this is no expression.
    fn read_object(
        &self,
        rest: &mut &str,
        level: usize,
    ) -> Result<Object<'a>, String> {
        if level > SHOWN_LEVELS {
            return Err("there are too many brackets".into());
        }
        let mut stars = 0;
        while take_sign(rest, "*") {
            stars += 1;
        }
        let mut object = if take_sign(rest, "(") {
            let object = self.read_object(rest, level + 1)?;
            take_needed_sign(rest, ")")?;
            object
        } else {
            let name = take_name(rest)?;
            self.find_variable(name)?
        };
        loop {
            object = if take_sign(rest, "[") {
                let index = self.read_index(rest, level + 1)?;
                take_needed_sign(rest, "]")?;
                self.go_to_element(object, index)?
            } else if take_sign(rest, "->") {
                let target = self.go_to_element(object, 0)?;
                find_field(target, take_name(rest)?)?
            } else if take_sign(rest, ".") {
                find_field(object, take_name(rest)?)?
            } else {
                break;
            };
        }
        // What stands behind a name is stronger than a star in front of it.
        for _ in 0..stars {
            object = self.go_to_element(object, 0)?;
        }
        Ok(object)
    }

    /// Read the index of an element.
    ///
    /// # Arguments
    /// * `rest` - The text from here on. What was read is taken away.
    /// * `level` - In how many brackets this is.
    ///
    /// # Returns
    /// The number.
    ///
    /// # Errors
    /// Fails if this is neither a number nor a variable with one.
    fn read_index(&self, rest: &mut &str, level: usize) -> Result<i32, String> {
        let is_negative = take_sign(rest, "-");
        let text = rest.trim_start();
        if !text.starts_with(|sign: char| sign.is_ascii_digit()) {
            if is_negative {
                return Err("only a number can follow a -".into());
            }
            let object = self.read_object(rest, level)?;
            return self.read_number(object).ok_or_else(|| {
                let kind = object.table.describe_type(object.kind);
                format!("a {kind} cannot be an index")
            });
        }
        let word = take_name(rest)?;
        // As in the source, and not as in the other commands.
        let number = match word.strip_prefix("0x") {
            Some(digits) => u16::from_str_radix(digits, 16),
            None => word.parse(),
        };
        let number = number.map_err(|_| format!("{word} is not an index"))?;
        let number = i32::from(number);
        Ok(if is_negative { -number } else { number })
    }

    /// Find a variable that is known here.
    ///
    /// # Arguments
    /// * `name` - Its name.
    ///
    /// # Returns
    /// The variable. A local one hides a global one.
    ///
    /// # Errors
    /// Fails if there is none.
    fn find_variable(&self, name: &str) -> Result<Object<'a>, String> {
        let tables = self.list_tables();
        let locals = tables.iter().map(|table| {
            let locals = table.list_locals(self.frame.address);
            (*table, locals)
        });
        let globals = tables.iter().map(|t| (*t, t.list_globals()));
        for (table, variables) in locals.chain(globals) {
            let mut variables = variables.into_iter();
            if let Some(found) = variables.find(|v| v.name == name) {
                return Ok(self.locate_variable(table, found));
            }
        }
        Err(format!("no variable {name} is known here"))
    }

    /// Go from an array or a pointer to an element.
    ///
    /// # Arguments
    /// * `object` - The array or pointer.
    /// * `index` - Which element.
    ///
    /// # Returns
    /// The element.
    ///
    /// # Errors
    /// Fails if this has no elements, or not so many.
    fn go_to_element(
        &self,
        object: Object<'a>,
        index: i32,
    ) -> Result<Object<'a>, String> {
        let table = object.table;
        let (kind, start) = match table.get_type(object.kind) {
            Some(VariableType::Array(element, count)) => {
                if *count > 0 && !(0..i32::from(*count)).contains(&index) {
                    let last = count - 1;
                    return Err(format!(
                        "there is no element {index}, only 0 to {last}"
                    ));
                }
                (*element, object.address)
            }
            Some(VariableType::Pointer(target)) => {
                (*target, self.read_word(object.address))
            }
            _ => {
                let kind = table.describe_type(object.kind);
                return Err(format!("a {kind} is no pointer and no array"));
            }
        };
        if table.get_size(kind) == 0 {
            return Err("nobody knows what is there".into());
        }
        // The lower 16 bits are right for negative numbers, too.
        let distance = (index as u16).wrapping_mul(table.get_size(kind));
        Ok(Object {
            table,
            kind,
            address: start.wrapping_add(distance),
        })
    }

    /// Read an object that is a number.
    ///
    /// # Arguments
    /// * `object` - The object.
    ///
    /// # Returns
    /// The number, or nothing if it is something else.
    fn read_number(&self, object: Object) -> Option<i32> {
        let Some(VariableType::Number {
            size, is_signed, ..
        }) = object.table.get_type(object.kind)
        else {
            return None;
        };
        let byte = self.read_byte(object.address);
        let word = self.read_word(object.address);
        Some(match (size, is_signed) {
            (1, false) => byte.into(),
            (1, true) => byte.cast_signed().into(),
            (_, false) => word.into(),
            (_, true) => word.cast_signed().into(),
        })
    }

    /// Read a byte from memory.
    ///
    /// # Arguments
    /// * `address` - Its address.
    ///
    /// # Returns
    /// The byte.
    fn read_byte(&self, address: u16) -> u8 {
        self.debugger.get_machine().peek_memory(address)
    }

    /// Read a word from memory.
    ///
    /// # Arguments
    /// * `address` - Its address.
    ///
    /// # Returns
    /// The word.
    fn read_word(&self, address: u16) -> u16 {
        let high = self.read_byte(address.wrapping_add(1));
        u16::from_le_bytes([self.read_byte(address), high])
    }

    /// Format the value of an object.
    ///
    /// # Arguments
    /// * `object` - The object.
    /// * `level` - In how many others it is.
    ///
    /// # Returns
    /// The value, much as the source would write it.
    fn format_object(&self, object: Object, level: usize) -> String {
        let table = object.table;
        let address = object.address;
        let Some(kind) = table.get_type(object.kind) else {
            return "?".to_string();
        };
        if level > SHOWN_LEVELS {
            return "...".to_string();
        }
        match kind {
            VariableType::Number { size, .. } => {
                let number = self.read_number(object).unwrap_or_default();
                if level > 0 {
                    number.to_string()
                } else if *size == 1 {
                    format!("{number} (0x{:02X})", self.read_byte(address))
                } else {
                    format!("{number} (0x{:04X})", self.read_word(address))
                }
            }
            VariableType::Truth => match self.read_byte(address) {
                0 => "false".to_string(),
                1 => "true".to_string(),
                byte => format!("true ({byte})"),
            },
            VariableType::Character => {
                let byte = self.read_byte(address);
                match byte {
                    b' '..=b'~' => format!("'{}' ({byte})", char::from(byte)),
                    _ => format!("({byte})"),
                }
            }
            VariableType::Void => "nothing".to_string(),
            VariableType::Function => self.format_address(address),
            VariableType::Pointer(target) => {
                let shown = self.format_address(address);
                let start = self.read_word(address);
                match table.get_type(*target) {
                    Some(VariableType::Character) if start != 0 => {
                        format!("{shown} {}", self.format_text(start, None))
                    }
                    _ => shown,
                }
            }
            VariableType::Array(element, count) => {
                let element = *element;
                if *count > 0
                    && table.get_type(element) == Some(&VariableType::Character)
                {
                    return self.format_text(address, Some(*count));
                }
                let size = table.get_size(element);
                let shown = (*count).min(SHOWN_ELEMENTS);
                let elements = (0..shown).map(|index| {
                    let distance = index.wrapping_mul(size);
                    let element = Object {
                        table,
                        kind: element,
                        address: address.wrapping_add(distance),
                    };
                    self.format_object(element, level + 1)
                });
                let mut elements: Vec<_> = elements.collect();
                if *count == 0 {
                    return format!("at 0x{address:04X}");
                }
                if shown < *count {
                    elements.push(format!("... {count} in all"));
                }
                format!("{{ {} }}", elements.join(", "))
            }
            VariableType::Structure { fields, .. } => {
                let fields = fields.iter().map(|field| {
                    let part = Object {
                        table,
                        kind: field.kind,
                        address: address.wrapping_add(field.offset),
                    };
                    let value = self.format_object(part, level + 1);
                    format!("{} = {value}", field.name)
                });
                let fields: Vec<_> = fields.collect();
                format!("{{ {} }}", fields.join(", "))
            }
        }
    }

    /// Format an address that is stored somewhere.
    ///
    /// # Arguments
    /// * `address` - Where it is stored.
    ///
    /// # Returns
    /// The number, with the name of what is there if it is known.
    fn format_address(&self, address: u16) -> String {
        let value = self.read_word(address);
        match self.debugger.symbols.describe_address(value) {
            Some(name) if value != 0 => format!("0x{value:04X} {name}"),
            _ => format!("0x{value:04X}"),
        }
    }

    /// Format a text.
    ///
    /// # Arguments
    /// * `address` - Its first character.
    /// * `size` - How many it can have, if this is known. It also ends with
    ///   a 0.
    ///
    /// # Returns
    /// The text in quotes, with `...` behind it if it is longer.
    fn format_text(&self, address: u16, size: Option<u16>) -> String {
        let limit = size.unwrap_or(u16::MAX);
        let mut text = String::new();
        for index in 0..limit {
            let byte = self.read_byte(address.wrapping_add(index));
            match byte {
                0 => break,
                _ if index == SHOWN_CHARACTERS => {
                    return format!("\"{text}\"...");
                }
                b'\r' => text += "\\n",
                b'"' | b'\\' => {
                    text.push('\\');
                    text.push(char::from(byte));
                }
                b' '..=b'~' => text.push(char::from(byte)),
                _ => text += &format!("\\x{byte:02X}"),
            }
        }
        format!("\"{text}\"")
    }
}

/// Find a field of a struct.
///
/// # Arguments
/// * `object` - The struct.
/// * `name` - Name of the field.
///
/// # Returns
/// The field.
///
/// # Errors
/// Fails if this is no struct, or if it has no such field.
fn find_field<'a>(
    object: Object<'a>,
    name: &str,
) -> Result<Object<'a>, String> {
    let table = object.table;
    let kind = table.describe_type(object.kind);
    let fields = match table.get_type(object.kind) {
        Some(VariableType::Structure { fields, .. }) => fields,
        Some(VariableType::Pointer(_)) => {
            return Err(format!("a {kind} is a pointer, use ->{name}"));
        }
        _ => return Err(format!("a {kind} is no struct")),
    };
    let field = fields.iter().find(|field| field.name == name);
    let field = field.ok_or_else(|| format!("{kind} has no field {name}"))?;
    Ok(Object {
        table,
        kind: field.kind,
        address: object.address.wrapping_add(field.offset),
    })
}

/// Take a sign from the beginning of a text.
///
/// # Arguments
/// * `rest` - The text. The sign and spaces before it are taken away.
/// * `sign` - The sign.
///
/// # Returns
/// False if something else is there.
fn take_sign(rest: &mut &str, sign: &str) -> bool {
    let found = rest.trim_start().strip_prefix(sign);
    *rest = found.unwrap_or(rest);
    found.is_some()
}

/// Take a sign that has to be there.
///
/// # Arguments
/// * `rest` - The text. The sign is taken away.
/// * `sign` - The sign.
///
/// # Errors
/// Fails if something else is there.
fn take_needed_sign(rest: &mut &str, sign: &str) -> Result<(), String> {
    if take_sign(rest, sign) {
        return Ok(());
    }
    Err(format!("{sign} is missing"))
}

/// Take a name or a number from the beginning of a text.
///
/// # Arguments
/// * `rest` - The text. The name is taken away.
///
/// # Returns
/// The name.
///
/// # Errors
/// Fails if there is none.
fn take_name<'a>(rest: &mut &'a str) -> Result<&'a str, String> {
    let text = rest.trim_start();
    let is_other = |sign: char| !sign.is_ascii_alphanumeric() && sign != '_';
    let end = text.find(is_other).unwrap_or(text.len());
    if end == 0 {
        return Err("a variable is missing".into());
    }
    let (name, others) = text.split_at(end);
    *rest = others;
    Ok(name)
}

#[cfg(test)]
#[path = "../../tests/unit/debugging/test_variables.rs"]
mod tests;
