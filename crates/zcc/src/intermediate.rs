//! Intermediate code: a function as a list of simple steps.
//!
//! This stands between ZC and the processor. There are no expressions inside
//! of each other any more, and no registers yet. For
//! `return paper << 3 | ink;`:
//!
//! ```text
//! u8 mix(u8 ink, u8 paper)
//!   variables: u8 t1, u8 t2
//! start:
//!   t1 = paper << 3                         line 3
//!   t2 = t1 | ink
//!   return t2
//! ```
//!
//! - A step has at most one operation. What it reads are variables and
//!   constants, and it writes one variable.
//! - Two steps are for memory: `x = load u8 at p` reads from an address, and
//!   `store u8 5 at p` writes to one. Two more are for several bytes, as in a
//!   struct: `copy 6 bytes from &a to &b` and `clear 3 bytes at p`.
//! - Strings end with a 0, so only the running program knows how many bytes to
//!   copy. `t1, t2 = append_str(&line, 20, name)` writes one, and gives back
//!   where its 0 is and how many bytes are left from there.
//! - Arrays, fields and pointers are only calculations with addresses. An
//!   address is a `u16`, and `&a + 3` is a constant: only the assembler knows
//!   its number.
//! - A call is one step, too: `t1 = call mix(ink, 6)`. It takes values, and
//!   can write several variables, as a function can have further results. Where
//!   the values travel is decided later.
//! - An `asm` block is one step as well. Nobody here understands its text, but
//!   the variables in it are known. It can read and write these.
//! - A *temporary* variable, such as `t1`, is one that the source does not
//!   have. On each way through the function, it is written before it is read.
//! - Steps are in *blocks*. A block runs from its first step to its end, and
//!   only the end says where the function goes on. Nothing jumps into the
//!   middle of a block or out of it.
//! - Only four types are left. `char` and `bool` are `u8` here.
//!
//! Such steps are known as *three-address code*, textbook knowledge. GCC does
//! the same and calls it GIMPLE.

use std::collections::BTreeSet;
use std::fmt::{self, Display, Formatter};

use crate::messages::Place;
pub use crate::target::ADDRESS_TYPE;
use crate::target::{Promise, Register};
use crate::tree::{BinaryOperation, UnaryOperation, list_assembly_lines};

/// How many columns a step has before the line of the source.
const LINE_COLUMN: usize = 39;

/// A number type says how many bits a value has, and whether it has a sign.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NumberType {
    /// 0 to 255.
    U8,
    /// -128 to 127.
    I8,
    /// 0 to 65535.
    U16,
    /// -32768 to 32767.
    I16,
}

impl NumberType {
    /// Get how many bytes a value has in memory.
    ///
    /// # Returns
    /// 1 or 2.
    pub fn get_size(self) -> i64 {
        match self {
            Self::U8 | Self::I8 => 1,
            Self::U16 | Self::I16 => 2,
        }
    }

    /// Convert a value to this type.
    ///
    /// # Arguments
    /// * `value` - Any number.
    ///
    /// # Returns
    /// Its lower bits, with the sign that they have in this type.
    pub fn convert_value(self, value: i64) -> i64 {
        match self {
            Self::U8 => i64::from(value as u8),
            Self::I8 => i64::from(value as i8),
            Self::U16 => i64::from(value as u16),
            Self::I16 => i64::from(value as i16),
        }
    }
}

/// Data are something with a place in memory that is always there: a global or
/// `static` variable, a constant that is no number, or a string.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Data {
    /// Its name. No other data have it. For a `static` variable, that of its
    /// function is in front, `f.count`, and a string is `string.1`.
    pub name: String,
    /// How many bytes it has. For an `extern u8[]`, nobody knows, and it is 0.
    pub size: i64,
    /// Where it is.
    pub location: Location,
    /// Who writes it.
    pub kind: DataKind,
    /// What is there before the program starts, or nothing if it is not known.
    pub parts: Option<Vec<DataPart>>,
}

impl Data {
    /// Check whether somebody has to write a start value.
    ///
    /// # Returns
    /// True if not all of it is 0.
    pub fn has_start_value(&self) -> bool {
        let mut parts = self.parts.iter().flatten();
        parts.any(|part| !part.is_zero())
    }
}

/// A location says where something is: in memory and in the source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Location {
    /// Its place in memory. Nothing if the source does not say it.
    pub placement: Option<Placement>,
    /// Its file, by the place on the list of all files.
    pub source: usize,
    /// Where it is in this file.
    pub place: Place,
}

