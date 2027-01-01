//! Frames and registers as an editor shows them.

use std::ops::Range;
use std::path::{Component, Path, PathBuf};

use zedex::vscode::debug::{Scope, SourceFrame, Variable};

use crate::debug::console::variables::{Object, ObjectPart, ObjectReader};
use crate::debug::registers::{
    Flag, Register, RegisterKind, find_register, read_register,
};
use crate::debug::stack::{StackEntry, list_stack};
use crate::debug::symbols::SourcePlace;
use crate::debug::text::{format_flags, parse_number, parse_value};
use crate::debug::{AddressView, Debugger, RunTime, StackFrame};
use crate::memory::Mapping;
use crate::target::{REGISTER_GROUPS, Registers, TIME_UNIT};

/// Values below this one are not shown as names, because they are rarely
/// addresses.
const LOWEST_NAMED_VALUE: u16 = 0x100;

/// Number of values on the stack that are shown.
const STACK_SIZE: u64 = 32;

/// A variable group is something that an editor can unfold.
#[derive(Clone, Debug)]
enum VariableGroup {
    /// The variables that a function knows.
    Locals,
    /// The variables that the whole program knows.
    Globals,
    /// The parts of a variable, with what the source writes for it.
    Parts(Object, String),
    /// Registers with these names.
    Registers(&'static [&'static str]),
    /// The single flags of a register.
    Flags(&'static Register, &'static [Flag]),
    /// The values on the stack.
    Stack,
    /// Which memory is where.
    Memory,
}

