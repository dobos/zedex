//! Frames and registers as an editor shows them.

use std::path::{Component, Path, PathBuf};

use debug_protocol::{Scope, SourceFrame, Variable};
use emulator::cpu::Registers;
use emulator::debugger::register_access::read_register;
use emulator::debugger::symbols::{SourcePlace, Symbols};
use emulator::debugger::{Debugger, StackFrame};

use super::stack::{StackEntry, list_stack};
use super::text::{format_flags, list_flags};

/// Values below this one are not shown as names, because they are rarely
/// addresses.
const LOWEST_NAMED_VALUE: u16 = 0x100;

/// Number of values on the stack that are shown.
const STACK_SIZE: u64 = 32;

/// The registers that programs use all the time.
const MAIN_REGISTERS: [&str; 9] =
    ["a", "f", "bc", "de", "hl", "ix", "iy", "sp", "pc"];
/// The other set of registers.
const ALTERNATE_REGISTERS: [&str; 4] = ["af'", "bc'", "de'", "hl'"];
/// The registers for interrupts and refresh.
const SYSTEM_REGISTERS: [&str; 5] = ["i", "r", "im", "iff1", "iff2"];
/// The pairs that consist of two registers with names of their own.
const PAIRS: [(&str, [&str; 2]); 3] =
    [("bc", ["b", "c"]), ("de", ["d", "e"]), ("hl", ["h", "l"])];

/// A variable group is something that an editor can unfold.
#[derive(Clone, Copy, Debug)]
enum VariableGroup {
    /// Registers with these names.
    Registers(&'static [&'static str]),
    /// The single flags.
    Flags,
    /// The values on the stack.
    Stack,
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
}