impl Location {
    /// Get the address.
    ///
    /// # Returns
    /// The address, or nothing if it is not a fixed one.
    pub fn get_address(&self) -> Option<i64> {
        match self.placement {
            Some(
                Placement::Address(address) | Placement::Fixed(_, address),
            ) => Some(address),
            _ => None,
        }
    }

    /// Get the section.
    ///
    /// # Returns
    /// Its name, or nothing if there is none around it.
    pub fn get_section(&self) -> Option<&str> {
        match &self.placement {
            Some(Placement::Section(name) | Placement::Fixed(name, _)) => {
                Some(name)
            }
            _ => None,
        }
    }
}

/// A placement is a place in memory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Placement {
    /// A fixed address outside of all sections, or of something `extern`.
    Address(i64),
    /// A fixed address in the section with this name.
    Fixed(String, i64),
    /// Somewhere in the section with this name.
    Section(String),
}

/// A section is a part of the memory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    /// Its name. Something else in the program can have it, too.
    pub name: String,
    /// Its first address.
    pub start: i64,
    /// How many bytes it has.
    pub size: i64,
    /// Whether it is not stored, so that it only gives addresses.
    pub is_external: bool,
    /// The file for its bytes, if they do not go to the main one.
    pub file: Option<String>,
}

/// A memory block is a part of an `extern` section whose start values are set
/// at once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MemoryBlock {
    /// The name of the section.
    pub section: String,
    /// Its variables, one directly behind the other. There is at least one.
    pub variables: Vec<String>,
    /// How many bytes it has.
    pub size: i64,
    /// The data with its values. Nothing if all bytes are 0.
    pub values: Option<String>,
}

/// An external function is one that the program can call, but that is not a
/// part of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExternalFunction {
    /// Its name.
    pub name: String,
    /// Where it is.
    pub location: Location,
}

/// A data kind says who writes data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataKind {
    /// The program changes it.
    Variable,
    /// It never changes.
    Constant,
    /// It is not from this program.
    External,
}

/// A data part is a piece of a start value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DataPart {
    /// One number.
    Number(NumberType, i64),
    /// The characters of a string.
    String(Vec<u8>),
    /// The address of other data or of a function, with a distance in bytes.
    Address(String, i64),
    /// So many bytes that are 0.
    Zeros(i64),
    /// Code at the beginning of the data that calls this function and tells it
    /// where the next part is. It has `CALLBACK_HEAD_SIZE` bytes.
    Callback(String),
    /// Code that goes on to this function, with the address of other data and a
    /// distance in bytes as its first argument. It has `CALLBACK_SIZE` bytes.
    Jump(String, String, i64),
}

impl DataPart {
    /// Check whether it needs the address of something.
    ///
    /// # Arguments
    /// * `name` - The name of a function or of other data.
    ///
    /// # Returns
    /// True if it does.
    pub fn has_name(&self, name: &str) -> bool {
        match self {
            Self::Address(other, _) | Self::Callback(other) => other == name,
            Self::Jump(function, other, _) => function == name || other == name,
            Self::Number(..) | Self::String(_) | Self::Zeros(_) => false,
        }
    }

    /// Check whether it consists of zeros.
    ///
    /// # Returns
    /// True if all its bytes are 0.
    pub fn is_zero(&self) -> bool {
        match self {
            Self::Number(_, number) => *number == 0,
            Self::String(characters) => characters.iter().all(|b| *b == 0),
            Self::Address(..) | Self::Callback(_) | Self::Jump(..) => false,
            Self::Zeros(_) => true,
        }
    }
}

/// A function in simple steps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Function {
    /// Its name.
    pub name: String,
    /// Where it is.
    pub location: Location,
    /// Whether it has nothing but `asm` steps. Nothing may be added to it, not
    /// even the way back.
    pub is_naked: bool,
    /// Whether the source wants it to take the place of its calls. If it is
    /// also naked, it always does.
    pub is_inline: bool,
    /// Whether the hardware calls it.
    pub is_interrupt: bool,
    /// What the source says about its calls.
    pub convention: Convention,
    /// The type of its own result, or nothing for `void`. For a string, these
    /// are two: where its 0 is, and how many bytes are left from there.
    pub results: Vec<NumberType>,
    /// What it gets and gives back, in the order of the source.
    pub parameters: Vec<Parameter>,
    /// All its variables.
    pub variables: Vec<Variable>,
    /// All that it uses in memory by name.
    pub items: Vec<Item>,
    /// Its blocks. It begins with the first one.
    pub blocks: Vec<Block>,
    /// Its parameters and variables as in the source, for the debugger.
    pub locals: Vec<SourceVariable>,
}

