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

use std::ops::Range;

use zedex::text::{ESCAPE_RULE, read_escape, write_escaped};

use super::commands::{CommandResult, check_count};
use super::session::Session;
use crate::debug::registers::find_register;
use crate::debug::variables::{
    SourceVariable, VariableField, VariablePlace, VariableTable, VariableType,
};
use crate::debug::{Debugger, StackFrame};
use crate::target::get_frame_pointer;

/// How many elements of an array are shown.
const SHOWN_ELEMENTS: u16 = 16;
/// How many characters of a text are shown.
const SHOWN_CHARACTERS: u16 = 32;
/// How deep structs and arrays inside of each other are shown.
const SHOWN_LEVELS: usize = 8;

/// An object is a part of the memory with a type.
///
/// It keeps its meaning for the same stack frame until the machine runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Object {
    /// The table with the type, by its place in the list of the reader.
    table: usize,
    /// Number of the type.
    kind: usize,
    address: u16,
    /// How many characters a string has space for, if its type leaves it open.
    size: Option<u16>,
}

/// An object part is something that an editor shows in a line of its own: a
/// variable, or a field or element of one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObjectPart {
    /// What stands in the line, such as `x` or `[2]`.
    pub name: String,
    /// How the source writes it, such as `balls[2].x`.
    pub expression: String,
    /// Where it is.
    pub object: Object,
}

/// An object reader reads expressions and values for one stack frame.
pub struct ObjectReader<'a> {
    debugger: &'a Debugger,
    frame: StackFrame,
    /// Types and variables, those of the current code first.
    tables: Vec<&'a VariableTable>,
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
    let lines = variables.iter().map(|variable| {
        let kind = reader.describe_type(variable.object);
        let value = reader.format_value(variable.object);
        format!("{kind} {} = {value}\n", variable.name)
    });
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
    let value = reader.format_value(reader.find_object(&text)?);
    Ok(format!("{value}\n"))
}

/// Carry out `set` for a variable.
///
/// # Arguments
/// * `session` - The session.
/// * `text` - What to change. In code from a compiler, a variable comes before
///   a register with the same name.
/// * `value` - The new value.
///
/// # Returns
/// Text to show, or nothing if this is no variable.
///
/// # Errors
/// Fails if it cannot be changed or cannot have this value.
pub fn change_variable(
    session: &mut Session,
    text: &str,
    value: &str,
) -> Result<Option<String>, String> {
    let reader = ObjectReader::new(session.debugger, session.frame);
    if !reader.is_meant(text) {
        return Ok(None);
    }
    let object = reader.find_object(text)?;
    let shown = write_object(session.debugger, session.frame, object, value)?;
    Ok(Some(format!("{text} = {shown}\n")))
}