impl Views {
    /// Look at a machine that has stopped.
    ///
    /// # Arguments
    /// * `debugger` - The debugger.
    /// * `entered_macros` - Number of macros that begin at the next
    ///   instruction and are shown as entered, from the outermost one. For the
    ///   others, the machine still stands at the line that uses them.
    ///
    /// # Returns
    /// The views.
    pub fn new(debugger: &Debugger, entered_macros: usize) -> Self {
        let mut views = Self {
            stack: debugger.list_frames(),
            ..Self::default()
        };
        let macros = debugger.symbols.count_macro_starts(debugger.get_pc());
        for (owner, frame) in views.stack.iter().enumerate() {
            let hidden = match owner {
                0 => macros.saturating_sub(entered_macros),
                _ => 0,
            };
            let places = list_places(&debugger.symbols, frame);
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
    /// * `frame` - Number of the frame.
    ///
    /// # Returns
    /// The groups, or nothing if there is no such frame.
    pub fn list_scopes(&mut self, frame: usize) -> Option<Vec<Scope>> {
        let owner = *self.owners.get(frame)?;
        let caller = owner
            .checked_sub(1)
            .and_then(|number| self.stack[number].entry.as_ref());
        let title = match caller {
            None => "Registers",
            Some(call) if call.is_interrupt => "Registers when interrupted",
            Some(_) => "Registers before the call",
        };
        let groups = [
            (title, VariableGroup::Registers(&MAIN_REGISTERS)),
            ("Stack", VariableGroup::Stack),
            (
                "Alternate registers",
                VariableGroup::Registers(&ALTERNATE_REGISTERS),
            ),
            (
                "Interrupts and refresh",
                VariableGroup::Registers(&SYSTEM_REGISTERS),
            ),
        ];
        let scopes = groups.into_iter().map(|(name, group)| Scope {
            name: name.to_string(),
            group: self.add_group(owner, group),
        });
        Some(scopes.collect())
    }

    /// List the values of a group.
    ///
    /// # Arguments
    /// * `debugger` - The debugger, with the machine as it was at the stop.
    /// * `group` - Number of the group.
    ///
    /// # Returns
    /// The values, or nothing if there is no such group.
    pub fn list_variables(
        &mut self,
        debugger: &Debugger,
        group: usize,
    ) -> Option<Vec<Variable>> {
        let (owner, group) = *self.groups.get(group.checked_sub(1)?)?;
        let symbols = &debugger.symbols;
        let registers = self.stack[owner].registers.clone();
        let names = match group {
            VariableGroup::Registers(names) => names,
            VariableGroup::Flags => {
                let flags = list_flags(registers.f).into_iter();
                let build_flag = |(name, is_set): (&str, bool)| Variable {
                    name: name.to_string(),
                    value: u8::from(is_set).to_string(),
                    parts: None,
                };
                return Some(flags.map(build_flag).collect());
            }
            VariableGroup::Stack => {
                let entries = list_stack(debugger, symbols, owner, STACK_SIZE);
                return Some(entries.iter().map(build_stack_value).collect());
            }
        };
        let mut variables = Vec::new();
        for name in names {
            let pair = PAIRS.iter().find(|(pair, _)| pair == name);
            let parts = match (*name, pair) {
                ("f", _) => Some(VariableGroup::Flags),
                (_, Some((_, parts))) => Some(VariableGroup::Registers(parts)),
                _ => None,
            };
            variables.push(Variable {
                name: name.to_uppercase(),
                value: format_register(symbols, &registers, name),
                parts: parts.map(|parts| self.add_group(owner, parts)),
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
        parts: None,
    }
}

/// Format a register with its value and what that could mean.
///
/// # Arguments
/// * `symbols` - Names for addresses.
/// * `registers` - The registers.
/// * `name` - Name of the register.
///
/// # Returns
/// A text such as `0x8034 (32820) message`.
fn format_register(
    symbols: &Symbols,
    registers: &Registers,
    name: &str,
) -> String {
    let value = read_register(registers, name).unwrap_or_default();
    match name {
        "f" => format!("0x{value:02X} {}", format_flags(registers.f))
            .trim_end()
            .to_string(),
        "im" | "iff1" | "iff2" => value.to_string(),
        "a" => {
            let character = match registers.a {
                0x20..=0x7E => format!(" '{}'", char::from(registers.a)),
                _ => String::new(),
            };
            format!("0x{value:02X} ({value}){character}")
        }
        "pc" => match symbols.describe_address(value) {
            Some(place) => format!("0x{value:04X} {place}"),
            None => format!("0x{value:04X}"),
        },
        _ if name.len() == 1 => format!("0x{value:02X} ({value})"),
        _ => {
            let place = symbols
                .find_name(value)
                .filter(|_| value >= LOWEST_NAMED_VALUE)
                .map_or(String::new(), |place| format!(" {place}"));
            format!("0x{value:04X} ({value}){place}")
        }
    }
}

/// List the places in the source at which a routine stands.
///
/// # Arguments
/// * `symbols` - Names and source lines.
/// * `frame` - The routine.
///
/// # Returns
/// Name and place of each frame that the user sees: the line inside of the
/// innermost macro first, and the line of the routine itself last.
fn list_places(
    symbols: &Symbols,
    frame: &StackFrame,
) -> Vec<(String, Option<(PathBuf, usize)>)> {
    let address = frame.address;
    let name = symbols.describe_address(address);
    let mut name = match name.as_deref().and_then(|name| name.split('+').next())
    {
        Some(name) => name.to_string(),
        None => format!("0x{address:04X}"),
    };
    if frame.entry.as_ref().is_some_and(|call| call.is_interrupt) {
        name += " (interrupt)";
    }
    let mut places: Vec<_> = symbols
        .find_place(address)
        .into_iter()
        .chain(symbols.list_macro_uses(address))
        .map(|place| (format!("macro in {name}"), locate_source(&place)))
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
mod tests {
    use super::*;

    /// Verify that paths get the form that editors use.
    #[test]
    fn verify_paths() {
        let resolve = |path: &str| resolve_path(Path::new(path));
        assert_eq!(resolve("/a/b/../c/./d.asm"), Path::new("/a/c/d.asm"));
        assert!(resolve("a.asm").is_absolute());
    }

    /// Verify the values of registers.
    #[test]
    fn verify_registers() {
        let mut registers = Registers {
            a: 0x41,
            f: 0x41,
            ..Registers::default()
        };
        registers.set_hl(0x0110);
        let symbols = Symbols::new();
        let format = |name| format_register(&symbols, &registers, name);
        assert_eq!(format("a"), "0x41 (65) 'A'");
        assert_eq!(format("f"), "0x41 Z C");
        assert_eq!(format("h"), "0x01 (1)");
        assert_eq!(format("hl"), "0x0110 (272)");
        assert_eq!(format("im"), "0");
    }
}