/// A source variable is a variable as the source knows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceVariable {
    /// Its name. In another block, there can be one with the same name.
    pub name: String,
    /// Its type, by the place on the list of all types.
    pub kind: usize,
    /// Where it is.
    pub home: Home,
    /// In which lines it is known. Nothing for all of them.
    pub scope: Option<Scope>,
}

/// A home is where a variable of the source is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Home {
    /// The variable at this place on the list has its value.
    Variable(usize),
    /// The variable at this place on the list has its address.
    Address(usize),
    /// It is the item at this place on the list.
    Item(usize),
    /// It is the data with this name.
    Data(String),
}

/// A scope is the part of a function that knows a variable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scope {
    /// The first statement.
    pub first: Place,
    /// The last statement.
    pub last: Place,
    /// The statement that gives it its start value. In a `for`, it is behind
    /// the first one.
    pub declaration: Place,
}

impl Scope {
    /// Check whether a statement knows the variable.
    ///
    /// # Arguments
    /// * `place` - Where the statement is.
    ///
    /// # Returns
    /// True if the variable has its start value there.
    pub fn has_place(&self, place: Place) -> bool {
        let get_position = |place: Place| (place.line, place.column);
        let range = get_position(self.first)..=get_position(self.last);
        range.contains(&get_position(place)) && place != self.declaration
    }
}

/// A source type is a type as the debugger has to know it. Other types are
/// given by their place on the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SourceType {
    /// One without parts, such as `u8`.
    Plain(&'static str),
    /// The address of something.
    Pointer(usize),
    /// So many of the same type. 0 if nobody knows how many.
    Array(usize, i64),
    /// A string in so many characters of this type. 0 for a parameter `str`,
    /// whose size is in a variable of its own, as `line.size`.
    String(usize, i64),
    /// The address of a string with characters of this type, `const str`.
    StringAddress(usize),
    /// A struct with its name, its size and its fields.
    Structure(String, i64, Vec<SourceField>),
}

/// A source field is a field of a struct.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceField {
    /// Its name.
    pub name: String,
    /// Its type, by the place on the list of all types.
    pub kind: usize,
    /// How many bytes are in front of it.
    pub offset: i64,
}

/// A parameter is what a function gets from its caller or gives back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Parameter {
    /// A variable, by its place on the list, has a value at the start.
    Input(usize),
    /// A further result. This variable has its type, `return` its value.
    Output(usize),
    /// An item, by its place on the list, has its bytes at the start. It is a
    /// struct that was passed as a copy.
    Bytes(usize),
    /// The result is a struct. This variable has the address where it goes.
    /// The function writes there when it has read all that it needs. So this
    /// can also be the place of something that it reads.
    ResultAddress(usize),
}

/// A variable has a value that steps can read and write.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Variable {
    /// Its name. No other one of the function has it.
    pub name: String,
    /// Its type.
    pub kind: NumberType,
    /// Whether the source does not have it.
    pub is_temporary: bool,
}

/// An item is something in memory whose address a function uses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    /// Its name. If it is not local, there are data or a function with this
    /// name.
    pub name: String,
    /// How many bytes it has. For a function, nobody knows, and it is 0.
    pub size: i64,
    /// Whether it only exists while the function runs.
    pub is_local: bool,
    /// Whether it has no name in the source. Then it only exists until its
    /// statement ends, and those of other statements can be at its place.
    pub is_temporary: bool,
    /// For a temporary one, the last one before it in the same statement. Both
    /// are needed at the same time.
    pub previous: Option<usize>,
}

/// A block is a list of steps that always run together.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    /// Its name. No other one of the function has it.
    pub name: String,
    /// What it does.
    pub steps: Vec<Step>,
    /// How it goes on.
    pub end: End,
    /// Where the statement is that ends it.
    pub place: Place,
}

/// An end says where a function goes on behind a block.
///
/// Other blocks are named by their place on the list of the function.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum End {
    /// Back to the caller. The result comes first if there is one, then the
    /// further ones.
    Return(Vec<Value>),
    /// Nowhere: the function that was called last never comes back, or this is
    /// the end of a naked function.
    Nowhere,
    /// To another block.
    Jump(usize),
    /// To one of two blocks.
    Branch(Comparison, usize, usize),
    /// To the block for a value, or to the last one for all others.
    Switch(Value, Vec<(i64, usize)>, usize),
}

/// A comparison decides about the way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Comparison {
    /// The type of both sides.
    pub kind: NumberType,
    /// How they are compared, such as `<`.
    pub operation: BinaryOperation,
    /// The first side.
    pub left: Value,
    /// The second side.
    pub right: Value,
}