/// Change an object in memory.
///
/// # Arguments
/// * `debugger` - The debugger.
/// * `frame` - Number of the stack frame for which the object was found.
/// * `object` - The object.
/// * `text` - The new value as in the source: `10`, `0x0A`, `'A'`, `true` or
///   `"Moon"`. For a pointer, it can be a name. Except for a string, only the
///   first word counts, because users edit a text such as `5 (0x05)`.
///
/// # Returns
/// The new value as the user sees it.
///
/// # Errors
/// Fails if the object cannot have this value.
pub fn write_object(
    debugger: &mut Debugger,
    frame: usize,
    object: Object,
    text: &str,
) -> Result<String, String> {
    let bytes =
        ObjectReader::new(debugger, frame).encode_value(object, text)?;
    for (index, byte) in bytes.into_iter().enumerate() {
        let address = object.address.wrapping_add(index as u16);
        if !debugger.get_machine_mut().poke_memory(address, byte) {
            return Err(format!("there is no memory at 0x{address:04X}"));
        }
    }
    Ok(ObjectReader::new(debugger, frame).format_value(object))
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
        let view = debugger.get_earlier_view(frame.layout);
        let location = view.locate(frame.address);
        let tables = debugger.symbols.list_variable_tables(location);
        Self {
            debugger,
            frame,
            tables,
        }
    }

    /// Check whether the routine stands in code from a compiler.
    ///
    /// # Returns
    /// True if the user sees its source and not the assembly.
    pub fn is_compiled(&self) -> bool {
        let view = self.debugger.get_earlier_view(self.frame.layout);
        view.symbols.is_compiled(view.locate(self.frame.address))
    }

    /// Check whether an expression is about a variable and not a register.
    ///
    /// # Arguments
    /// * `text` - The expression.
    ///
    /// # Returns
    /// True if it begins with a variable that is known here. In assembly, a
    /// register with the same name comes first.
    pub fn is_meant(&self, text: &str) -> bool {
        let mut rest = text.trim_start_matches(['*', '(', ' ']);
        let Ok(name) = take_name(&mut rest) else {
            return false;
        };
        let is_register = || find_register(name).is_some();
        self.find_variable(name).is_ok()
            && (self.is_compiled() || !is_register())
    }

    /// List the variables of the routine that are known at its place.
    ///
    /// # Returns
    /// The variables.
    pub fn list_locals(&self) -> Vec<ObjectPart> {
        self.list_variables(|table| table.list_locals(self.frame.address))
    }

    /// List the variables that the whole program knows.
    ///
    /// # Returns
    /// The variables.
    pub fn list_globals(&self) -> Vec<ObjectPart> {
        self.list_variables(VariableTable::list_globals)
    }

    /// List variables of all programs.
    ///
    /// # Arguments
    /// * `list` - Lists those of one program.
    ///
    /// # Returns
    /// The variables.
    fn list_variables<'t>(
        &'t self,
        list: impl Fn(&'t VariableTable) -> Vec<&'t SourceVariable>,
    ) -> Vec<ObjectPart> {
        let mut parts = Vec::new();
        for (number, table) in self.tables.iter().enumerate() {
            let variables = list(table).into_iter();
            let variables = variables.filter(|v| v.is_in_source());
            parts.extend(variables.map(|variable| ObjectPart {
                name: variable.name.clone(),
                expression: variable.name.clone(),
                object: self.locate_variable(number, variable),
            }));
        }
        parts
    }

    /// Find what an expression means.
    ///
    /// # Arguments
    /// * `text` - A variable with `*`, `[...]`, `.` and `->` as in the source.
    ///
    /// # Returns
    /// The object.
    ///
    /// # Errors
    /// Fails if this is something else, or a name is not known here.
    pub fn find_object(&self, text: &str) -> Result<Object, String> {
        let mut rest = text;
        let object = self.read_object(&mut rest, 0)?;
        match rest.trim() {
            "" => Ok(object),
            rest => Err(format!("{rest} is not expected here")),
        }
    }

    /// Format the value of an object.
    ///
    /// # Arguments
    /// * `object` - The object.
    ///
    /// # Returns
    /// The value, much as the source would write it.
    pub fn format_value(&self, object: Object) -> String {
        self.format_object(object, 0)
    }

    /// Describe the type of an object.
    ///
    /// # Arguments
    /// * `object` - The object.
    ///
    /// # Returns
    /// The type as the source writes it. A parameter `str` also shows the size
    /// that it has in this call, as `str[20]`.
    pub fn describe_type(&self, object: Object) -> String {
        let name = self.tables[object.table].describe_type(object.kind);
        match object.size {
            Some(size) => format!("{name}[{size}]"),
            None => name,
        }
    }

    /// Count the elements of an array or the characters of a string.
    ///
    /// # Arguments
    /// * `object` - The object.
    ///
    /// # Returns
    /// Their number, or nothing if this is something else or nobody knows it.
    pub fn count_elements(&self, object: Object) -> Option<usize> {
        match self.get_type(object) {
            Some(
                VariableType::Array(_, count) | VariableType::String(_, count),
            ) if *count > 0 => Some(usize::from(*count)),
            _ => object.size.map(usize::from),
        }
    }

    /// List what an object consists of.
    ///
    /// # Arguments
    /// * `object` - The object.
    /// * `expression` - How the source writes it.
    /// * `elements` - Which elements of an array are wanted.
    ///
    /// # Returns
    /// The elements of an array, the characters of a string, the fields of a
    /// struct, or what a pointer points to. For a pointer to a struct, these
    /// are the fields at once.
    pub fn list_parts(
        &self,
        object: Object,
        expression: &str,
        elements: Range<usize>,
    ) -> Vec<ObjectPart> {
        // A star in front is weaker than what comes behind.
        let start = match expression.starts_with('*') {
            true => format!("({expression})"),
            false => expression.to_string(),
        };
        match self.get_type(object) {
            Some(VariableType::Array(..) | VariableType::String(..)) => {
                let count = self.count_elements(object).unwrap_or(0);
                let wanted = elements.start..elements.end.min(count);
                let parts = wanted.filter_map(|index| {
                    let element = self.go_to_element(object, index as i32);
                    Some(ObjectPart {
                        name: format!("[{index}]"),
                        expression: format!("{start}[{index}]"),
                        object: element.ok()?,
                    })
                });
                parts.collect()
            }
            Some(VariableType::Structure { .. }) => {
                self.list_fields(object, &format!("{start}."))
            }
            // Nothing useful is at address 0.
            Some(VariableType::Pointer(_) | VariableType::StringAddress(_))
                if self.read_word(object.address) != 0 =>
            {
                let Ok(target) = self.go_to_element(object, 0) else {
                    return Vec::new();
                };
                let fields = self.list_fields(target, &format!("{start}->"));
                if !fields.is_empty() {
                    return fields;
                }
                let name = format!("*{expression}");
                vec![ObjectPart {
                    name: name.clone(),
                    expression: name,
                    object: target,
                }]
            }
            _ => Vec::new(),
        }
    }

    /// List the fields of a struct.
    ///
    /// # Arguments
    /// * `object` - The object.
    /// * `start` - What stands in front of the name of a field.
    ///
    /// # Returns
    /// The fields, none if this is no struct.
    fn list_fields(&self, object: Object, start: &str) -> Vec<ObjectPart> {
        let Some(VariableType::Structure { fields, .. }) =
            self.get_type(object)
        else {
            return Vec::new();
        };
        let parts = fields.iter().map(|field| ObjectPart {
            name: field.name.clone(),
            expression: format!("{start}{}", field.name),
            object: select_field(object, field),
        });
        parts.collect()
    }

    /// Get the type of an object.
    ///
    /// # Arguments
    /// * `object` - The object.
    ///
    /// # Returns
    /// The type, or nothing if the debug file does not explain it.
    fn get_type(&self, object: Object) -> Option<&'a VariableType> {
        self.tables[object.table].get_type(object.kind)
    }

    /// Turn a new value into bytes.
    ///
    /// # Arguments
    /// * `object` - What gets the value.
    /// * `text` - The value, as for `write_object`.
    ///
    /// # Returns
    /// The bytes.
    ///
    /// # Errors
    /// Fails if the object cannot have this value.
    fn encode_value(
        &self,
        object: Object,
        text: &str,
    ) -> Result<Vec<u8>, String> {
        let name = self.describe_type(object);
        if let Some(VariableType::String(..)) = self.get_type(object) {
            return self.encode_string(object, text);
        }
        let word = read_character(text, self.get_line_end()).map_or_else(
            || {
                text.split_whitespace()
                    .next()
                    .unwrap_or_default()
                    .to_string()
            },
            |character| character.to_string(),
        );
        let number = parse_source_number(&word);
        let (number, range) = match self.get_type(object) {
            Some(VariableType::Number {
                size, is_signed, ..
            }) => {
                let limit = 1 << (8 * size);
                let range = match is_signed {
                    true => -limit / 2..limit / 2,
                    false => 0..limit,
                };
                (number, range)
            }
            Some(VariableType::Character) => (number, 0..0x100),
            Some(VariableType::Truth) => {
                let number = match &*word {
                    "true" => Some(1),
                    "false" => Some(0),
                    _ => number,
                };
                (number, 0..2)
            }
            Some(
                VariableType::Pointer(_)
                | VariableType::StringAddress(_)
                | VariableType::Function,
            ) => {
                // The user has edited what is only shown behind the address.
                let shown = self.format_value(object);
                let characters = find_quoted(text);
                if characters.is_some() && characters != find_quoted(&shown) {
                    let message = "only the address can be changed here, not \
                                   the characters behind it";
                    return Err(message.into());
                }
                let symbols = &self.debugger.symbols;
                let number = number.or_else(|| symbols.find_value(&word));
                (number, 0..0x10000)
            }
            _ => return Err(format!("a {name} cannot be changed as a whole")),
        };
        let number =
            number.ok_or_else(|| format!("{word} is no value for a {name}"))?;
        if !range.contains(&number) {
            return Err(format!("{word} does not fit into a {name}"));
        }
        let size = self.tables[object.table].get_size(object.kind);
        // The lower bytes are right for negative numbers, too.
        Ok(number.to_le_bytes()[..usize::from(size)].to_vec())
    }

    /// Turn a new string into bytes.
    ///
    /// # Arguments
    /// * `object` - The string that gets the value.
    /// * `text` - The value in quotes.
    ///
    /// # Returns
    /// The characters and the 0 behind them.
    ///
    /// # Errors
    /// Fails if this is no string or there is not enough space for it.
    fn encode_string(
        &self,
        object: Object,
        text: &str,
    ) -> Result<Vec<u8>, String> {
        let text = text.trim();
        let name = self.describe_type(object);
        let mut bytes = read_string(text, self.get_line_end())
            .map_err(|problem| format!("{text} is no {name}: {problem}"))?;
        bytes.push(0);
        let space = self.count_elements(object);
        let space = space.ok_or("nobody knows how much space is there")?;
        if bytes.len() > space {
            let size = bytes.len();
            return Err(format!(
                "{text} needs {size} bytes with the 0 at its end, but a \
                 {name} has {space}"
            ));
        }
        Ok(bytes)
    }

    /// Find out where a variable is in memory.
    ///
    /// # Arguments
    /// * `table` - Place of the table in the list.
    /// * `variable` - The variable.
    ///
    /// # Returns
    /// The object.
    fn locate_variable(
        &self,
        table: usize,
        variable: &SourceVariable,
    ) -> Object {
        let base = get_frame_pointer(&self.frame.registers);
        let address = match variable.place {
            VariablePlace::Address(address) => address,
            VariablePlace::Frame(distance) => {
                base.wrapping_add_signed(distance)
            }
            VariablePlace::Reference(distance) => {
                self.read_word(base.wrapping_add_signed(distance))
            }
        };
        let object = Object {
            table,
            kind: variable.kind,
            address,
            size: None,
        };
        let is_open =
            matches!(self.get_type(object), Some(VariableType::String(_, 0)));
        Object {
            size: is_open.then(|| self.read_size(table, variable)).flatten(),
            ..object
        }
    }

    /// Read how long a string can be whose size travels with it.
    ///
    /// # Arguments
    /// * `table` - Place of the table in the list.
    /// * `variable` - The string.
    ///
    /// # Returns
    /// How many characters it has space for, with the 0 at its end. Nothing if
    /// the debug file does not say where the size is.
    fn read_size(
        &self,
        table: usize,
        variable: &SourceVariable,
    ) -> Option<u16> {
        let name = variable.name_size();
        let locals = self.tables[table].list_locals(self.frame.address);
        let size = locals.into_iter().find(|local| local.name == name)?;
        let size = self.read_number(self.locate_variable(table, size))?;
        u16::try_from(size).ok()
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
    ) -> Result<Object, String> {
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
                self.find_field(target, take_name(rest)?)?
            } else if take_sign(rest, ".") {
                self.find_field(object, take_name(rest)?)?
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
                let kind = self.describe_type(object);
                format!("a {kind} cannot be an index")
            });
        }
        let word = take_name(rest)?;
        let number = parse_source_number(word)
            .ok_or_else(|| format!("{word} is not an index"))?;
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
    fn find_variable(&self, name: &str) -> Result<Object, String> {
        let locals = self
            .tables
            .iter()
            .map(|table| table.list_locals(self.frame.address));
        let globals = self.tables.iter().map(|table| table.list_globals());
        for (table, variables) in locals.enumerate().chain(globals.enumerate())
        {
            let mut variables = variables.into_iter();
            if let Some(found) = variables.find(|v| v.name == name) {
                return Ok(self.locate_variable(table, found));
            }
        }
        Err(format!("no variable {name} is known here"))
    }

    /// Go from an array, a string or a pointer to an element.
    ///
    /// # Arguments
    /// * `object` - The array, string or pointer.
    /// * `index` - Which element.
    ///
    /// # Returns
    /// The element.
    ///
    /// # Errors
    /// Fails if this has no elements, or not so many.
    fn go_to_element(
        &self,
        object: Object,
        index: i32,
    ) -> Result<Object, String> {
        let table = self.tables[object.table];
        let (kind, start) = match table.get_type(object.kind) {
            Some(
                VariableType::Array(element, _)
                | VariableType::String(element, _),
            ) => {
                let count = self.count_elements(object);
                let is_there = |count| {
                    usize::try_from(index).is_ok_and(|index| index < count)
                };
                if !count.is_none_or(is_there) {
                    let last = count.unwrap_or(0).saturating_sub(1);
                    return Err(format!(
                        "there is no element {index}, only 0 to {last}"
                    ));
                }
                (*element, object.address)
            }
            Some(
                VariableType::Pointer(target)
                | VariableType::StringAddress(target),
            ) => (*target, self.read_word(object.address)),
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
            table: object.table,
            kind,
            address: start.wrapping_add(distance),
            size: None,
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
        }) = self.get_type(object)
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
    fn find_field(&self, object: Object, name: &str) -> Result<Object, String> {
        let kind = self.describe_type(object);
        let fields = match self.get_type(object) {
            Some(VariableType::Structure { fields, .. }) => fields,
            Some(VariableType::Pointer(_)) => {
                return Err(format!("a {kind} is a pointer, use ->{name}"));
            }
            _ => return Err(format!("a {kind} is no struct")),
        };
        let field = fields.iter().find(|field| field.name == name);
        let field =
            field.ok_or_else(|| format!("{kind} has no field {name}"))?;
        Ok(select_field(object, field))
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
        let table = self.tables[object.table];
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
            VariableType::String(..) => {
                let count = self.count_elements(object);
                // Every size came from 16 bits.
                self.format_text(address, count.map(|count| count as u16))
            }
            VariableType::Pointer(target)
            | VariableType::StringAddress(target) => {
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
                        kind: element,
                        address: address.wrapping_add(distance),
                        size: None,
                        ..object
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
                    let part = select_field(object, field);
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
        match self.debugger.get_view().describe_address(value) {
            Some(name) if value != 0 => format!("0x{value:04X} {name}"),
            _ => format!("0x{value:04X}"),
        }
    }

    /// Get the character that is shown as `\n`.
    ///
    /// # Returns
    /// Its code. It depends on the software of the machine.
    fn get_line_end(&self) -> u8 {
        self.debugger.get_machine().get_line_end()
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
        let line_end = self.get_line_end();
        let mut text = String::new();
        for index in 0..limit {
            let byte = self.read_byte(address.wrapping_add(index));
            match byte {
                0 => break,
                _ if index == SHOWN_CHARACTERS => {
                    return format!("\"{text}\"...");
                }
                _ => text += &write_escaped(&[byte], b"\"", line_end),
            }
        }
        format!("\"{text}\"")
    }
}