/// A target is something that the user can change.
#[derive(Clone, Copy, Debug)]
pub enum Target {
    /// A register.
    Register(&'static Register),
    /// A flag of a register.
    Flag(&'static Register, Flag),
    /// The byte at an address.
    Byte(u16),
    /// The word at an address.
    Word(u16),
}

/// Views are what an editor has seen since the machine stopped.
///
/// The editor names frames and groups by numbers, which are places in the
/// lists here. The numbers lose their meaning when the machine runs.
#[derive(Default)]
pub struct Views {
    stack: Vec<StackFrame>,
    /// All frames as the user sees them.
    frames: Vec<SourceFrame>,
    /// For each of them the stack frame to which it belongs.
    owners: Vec<usize>,
    /// The groups, with the stack frame to which each belongs.
    groups: Vec<(usize, VariableGroup)>,
    /// Time since the machine stopped before.
    time: RunTime,
}

impl Views {
    /// Look at a machine that has stopped.
    ///
    /// # Arguments
    /// * `debugger` - The debugger.
    /// * `entered_macros` - Number of macros that begin at the next
    ///   instruction and are shown as entered, from the outermost one. For the
    ///   others, the machine still stands at the line that uses them.
    /// * `time` - Time since the machine stopped before.
    ///
    /// # Returns
    /// The views.
    pub fn new(
        debugger: &Debugger,
        entered_macros: usize,
        time: RunTime,
    ) -> Self {
        let mut views = Self {
            time,
            stack: debugger.list_frames(),
            ..Self::default()
        };
        let macros = debugger
            .symbols
            .count_macro_starts(debugger.locate(debugger.get_pc()));
        for (owner, frame) in views.stack.iter().enumerate() {
            let hidden = match owner {
                0 => macros.saturating_sub(entered_macros),
                _ => 0,
            };
            let view = debugger.get_earlier_view(frame.layout);
            let places = list_places(&view, frame);
            for (name, place) in places.into_iter().skip(hidden) {
                views.frames.push(SourceFrame {
                    number: views.frames.len(),
                    name,
                    place,
                });
                views.owners.push(owner);
            }
        }
        views
    }

    /// Look at the registers again, after the user has changed some.
    ///
    /// # Arguments
    /// * `debugger` - The debugger.
    pub fn refresh(&mut self, debugger: &Debugger) {
        self.stack = debugger.list_frames();
    }

    /// Find the stack frame to which a frame belongs.
    ///
    /// # Arguments
    /// * `frame` - Number of the frame.
    ///
    /// # Returns
    /// The number as in the command `calls`, or nothing if there is no such
    /// frame.
    pub fn find_owner(&self, frame: usize) -> Option<usize> {
        self.owners.get(frame).copied()
    }

    /// Get the value of an expression.
    ///
    /// # Arguments
    /// * `debugger` - The debugger.
    /// * `text` - A variable of a compiled program with `*`, `[...]`, `.` and
    ///   `->`; or else as for `read_place`. In compiled code, a variable comes
    ///   before a register with the same name; `$a` is always the register.
    /// * `frame` - Number of the frame whose registers are used.
    /// * `is_hovered` - True if it only stands under the mouse. In compiled
    ///   code, only variables count then: `b` in the source is not the
    ///   register, and 32 is no hexadecimal number.
    ///
    /// # Returns
    /// The value as the user sees it, and its parts.
    ///
    /// # Errors
    /// Fails if this is no expression.
    pub fn read_value(
        &mut self,
        debugger: &Debugger,
        text: &str,
        frame: usize,
        is_hovered: bool,
    ) -> Result<Variable, String> {
        let owner = self.find_owner(frame).unwrap_or(0);
        let reader = ObjectReader::new(debugger, owner);
        let text = text.trim();
        if reader.is_meant(text) || is_hovered && reader.is_compiled() {
            let part = ObjectPart {
                name: String::new(),
                expression: text.to_string(),
                object: reader.find_object(text)?,
            };
            return Ok(self.build_variable(&reader, owner, part));
        }
        let is_name = || {
            let name = text.strip_prefix('$').unwrap_or(text);
            find_register(name).is_some()
                || debugger.symbols.find_value(text).is_some()
        };
        if is_hovered && !is_name() {
            return Err("this is neither a register nor a name".into());
        }
        Ok(Variable {
            value: read_place(debugger, &self.stack[owner].registers, text)?,
            ..Variable::default()
        })
    }

    /// Build what an editor shows for a variable of the program.
    ///
    /// # Arguments
    /// * `reader` - Reads its value.
    /// * `owner` - The stack frame for which it was found.
    /// * `part` - The variable.
    ///
    /// # Returns
    /// The variable. What can be unfolded has a group.
    fn build_variable(
        &mut self,
        reader: &ObjectReader,
        owner: usize,
        part: ObjectPart,
    ) -> Variable {
        let ObjectPart {
            name,
            expression,
            object,
        } = part;
        let elements = reader.count_elements(object);
        let parts = reader.list_parts(object, &expression, 0..1);
        let group = VariableGroup::Parts(object, expression.clone());
        Variable {
            name,
            value: reader.format_value(object),
            parts: (!parts.is_empty()).then(|| self.add_group(owner, group)),
            elements,
            kind: Some(reader.describe_type(object)),
            expression: Some(expression),
        }
    }

    /// List the variables of the program in a group.
    ///
    /// # Arguments
    /// * `reader` - Reads the stack frame to which the group belongs.
    /// * `group` - The group.
    /// * `elements` - Which elements of an array are wanted.
    ///
    /// # Returns
    /// The variables, or nothing if the group has something else.
    fn list_objects(
        reader: &ObjectReader,
        group: &VariableGroup,
        elements: Range<usize>,
    ) -> Option<Vec<ObjectPart>> {
        match group {
            VariableGroup::Locals => Some(reader.list_locals()),
            VariableGroup::Globals => Some(reader.list_globals()),
            VariableGroup::Parts(object, expression) => {
                Some(reader.list_parts(*object, expression, elements))
            }
            _ => None,
        }
    }

    /// Find a variable of the program, to change it.
    ///
    /// # Arguments
    /// * `debugger` - The debugger.
    /// * `group` - Number of the group.
    /// * `name` - What stands in its line.
    ///
    /// # Returns
    /// The number of its stack frame and the variable, or nothing if this is
    /// something else.
    pub fn find_object(
        &self,
        debugger: &Debugger,
        group: usize,
        name: &str,
    ) -> Option<(usize, Object)> {
        let (owner, group) = self.groups.get(group.checked_sub(1)?)?;
        let reader = ObjectReader::new(debugger, *owner);
        let parts = Self::list_objects(&reader, group, 0..usize::MAX)?;
        let part = parts.into_iter().find(|part| part.name == name)?;
        Some((*owner, part.object))
    }

    /// Find out what a variable is, to change it.
    ///
    /// # Arguments
    /// * `debugger` - The debugger.
    /// * `group` - Number of the group.
    /// * `name` - Name of the variable.
    ///
    /// # Returns
    /// The register, flag or place in memory.
    ///
    /// # Errors
    /// Fails if it cannot be changed.
    pub fn find_target(
        &self,
        debugger: &Debugger,
        group: usize,
        name: &str,
    ) -> Result<Target, String> {
        let place = group.checked_sub(1).and_then(|n| self.groups.get(n));
        let (owner, group) = place.ok_or("these values have gone")?;
        let owner = *owner;
        if name == TIME_UNIT {
            return Err("the time cannot be changed".into());
        }
        if let VariableGroup::Stack = group {
            let entries =
                list_stack(debugger, &debugger.symbols, owner, STACK_SIZE);
            let entry = entries
                .iter()
                .find(|entry| build_stack_value(entry).name == name)
                .ok_or("this value has gone")?;
            return Ok(if entry.is_single {
                Target::Byte(entry.address)
            } else {
                Target::Word(entry.address)
            });
        }
        if let VariableGroup::Memory = group {
            let reason = "a device chooses the memory; see devices and set in \
                          the debug console";
            return Err(reason.into());
        }
        if owner != 0 {
            let reason = "only the registers of the current routine can be \
                          changed; a caller gets them from it";
            return Err(reason.into());
        }
        Ok(match group {
            VariableGroup::Flags(register, flags) => {
                let flag = flags.iter().find(|flag| flag.name == name);
                Target::Flag(register, *flag.ok_or("no such flag")?)
            }
            _ => {
                Target::Register(find_register(name).ok_or("no such register")?)
            }
        })
    }

    /// Get all frames.
    ///
    /// # Returns
    /// The frames, the innermost one first. A macro has a frame of its own.
    pub fn get_frames(&self) -> &[SourceFrame] {
        &self.frames
    }

    /// List the groups of values of a frame.
    ///
    /// # Arguments
    /// * `debugger` - The debugger, with the machine as it was at the stop.
    /// * `frame` - Number of the frame.
    ///
    /// # Returns
    /// The groups, or nothing if there is no such frame. The first one is
    /// what an editor unfolds by itself.
    pub fn list_scopes(
        &mut self,
        debugger: &Debugger,
        frame: usize,
    ) -> Option<Vec<Scope>> {
        let owner = *self.owners.get(frame)?;
        let caller = owner
            .checked_sub(1)
            .and_then(|number| self.stack[number].entry.as_ref());
        let time = match caller {
            None => "",
            Some(call) if call.is_interrupt => " when interrupted",
            Some(_) => " before the call",
        };
        let mut groups = Vec::new();
        let reader = ObjectReader::new(debugger, owner);
        if reader.is_compiled() {
            groups.push(("Local variables".into(), VariableGroup::Locals));
        }
        if !reader.list_globals().is_empty() {
            groups.push(("Global variables".into(), VariableGroup::Globals));
        }
        for (index, registers) in REGISTER_GROUPS.iter().enumerate() {
            let title = registers.title;
            let group = VariableGroup::Registers(registers.names);
            if index == 0 {
                groups.push((format!("{title}{time}"), group));
                groups.push(("Stack".into(), VariableGroup::Stack));
                if debugger.get_machine().get_memory_map().has_banks() {
                    let group = VariableGroup::Memory;
                    groups.push(("Visible memory".into(), group));
                }
            } else {
                groups.push((title.into(), group));
            }
        }
        let scopes = groups.into_iter().map(|(name, group)| Scope {
            name,
            group: self.add_group(owner, group),
        });
        Some(scopes.collect())
    }

    /// List the values of a group.
    ///
    /// # Arguments
    /// * `debugger` - The debugger, with the machine as it was at the stop.
    /// * `group` - Number of the group.
    /// * `elements` - Which elements of an array are wanted.
    ///
    /// # Returns
    /// The values, or nothing if there is no such group.
    pub fn list_variables(
        &mut self,
        debugger: &Debugger,
        group: usize,
        elements: Range<usize>,
    ) -> Option<Vec<Variable>> {
        let (owner, group) = self.groups.get(group.checked_sub(1)?)?.clone();
        let reader = ObjectReader::new(debugger, owner);
        if let Some(parts) = Self::list_objects(&reader, &group, elements) {
            let parts = parts.into_iter();
            return Some(
                parts
                    .map(|part| self.build_variable(&reader, owner, part))
                    .collect(),
            );
        }
        let symbols = &debugger.symbols;
        let view = debugger.get_earlier_view(self.stack[owner].layout);
        let registers = self.stack[owner].registers.clone();
        let names = match group {
            VariableGroup::Registers(names) => names,
            VariableGroup::Flags(register, flags) => {
                let value = register.read(&registers);
                let build_flag = |flag: &Flag| Variable {
                    name: flag.name.to_string(),
                    value: u8::from(flag.is_set(value)).to_string(),
                    ..Variable::default()
                };
                return Some(flags.iter().map(build_flag).collect());
            }
            VariableGroup::Stack => {
                let entries = list_stack(debugger, symbols, owner, STACK_SIZE);
                return Some(entries.iter().map(build_stack_value).collect());
            }
            VariableGroup::Memory => {
                let build_part = |mapping: &Mapping| Variable {
                    name: format!("{:04X}", mapping.first),
                    value: view.map.get_view(mapping.memory).name.to_string(),
                    ..Variable::default()
                };
                let mappings = view.layout.list_mappings();
                return Some(mappings.iter().map(build_part).collect());
            }
            // They were listed above.
            _ => return None,
        };
        let mut variables = Vec::new();
        for register in names.iter().filter_map(|name| find_register(name)) {
            let parts = match register.kind {
                RegisterKind::Flags(flags) => {
                    Some(VariableGroup::Flags(register, flags))
                }
                RegisterKind::Pair(names) => {
                    Some(VariableGroup::Registers(names))
                }
                _ => None,
            };
            variables.push(Variable {
                name: register.name.to_uppercase(),
                value: format_register(&view, &registers, register),
                parts: parts.map(|parts| self.add_group(owner, parts)),
                ..Variable::default()
            });
        }
        if owner == 0 && names == REGISTER_GROUPS[0].names {
            variables.push(Variable {
                name: TIME_UNIT.to_string(),
                value: describe_time(self.time),
                ..Variable::default()
            });
        }
        Some(variables)
    }

    /// Give a group a number.
    ///
    /// # Arguments
    /// * `owner` - The stack frame to which it belongs.
    /// * `group` - The group.
    ///
    /// # Returns
    /// The number, from 1.
    fn add_group(&mut self, owner: usize, group: VariableGroup) -> usize {
        self.groups.push((owner, group));
        self.groups.len()
    }
}

/// Read a register, or what is at an address.
///
/// # Arguments
/// * `debugger` - The debugger.
/// * `registers` - The registers.
/// * `text` - A register, a name or a number, with an offset if wanted. In
///   parentheses, it is the address of a byte or word in memory.
///
/// # Returns
/// The value as the user sees it.
///
/// # Errors
/// Fails if this is something else.
fn read_place(
    debugger: &Debugger,
    registers: &Registers,
    text: &str,
) -> Result<String, String> {
    if let Some(register) = text.strip_prefix('$').and_then(find_register) {
        return Ok(format_register(&debugger.get_view(), registers, register));
    }
    let address = text
        .strip_prefix('(')
        .and_then(|text| text.strip_suffix(')'));
    if let Some(address) = address {
        let address = read_operand(debugger, registers, address.trim())?;
        let machine = debugger.get_machine();
        let low = machine.peek_memory(address);
        let high = machine.peek_memory(address.wrapping_add(1));
        let word = u16::from_le_bytes([low, high]);
        return Ok(format!("0x{low:02X} ({low}), word 0x{word:04X} ({word})"));
    }
    if debugger.symbols.find_value(text).is_none()
        && let Some(register) = find_register(text)
    {
        return Ok(format_register(&debugger.get_view(), registers, register));
    }
    let value = read_operand(debugger, registers, text)?;
    Ok(format!("0x{value:04X} ({value})"))
}

/// Read a number that can contain a register or a name.
///
/// # Arguments
/// * `debugger` - The debugger.
/// * `registers` - The registers.
/// * `text` - A register, a name or a number, with an offset if wanted.
///
/// # Returns
/// The value.
///
/// # Errors
/// Fails if this is something else.
fn read_operand(
    debugger: &Debugger,
    registers: &Registers,
    text: &str,
) -> Result<u16, String> {
    let split = text.rfind(['+', '-']).filter(|index| *index > 0);
    let (name, offset) = match split {
        Some(index) => {
            let number = parse_number(debugger, text[index + 1..].trim())?;
            // Addresses begin again at 0 behind the last one.
            let number = number as u16;
            let is_negative = text[index..].starts_with('-');
            let offset = match is_negative {
                true => number.wrapping_neg(),
                false => number,
            };
            (text[..index].trim_end(), offset)
        }
        None => (text, 0),
    };
    let register = match debugger.symbols.find_value(name) {
        Some(_) => None,
        None => read_register(registers, name),
    };
    let value = match register {
        Some(value) => value,
        None => u16::try_from(parse_value(debugger, name)?)
            .map_err(|_| format!("{name} is too large"))?,
    };
    Ok(value.wrapping_add(offset))
}

/// Describe the time since the machine stopped before.
///
/// # Arguments
/// * `time` - The time.
///
/// # Returns
/// A text such as `17 since the last stop`.
fn describe_time(time: RunTime) -> String {
    let interrupts = match time.interrupts {
        0 => String::new(),
        count => format!(", {count} of them in interrupts"),
    };
    format!("{} since the last stop{interrupts}", time.total)
}

/// Build what an editor shows for a value on the stack.
///
/// # Arguments
/// * `entry` - The value.
///
/// # Returns
/// The address as its name, and the value with what is known about it.
fn build_stack_value(entry: &StackEntry) -> Variable {
    let value = entry.value;
    let shown = if entry.is_single {
        format!("0x{value:02X} ({value})")
    } else {
        format!("0x{value:04X} ({value})")
    };
    let notes = entry.notes.join("  ");
    Variable {
        name: format!("0x{:04X}", entry.address),
        value: format!("{shown} {notes}").trim_end().to_string(),
        ..Variable::default()
    }
}

/// Format a register with its value and what that could mean.
///
/// # Arguments
/// * `view` - Names for addresses.
/// * `registers` - The registers.
/// * `register` - The register that is wanted.
///
/// # Returns
/// A text such as `0x8034 (32820) message`.
fn format_register(
    view: &AddressView,
    registers: &Registers,
    register: &Register,
) -> String {
    let value = register.read(registers);
    match register.kind {
        RegisterKind::Flags(flags) => {
            let names = format_flags(flags, value);
            format!("0x{value:02X} {names}").trim_end().to_string()
        }
        RegisterKind::Setting(_) => value.to_string(),
        RegisterKind::Byte => format!("0x{value:02X} ({value})"),
        RegisterKind::Character => {
            let character = match value as u8 {
                code @ 0x20..=0x7E => format!(" '{}'", char::from(code)),
                _ => String::new(),
            };
            format!("0x{value:02X} ({value}){character}")
        }
        RegisterKind::Code => match view.describe_address(value) {
            Some(place) => format!("0x{value:04X} {place}"),
            None => format!("0x{value:04X}"),
        },
        RegisterKind::Word | RegisterKind::Pair(_) => {
            let place = view
                .symbols
                .find_name(view.locate(value))
                .filter(|_| value >= LOWEST_NAMED_VALUE)
                .map_or(String::new(), |place| format!(" {place}"));
            format!("0x{value:04X} ({value}){place}")
        }
    }
}

/// List the places in the source at which a routine stands.
///
/// # Arguments
/// * `view` - Names and source lines, for the memories that it saw.
/// * `frame` - The routine.
///
/// # Returns
/// Name and place of each frame that the user sees: the line inside of the
/// innermost macro first, and the line of the routine itself last.
fn list_places(
    view: &AddressView,
    frame: &StackFrame,
) -> Vec<(String, Option<(PathBuf, usize)>)> {
    let symbols = view.symbols;
    let address = view.locate(frame.address);
    let routine = symbols
        .find_routine_name(address)
        // Labels such as `main.next` are not in the source.
        .filter(|_| symbols.is_compiled(address))
        .map(String::from);
    let name = routine.or_else(|| symbols.describe_address(address));
    let mut name = match name.as_deref().and_then(|name| name.split('+').next())
    {
        Some(name) => name.to_string(),
        None if view.map.has_banks() => view.format_number(frame.address),
        None => format!("0x{:04X}", frame.address),
    };
    if frame.entry.as_ref().is_some_and(|call| call.is_interrupt) {
        name += " (interrupt)";
    }
    let kind = match symbols.is_compiled(address) {
        true => "inserted",
        false => "macro",
    };
    let mut places: Vec<_> = symbols
        .find_place(address)
        .into_iter()
        .chain(symbols.list_macro_uses(address))
        .map(|place| (format!("{kind} in {name}"), locate_source(&place)))
        .collect();
    match places.last_mut() {
        Some(last) => last.0 = name,
        None => places.push((name, None)),
    }
    places
}

/// Find the file of a source line.
///
/// # Arguments
/// * `place` - The line.
///
/// # Returns
/// The whole path and the line, or nothing if the file was not found.
fn locate_source(place: &SourcePlace) -> Option<(PathBuf, usize)> {
    let path = place.file.location.as_ref()?;
    Some((resolve_path(path), place.line))
}

/// Make a path complete.
///
/// # Arguments
/// * `path` - The path, from the current directory.
///
/// # Returns
/// The whole path. Links stay, so that the user sees the names that they
/// know.
pub fn resolve_path(path: &Path) -> PathBuf {
    let path = std::path::absolute(path).unwrap_or_else(|_| path.into());
    let mut result = PathBuf::new();
    for component in path.components() {
        match component {
            Component::ParentDir => {
                result.pop();
            }
            component => result.push(component),
        }
    }
    result
}

#[cfg(test)]
#[path = "../../../tests/unit/debug/editor/test_views.rs"]
mod tests;