impl End {
    /// List the blocks that can come next.
    ///
    /// # Returns
    /// Their places. One can be there several times.
    pub fn list_targets(&self) -> Vec<usize> {
        let mut end = self.clone();
        let mut targets = Vec::new();
        end.update_targets(|target| {
            targets.push(target);
            target
        });
        targets
    }

    /// Update the places of the blocks that can come next.
    ///
    /// # Arguments
    /// * `find_place` - Finds the new place for an old one.
    pub fn update_targets(
        &mut self,
        mut find_place: impl FnMut(usize) -> usize,
    ) {
        match self {
            Self::Return(_) | Self::Nowhere => {}
            Self::Jump(target) => *target = find_place(*target),
            Self::Branch(_, yes, no) => {
                *yes = find_place(*yes);
                *no = find_place(*no);
            }
            Self::Switch(_, cases, others) => {
                for (_, target) in cases {
                    *target = find_place(*target);
                }
                *others = find_place(*others);
            }
        }
    }
}

/// A step writes one variable, or one place in memory. Only a call can do more.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    /// What it does.
    pub kind: StepKind,
    /// Where this is in the source.
    pub place: Place,
}

/// A step kind says what a step does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StepKind {
    /// A variable, by its place on the list of the function, gets a new value.
    Calculate(usize, Calculation),
    /// Memory gets a value: its type, the address, and the value.
    Store(NumberType, Value, Value),
    /// So many bytes are copied, to the first address from the second one.
    /// Both can be the same, but the bytes never overlap in part.
    Copy(i64, Value, Value),
    /// A string is copied with its 0, but not what is behind it: the size of
    /// its place, how many bytes are left there from the 0 on, then the
    /// addresses as for `Copy`.
    CopyString(i64, Value, Value, Value),
    /// So many bytes at an address become 0.
    Clear(i64, Value),
    /// Something is done with a string: its values, and the variables for the
    /// results. Nothing stands for a result that is not needed.
    String(StringOperation, Vec<Value>, Vec<Option<usize>>),
    /// `CALLBACK_SIZE` bytes at the first address become code that can be
    /// called: it goes on to this function, with the second value as its first
    /// argument in front of those of the caller.
    Callback(String, Value, Value),
    /// A function runs.
    Call(Call),
    /// An `asm` block.
    Assembly(Assembly),
}

/// An assembly is the text of an `asm` block for the assembler.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Assembly {
    /// What the source says about the registers.
    pub promise: Promise,
    /// The text, in pieces.
    pub parts: Vec<AssemblyPart>,
    /// The line of the source in which the text begins.
    pub line: usize,
}

/// An assembly part is a piece of the text, or what the compiler puts there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AssemblyPart {
    /// Text that stays as it is.
    Text(String),
    /// How far a variable is from the start of the frame, with a sign.
    Variable(usize),
    /// The same for an item of the function.
    Item(usize),
    /// The address of a function or of data.
    Address(String),
}

impl Assembly {
    /// List the variables that it can read and write.
    ///
    /// # Returns
    /// Their places on the list of the function, each once.
    pub fn list_variables(&self) -> BTreeSet<usize> {
        let parts = self.parts.iter();
        let variables = parts.filter_map(|part| match part {
            AssemblyPart::Variable(variable) => Some(*variable),
            _ => None,
        });
        variables.collect()
    }

    /// Describe the text.
    ///
    /// # Arguments
    /// * `function` - The function.
    ///
    /// # Returns
    /// The text with names, as the source has it.
    pub fn describe_text(&self, function: &Function) -> String {
        let parts = self.parts.iter();
        let texts = parts.map(|part| match part {
            AssemblyPart::Text(text) => text.clone(),
            AssemblyPart::Variable(variable) => {
                format!("+{}", function.variables[*variable].name)
            }
            AssemblyPart::Item(item) => {
                format!("+{}", function.items[*item].name)
            }
            AssemblyPart::Address(name) => name.clone(),
        });
        texts.collect()
    }
}

/// The function of the library that gives a string as one piece. It gets the
/// string and the number of the piece.
pub const STRING_GETTER: &str = "get_str_ptr";

/// The same for all constant strings. It finds the characters behind the code
/// that has called it, so it only gets the number.
pub const CONSTANT_GETTER: &str = "get_const_str_ptr";

/// The function of the library that writes the code of a callback for a string:
/// it gets the place and the string. Without it, the target writes the code
/// itself, which needs more bytes for each string.
pub const CALLBACK_WRITER: &str = "store_str";