/// Go from a struct to one of its fields.
///
/// # Arguments
/// * `object` - The struct.
/// * `field` - The field.
///
/// # Returns
/// The field as an object.
fn select_field(object: Object, field: &VariableField) -> Object {
    Object {
        kind: field.kind,
        address: object.address.wrapping_add(field.offset),
        size: None,
        ..object
    }
}

/// Read a character in quotes.
///
/// # Arguments
/// * `text` - The text, such as `'A' (65)`.
/// * `line_end` - The character for `\n`.
///
/// # Returns
/// Its code, or nothing if this is something else.
fn read_character(text: &str, line_end: u8) -> Option<u8> {
    let mut rest = text.trim().strip_prefix('\'')?;
    let code = take_character(&mut rest, line_end).ok()?;
    rest.starts_with('\'').then_some(code)
}

/// Read a string in quotes.
///
/// # Arguments
/// * `text` - The text, such as `"Moon"`.
/// * `line_end` - The character for `\n`.
///
/// # Returns
/// The characters, without a 0 at the end.
///
/// # Errors
/// Fails with a reason if this is something else, or more than that.
fn read_string(text: &str, line_end: u8) -> Result<Vec<u8>, String> {
    let mut rest = text.strip_prefix('"').ok_or("it has to be in quotes")?;
    let mut characters = Vec::new();
    while !rest.starts_with('"') {
        match take_character(&mut rest, line_end)? {
            0 => return Err("a 0 would end it".into()),
            character => characters.push(character),
        }
    }
    match &rest[1..] {
        "" => Ok(characters),
        "..." => Err("it was not shown to its end, so the rest would be \
                      lost; without the ... it is accepted"
            .into()),
        rest => Err(format!("{} is not expected here", rest.trim())),
    }
}