/// A string operation is what a step can do with strings.
///
/// Those that write get an address and the number of bytes from there, at
/// least 1. They leave a 0 at the end. The results are where this 0 is, and
/// how many bytes are left from there. So the next one can go on.
///
/// `Reserve` and `Release` belong together, like brackets: what was reserved
/// last is released first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StringOperation {
    /// Write a string. What does not fit is left out.
    Append,
    /// Write a character.
    AppendCharacter,
    /// Write a value as a string. If it does not fit, stars fill the place.
    AppendOrStars,
    /// Move a string to the right end of its place, and write spaces in front
    /// of it. It gets the end of the string, not the beginning, and how many
    /// characters there are in the end.
    AlignRight,
    /// Write spaces behind a string until its place is full.
    AlignLeft,
    /// Write nothing, but find the 0 of the string that is there.
    FindEnd,
    /// Compare two strings. The result is 1 if they are equal, else 0.
    Compare,
    /// Get a second buffer with so many bytes. The result is its address. If
    /// there is no space, the program does not go on behind this step.
    Reserve,
    /// Give the buffer at this address back.
    Release,
}

impl StringOperation {
    /// All of them.
    pub const ALL: [Self; 9] = [
        Self::Append,
        Self::AppendCharacter,
        Self::AppendOrStars,
        Self::AlignRight,
        Self::AlignLeft,
        Self::FindEnd,
        Self::Compare,
        Self::Reserve,
        Self::Release,
    ];

    /// Get the name of the function that does the same.
    ///
    /// # Returns
    /// The name.
    pub const fn get_name(self) -> &'static str {
        match self {
            Self::Append => "append_str",
            Self::AppendCharacter => "append_char",
            Self::AppendOrStars => "append_str_or_stars",
            Self::AlignRight => "align_str_right",
            Self::AlignLeft => "align_str_left",
            Self::FindEnd => "find_str_end",
            Self::Compare => "is_equal_str",
            Self::Reserve => "reserve_str",
            Self::Release => "release_str",
        }
    }

    /// List the types of the values.
    ///
    /// # Returns
    /// The types.
    pub const fn list_value_types(self) -> &'static [NumberType] {
        match self {
            Self::Append | Self::AppendOrStars => {
                &[ADDRESS_TYPE, NumberType::U8, ADDRESS_TYPE]
            }
            Self::AppendCharacter | Self::AlignRight => {
                &[ADDRESS_TYPE, NumberType::U8, NumberType::U8]
            }
            Self::FindEnd | Self::AlignLeft => &[ADDRESS_TYPE, NumberType::U8],
            Self::Compare => &[ADDRESS_TYPE, ADDRESS_TYPE],
            Self::Reserve => &[NumberType::U8],
            Self::Release => &[ADDRESS_TYPE],
        }
    }

    /// List the types of the results.
    ///
    /// # Returns
    /// The types.
    pub const fn list_result_types(self) -> &'static [NumberType] {
        match self {
            Self::Compare => &[NumberType::U8],
            Self::Reserve => &[ADDRESS_TYPE],
            Self::Release => &[],
            _ => &[ADDRESS_TYPE, NumberType::U8],
        }
    }
}

/// A call says which function runs, and with what.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Call {
    /// What runs.
    pub function: Called,
    /// What it gets, in the order of the source. The address for a result that
    /// is a struct comes first.
    pub arguments: Vec<CallArgument>,
    /// The type of each argument. Of a struct, only the address counts.
    pub argument_types: Vec<NumberType>,
    /// The variables for its results, in the order of `End::Return`. Nothing
    /// stands for one that is not needed. No variable is there twice.
    pub results: Vec<Option<usize>>,
    /// The type of each result, also of those that are not needed.
    pub result_types: Vec<NumberType>,
    /// What the source says about calls of this function.
    pub convention: Convention,
    /// What stands in the program directly behind the call, where the return
    /// address points. Nothing can come between them.
    pub trailing: Vec<DataPart>,
}

/// A convention is what the source says about the calls of a function.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Convention {
    /// How each argument travels, in the order of `Call::arguments`.
    pub arguments: Vec<Route>,
    /// How each result travels, in the order of `End::Return`.
    pub results: Vec<Route>,
    /// What the source says about the registers, beside those with results.
    pub promise: Promise,
}

/// A route says how a value travels between a function and its caller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    /// The target decides.
    Usual,
    /// In this register.
    Register(&'static Register),
    /// On the stack.
    Stack,
}

/// A called says which function a call runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Called {
    /// The one with this name.
    Function(String),
    /// The assembly of the function with this name takes the place of the call.
    Inserted(String),
    /// The one at this address, which only the running program knows.
    Pointer(Value),
}

/// A call argument is something that a function gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallArgument {
    /// A number or an address.
    Value(Value),
    /// A copy of so many bytes at an address.
    Bytes(i64, Value),
}

/// A calculation says how the new value of a variable comes about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Calculation {
    /// The same value.
    Copy(Value),
    /// The value in the type of the target, longer or shorter than before.
    Convert(Value),
    /// `-x` or `~x`.
    Unary(UnaryOperation, Value),
    /// What is in memory at an address, with the type of the target.
    Load(Value),
    /// An operation with two values, calculated with this type. For a
    /// comparison, it is the type of what is compared, and the target is 0 or
    /// 1. There is no `&&` and no `||`.
    Binary(NumberType, BinaryOperation, Value, Value),
}

/// A value is what a step can read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Value {
    /// A number.
    Constant(i64),
    /// A variable, by its place on the list of the function.
    Variable(usize),
    /// The address of an item, by its place on the list of the function, with
    /// a distance in bytes. It never changes while the function runs.
    Address(usize, i64),
}

impl Function {
    /// Check whether it only stands where it is called.
    ///
    /// # Returns
    /// True if it is `naked inline`.
    pub fn is_inserted(&self) -> bool {
        self.is_naked && self.is_inline
    }

    /// List the types of all results.
    ///
    /// # Returns
    /// The types, in the order of `End::Return`.
    pub fn list_result_types(&self) -> Vec<NumberType> {
        let outputs = self.parameters.iter().filter_map(|parameter| {
            let Parameter::Output(variable) = parameter else {
                return None;
            };
            Some(self.variables[*variable].kind)
        });
        self.results.iter().copied().chain(outputs).collect()
    }

    /// Describe a value.
    ///
    /// # Arguments
    /// * `value` - The value.
    ///
    /// # Returns
    /// The number, or the name of the variable.
    pub(crate) fn describe_value(&self, value: Value) -> String {
        match value {
            Value::Constant(number) => number.to_string(),
            Value::Variable(index) => self.variables[index].name.clone(),
            Value::Address(index, distance) => {
                describe_address(&self.items[index].name, distance)
            }
        }
    }

    /// Describe a step.
    ///
    /// # Arguments
    /// * `step` - The step.
    ///
    /// # Returns
    /// Its text, such as `t1 = a + 5`.
    pub(crate) fn describe_step(&self, step: &Step) -> String {
        let (target, calculation) = match &step.kind {
            StepKind::Calculate(target, calculation) => {
                (&self.variables[*target], *calculation)
            }
            StepKind::Store(kind, address, value) => {
                let value = self.describe_value(*value);
                let address = self.describe_value(*address);
                return format!("store {kind} {value} at {address}");
            }
            StepKind::Copy(size, target, source) => {
                let size = count_units(*size, "byte");
                let source = self.describe_value(*source);
                let target = self.describe_value(*target);
                return format!("copy {size} from {source} to {target}");
            }
            StepKind::CopyString(size, left, target, source) => {
                let size = count_units(*size, "byte");
                let [left, target, source] = [left, target, source]
                    .map(|value| self.describe_value(*value));
                return format!(
                    "copy string of {size}, {left} left, from {source} to \
                     {target}"
                );
            }
            StepKind::Clear(size, address) => {
                let size = count_units(*size, "byte");
                let address = self.describe_value(*address);
                return format!("clear {size} at {address}");
            }
            StepKind::String(operation, values, results) => {
                let values = values.iter().map(|v| self.describe_value(*v));
                let values = values.collect::<Vec<_>>().join(", ");
                let text = format!("{}({values})", operation.get_name());
                return self.describe_results(results, text);
            }
            StepKind::Callback(name, address, value) => {
                let value = self.describe_value(*value);
                let address = self.describe_value(*address);
                return format!("callback {name}({value}, ...) at {address}");
            }
            StepKind::Call(call) => return self.describe_call(call),
            StepKind::Assembly(assembly) => {
                let promise = &assembly.promise;
                return if promise.is_given() {
                    format!("asm, {promise}")
                } else {
                    "asm".to_string()
                };
            }
        };
        let value = match calculation {
            Calculation::Copy(value) => self.describe_value(value),
            Calculation::Load(address) => {
                let address = self.describe_value(address);
                format!("load {} at {address}", target.kind)
            }
            Calculation::Convert(value) => {
                format!("({}){}", target.kind, self.describe_value(value))
            }
            Calculation::Unary(operation, value) => {
                format!("{operation}{}", self.describe_value(value))
            }
            Calculation::Binary(_, operation, left, right) => {
                let left = self.describe_value(left);
                format!("{left} {operation} {}", self.describe_value(right))
            }
        };
        format!("{} = {value}", target.name)
    }