/// Take a character from a text in quotes.
///
/// # Arguments
/// * `rest` - The text from here on. The character is taken away.
/// * `line_end` - The character for `\n`.
///
/// # Returns
/// Its code.
///
/// # Errors
/// Fails with a reason if the source could not have it.
fn take_character(rest: &mut &str, line_end: u8) -> Result<u8, String> {
    let sign = rest
        .chars()
        .next()
        .ok_or("the quote at its end is missing")?;
    let (code, size) = match u8::try_from(sign) {
        // The source has no such character, but a variable can have it.
        Ok(b'\\') if rest.starts_with("\\0") => (0, 2),
        Ok(b'\\') => {
            read_escape(rest.as_bytes(), line_end).ok_or(ESCAPE_RULE)?
        }
        Ok(code) if code.is_ascii() => (code, 1),
        _ => return Err(format!("{sign} is not ASCII, use \\x and its code")),
    };
    *rest = &rest[size..];
    Ok(code)
}

/// Find the characters that are shown behind an address.
///
/// # Arguments
/// * `text` - The text, such as `0x8260 string_1 "x"`.
///
/// # Returns
/// Everything from the first quote on, or nothing if there is none.
fn find_quoted(text: &str) -> Option<&str> {
    text.find('"').map(|start| text[start..].trim_end())
}

/// Parse a number as in the source, and not as in the other commands.
///
/// # Arguments
/// * `word` - The number, in decimal or behind `0x`.
///
/// # Returns
/// The number, or nothing if this is something else.
fn parse_source_number(word: &str) -> Option<i32> {
    let (word, sign) = match word.strip_prefix('-') {
        Some(word) => (word, -1),
        None => (word, 1),
    };
    let number = match word.strip_prefix("0x") {
        Some(digits) => u16::from_str_radix(digits, 16),
        None => word.parse(),
    };
    Some(sign * i32::from(number.ok()?))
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
#[path = "../../../tests/unit/debug/console/test_variables.rs"]
mod tests;