    /// Describe a call.
    ///
    /// # Arguments
    /// * `call` - The call.
    ///
    /// # Returns
    /// Its text, such as `t1, - = call divide(a, 10)`. The `-` is a result
    /// that is not needed. In `call *handler(5)`, the variable `handler` has
    /// the address of the function.
    fn describe_call(&self, call: &Call) -> String {
        let arguments = call.arguments.iter().map(|argument| match argument {
            CallArgument::Value(value) => self.describe_value(*value),
            CallArgument::Bytes(size, address) => {
                let size = count_units(*size, "byte");
                format!("{size} at {}", self.describe_value(*address))
            }
        });
        let arguments = arguments.collect::<Vec<_>>().join(", ");
        let function = match &call.function {
            Called::Function(name) | Called::Inserted(name) => name.clone(),
            Called::Pointer(value) => {
                format!("*{}", self.describe_value(*value))
            }
        };
        let word = match &call.function {
            Called::Inserted(_) => "insert",
            _ => "call",
        };
        let mut text = format!("{word} {function}({arguments})");
        if !call.trailing.is_empty() {
            text += &format!(", then {}", describe_parts(&call.trailing));
        }
        self.describe_results(&call.results, text)
    }

    /// Describe the results of a step.
    ///
    /// # Arguments
    /// * `results` - The variables that get them.
    /// * `text` - What the step does.
    ///
    /// # Returns
    /// The whole text. The results are not in it if none is needed.
    fn describe_results(
        &self,
        results: &[Option<usize>],
        text: String,
    ) -> String {
        if results.iter().all(Option::is_none) {
            return text;
        }
        let results = results.iter().map(|result| match result {
            Some(variable) => self.variables[*variable].name.as_str(),
            None => "-",
        });
        format!("{} = {text}", results.collect::<Vec<_>>().join(", "))
    }

    /// Describe a parameter.
    ///
    /// # Arguments
    /// * `parameter` - The parameter.
    ///
    /// # Returns
    /// Its text, such as `u8 ink` or `out u8 rest`.
    fn describe_parameter(&self, parameter: Parameter) -> String {
        let (word, variable) = match parameter {
            Parameter::Input(variable) => ("", variable),
            Parameter::Output(variable) => ("out ", variable),
            Parameter::ResultAddress(variable) => ("result at ", variable),
            Parameter::Bytes(item) => {
                let item = &self.items[item];
                let size = count_units(item.size, "byte");
                return format!("{size} {}", item.name);
            }
        };
        let Variable { name, kind, .. } = &self.variables[variable];
        format!("{word}{kind} {name}")
    }

    /// Describe the end of a block.
    ///
    /// # Arguments
    /// * `end` - The end.
    ///
    /// # Returns
    /// Its text. A `switch` has several lines.
    pub(crate) fn describe_end(&self, end: &End) -> Vec<String> {
        let get_name = |block: &usize| &self.blocks[*block].name;
        vec![match end {
            End::Return(values) if values.is_empty() => "return".to_string(),
            End::Return(values) => {
                let values = values.iter().map(|v| self.describe_value(*v));
                format!("return {}", values.collect::<Vec<_>>().join(", "))
            }
            End::Nowhere => "never comes here".to_string(),
            End::Jump(target) => format!("go to {}", get_name(target)),
            End::Branch(comparison, yes, no) => {
                let left = self.describe_value(comparison.left);
                let right = self.describe_value(comparison.right);
                let sign = comparison.operation;
                let (yes, no) = (get_name(yes), get_name(no));
                format!("if {left} {sign} {right} go to {yes}, else {no}")
            }
            End::Switch(value, cases, others) => {
                let mut lines =
                    vec![format!("switch {}", self.describe_value(*value))];
                for (number, target) in cases {
                    let name = get_name(target);
                    lines.push(format!("  {number}: go to {name}"));
                }
                lines.push(format!("  else go to {}", get_name(others)));
                return lines;
            }
        }]
    }
}

/// Describe an address.
///
/// # Arguments
/// * `name` - What is there.
/// * `distance` - How many bytes behind its beginning.
///
/// # Returns
/// The text, such as `&a + 3`.
fn describe_address(name: &str, distance: i64) -> String {
    match distance {
        0 => format!("&{name}"),
        1.. => format!("&{name} + {distance}"),
        _ => format!("&{name} - {}", distance.unsigned_abs()),
    }
}

/// Describe the parts of a start value.
///
/// # Arguments
/// * `parts` - The parts.
///
/// # Returns
/// The text, such as `u8 1, 2, 3 zeros`.
fn describe_parts(parts: &[DataPart]) -> String {
    // The type only stands where a new one begins.
    let mut last = None;
    let mut texts = Vec::new();
    for part in parts {
        let kind = match part {
            DataPart::Number(kind, _) => Some(*kind),
            _ => None,
        };
        texts.push(match part {
            DataPart::Number(kind, value) if last == Some(*kind) => {
                value.to_string()
            }
            DataPart::Number(kind, value) => format!("{kind} {value}"),
            DataPart::String(characters) => {
                format!("\"{}\"", characters.escape_ascii())
            }
            DataPart::Address(name, distance) => {
                describe_address(name, *distance)
            }
            DataPart::Zeros(count) => count_units(*count, "zero"),
            DataPart::Callback(name) => format!("callback {name}"),
            DataPart::Jump(function, name, distance) => {
                let address = describe_address(name, *distance);
                format!("callback {function}({address}, ...)")
            }
        });
        last = kind;
    }
    texts.join(", ")
}

/// Count things in words.
///
/// # Arguments
/// * `count` - How many there are.
/// * `unit` - What one of them is called.
///
/// # Returns
/// The text, such as `1 byte` or `2 bytes`.
pub fn count_units(count: i64, unit: &str) -> String {
    let end = if count == 1 { "" } else { "s" };
    format!("{count} {unit}{end}")
}

impl Display for Function {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        let results = self.results.iter().map(NumberType::to_string);
        let mut result = results.collect::<Vec<_>>().join(", ");
        if result.is_empty() {
            result = "void".to_string();
        }
        let texts = self.parameters.iter();
        let texts = texts.map(|parameter| self.describe_parameter(*parameter));
        let parameters = texts.collect::<Vec<_>>().join(", ");
        if self.is_naked {
            formatter.write_str("naked ")?;
        }
        if self.is_inline {
            formatter.write_str("inline ")?;
        }
        writeln!(formatter, "{result} {}({parameters})", self.name)?;
        // What stands in the first line is not repeated.
        let is_parameter = |index: usize| {
            self.parameters.iter().any(|parameter| match parameter {
                Parameter::Bytes(_) => false,
                Parameter::Input(variable)
                | Parameter::Output(variable)
                | Parameter::ResultAddress(variable) => *variable == index,
            })
        };
        let others = self.variables.iter().enumerate();
        let others = others.filter(|(index, _)| !is_parameter(*index));
        let others = others.map(|(_, v)| format!("{} {}", v.kind, v.name));
        let others = others.collect::<Vec<_>>().join(", ");
        if !others.is_empty() {
            writeln!(formatter, "  variables: {others}")?;
        }
        let items = self.items.iter().enumerate().filter(|(index, item)| {
            let parameter = Parameter::Bytes(*index);
            item.is_local && !self.parameters.contains(&parameter)
        });
        let items = items.map(|(_, i)| format!("{} ({})", i.name, i.size));
        let items = items.collect::<Vec<_>>().join(", ");
        if !items.is_empty() {
            writeln!(formatter, "  bytes in memory: {items}")?;
        }
        for block in &self.blocks {
            writeln!(formatter, "{}:", block.name)?;
            let steps = block.steps.iter().flat_map(|step| {
                let mut lines = vec![self.describe_step(step)];
                if let StepKind::Assembly(assembly) = &step.kind {
                    let texts = assembly.describe_text(self);
                    let texts = list_assembly_lines(&texts).into_iter();
                    lines.extend(texts.map(|line| format!("  {line}")));
                }
                lines.into_iter().map(|line| (line, step.place.line))
            });
            let end = self.describe_end(&block.end).into_iter();
            let end = end.map(|text| (text, block.place.line));
            let mut last = 0;
            for (text, line) in steps.chain(end) {
                // The line only stands where a new one begins.
                if line == last {
                    writeln!(formatter, "  {text}")?;
                } else {
                    writeln!(formatter, "  {text:<LINE_COLUMN$} line {line}")?;
                }
                last = line;
            }
        }
        Ok(())
    }
}

impl Display for Data {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self.kind {
            DataKind::Variable => "variable",
            DataKind::Constant => "constant",
            DataKind::External => "extern",
        })?;
        write!(
            formatter,
            " {}, {}",
            self.name,
            count_units(self.size, "byte")
        )?;
        if let Some(address) = self.location.get_address() {
            write!(formatter, ", at {address}")?;
        }
        let Some(parts) = &self.parts else {
            return Ok(());
        };
        write!(formatter, ": {}", describe_parts(parts))
    }
}

impl Display for NumberType {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::U8 => "u8",
            Self::I8 => "i8",
            Self::U16 => "u16",
            Self::I16 => "i16",
        })
    }
}
