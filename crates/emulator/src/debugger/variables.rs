//! Types and variables of a compiler, from the debug file.
//!
//! The assembler describes the format in `assembler::debug_file`. Types name
//! each other by numbers, so a struct can have a pointer to itself.

use std::collections::BTreeMap;
use std::ops::Range;

/// A variable type says how the bytes of a variable are to be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VariableType {
    /// A number.
    Number {
        /// How the source writes the type, such as `u8`.
        name: String,
        /// How many bytes it has.
        size: u16,
        /// Whether it can be negative.
        is_signed: bool,
    },
    /// `true` or `false`.
    Truth,
    /// A character.
    Character,
    /// Nothing that has a value, as in `void*`.
    Void,
    /// The address of a function.
    Function,
    /// The address of something with this type.
    Pointer(usize),
    /// Several of this type. 0 if nobody knows how many.
    Array(usize, u16),
    /// A string in so many characters of this type, with the 0 at its end. 0
    /// if the size is in a variable of its own, see `name_size`.
    String(usize, u16),
    /// The address of a string with characters of this type.
    StringAddress(usize),
    /// A struct.
    Structure {
        /// Its name.
        name: String,
        /// How many bytes it has.
        size: u16,
        /// Its fields.
        fields: Vec<VariableField>,
    },
}

/// A variable field is a field of a struct.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VariableField {
    /// Its name.
    pub name: String,
    /// Its type.
    pub kind: usize,
    /// How many bytes are in front of it.
    pub offset: u16,
}

/// A variable place says where a variable is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VariablePlace {
    /// At an address.
    Address(u16),
    /// At a distance from `IX`.
    Frame(i16),
    /// Somewhere else. Its address is at a distance from `IX`.
    Reference(i16),
}

/// A source variable is a variable at one of its places.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceVariable {
    /// Its name.
    pub name: String,
    /// Its type.
    pub kind: usize,
    /// Where it is.
    pub place: VariablePlace,
    /// The code for which this is right. Nothing if the whole program knows
    /// the variable.
    pub code: Option<Range<u32>>,
}

impl SourceVariable {
    /// Name the variable that has the size of this one.
    ///
    /// # Returns
    /// The name, `line.size` for the string `line`. No name of the source has
    /// a point.
    pub fn name_size(&self) -> String {
        format!("{}.size", self.name)
    }

    /// Check whether the source has this variable.
    ///
    /// # Returns
    /// False if the compiler has added it, as `line.size`.
    pub fn is_in_source(&self) -> bool {
        !self.name.contains('.')
    }
}

/// A variable table has the types and variables of one program.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct VariableTable {
    types: BTreeMap<usize, VariableType>,
    variables: Vec<SourceVariable>,
}

impl VariableTable {
    /// Add a type.
    ///
    /// # Arguments
    /// * `text` - Its number and its description.
    ///
    /// # Returns
    /// Nothing if the text is damaged.
    pub(super) fn add_type(&mut self, text: &str) -> Option<()> {
        let mut words = text.split(' ');
        let number = words.next()?.parse().ok()?;
        let name = words.next()?;
        let mut read_number = || words.next()?.parse::<u16>().ok();
        let build_number = |size, is_signed| VariableType::Number {
            name: name.to_string(),
            size,
            is_signed,
        };
        let kind = match name {
            "u8" => build_number(1, false),
            "i8" => build_number(1, true),
            "u16" => build_number(2, false),
            "i16" => build_number(2, true),
            "bool" => VariableType::Truth,
            "char" => VariableType::Character,
            "void" => VariableType::Void,
            "function" => VariableType::Function,
            "pointer" => VariableType::Pointer(read_number()?.into()),
            "array" => {
                VariableType::Array(read_number()?.into(), read_number()?)
            }
            "string" => {
                VariableType::String(read_number()?.into(), read_number()?)
            }
            "string_address" => {
                VariableType::StringAddress(read_number()?.into())
            }
            "struct" => {
                let size = read_number()?;
                let name = words.next()?.to_string();
                let fields = words.map(|field| {
                    let mut parts = field.splitn(3, ':');
                    Some(VariableField {
                        offset: parts.next()?.parse().ok()?,
                        kind: parts.next()?.parse().ok()?,
                        name: parts.next()?.to_string(),
                    })
                });
                let fields = fields.collect::<Option<_>>()?;
                VariableType::Structure { name, size, fields }
            }
            // A newer compiler may know more. Its variables are left out.
            _ => return Some(()),
        };
        self.types.insert(number, kind);
        Some(())
    }

    /// Add a variable.
    ///
    /// # Arguments
    /// * `code` - The code for which its place is right.
    /// * `text` - The number of its type, its place and its name.
    ///
    /// # Returns
    /// Nothing if the text is damaged.
    pub(super) fn add_variable(
        &mut self,
        code: Range<u32>,
        text: &str,
    ) -> Option<()> {
        let mut words = text.splitn(4, ' ');
        let kind = words.next()?.parse().ok()?;
        let (word, value) = (words.next()?, words.next()?);
        let place = match word {
            "address" => {
                VariablePlace::Address(u16::from_str_radix(value, 16).ok()?)
            }
            "frame" => VariablePlace::Frame(value.parse().ok()?),
            "reference" => VariablePlace::Reference(value.parse().ok()?),
            _ => return Some(()),
        };
        self.variables.push(SourceVariable {
            name: words.next()?.to_string(),
            kind,
            place,
            code: (code != (0..0x10000)).then_some(code),
        });
        Some(())
    }

    /// Get a type.
    ///
    /// # Arguments
    /// * `number` - Its number.
    ///
    /// # Returns
    /// The type, or nothing if there is none.
    pub fn get_type(&self, number: usize) -> Option<&VariableType> {
        self.types.get(&number)
    }

    /// List the variables that only the code at an address knows.
    ///
    /// # Arguments
    /// * `address` - The address.
    ///
    /// # Returns
    /// The variables, as the program lists them.
    pub fn list_locals(&self, address: u16) -> Vec<&SourceVariable> {
        let is_known = |variable: &&SourceVariable| {
            let code = variable.code.as_ref();
            code.is_some_and(|code| code.contains(&address.into()))
        };
        self.variables.iter().filter(is_known).collect()
    }

    /// List the variables that the whole program knows.
    ///
    /// # Returns
    /// The variables in the order of the source.
    pub fn list_globals(&self) -> Vec<&SourceVariable> {
        let variables = self.variables.iter();
        variables.filter(|v| v.code.is_none()).collect()
    }

    /// Measure a type.
    ///
    /// # Arguments
    /// * `number` - Its number.
    ///
    /// # Returns
    /// How many bytes it has. 0 if this is not known.
    pub fn get_size(&self, number: usize) -> u16 {
        // Arrays can be in arrays, but a damaged file could have a circle.
        let mut number = number;
        let mut count: u16 = 1;
        for _ in 0..=self.types.len() {
            let size = match self.types.get(&number) {
                Some(
                    VariableType::Array(element, elements)
                    | VariableType::String(element, elements),
                ) => {
                    count = count.wrapping_mul(*elements);
                    number = *element;
                    continue;
                }
                None | Some(VariableType::Void) => 0,
                Some(VariableType::Number { size, .. }) => *size,
                Some(VariableType::Truth | VariableType::Character) => 1,
                Some(
                    VariableType::Function
                    | VariableType::Pointer(_)
                    | VariableType::StringAddress(_),
                ) => 2,
                Some(VariableType::Structure { size, .. }) => *size,
            };
            return count.wrapping_mul(size);
        }
        0
    }

    /// Describe a type as the source writes it.
    ///
    /// # Arguments
    /// * `number` - Its number.
    ///
    /// # Returns
    /// A text such as `u8*` or `Ball[3]`.
    pub fn describe_type(&self, number: usize) -> String {
        let mut number = number;
        // What stands behind the innermost type, from the right to the left.
        let mut suffixes: Vec<String> = Vec::new();
        let mut counts = String::new();
        for _ in 0..=self.types.len() {
            let name = match self.types.get(&number) {
                Some(VariableType::Array(element, count)) => {
                    // The outer count is the first one: u8[2][3] has 2 rows.
                    counts += &match count {
                        0 => "[]".to_string(),
                        count => format!("[{count}]"),
                    };
                    number = *element;
                    continue;
                }
                Some(VariableType::Pointer(target)) => {
                    suffixes.push(std::mem::take(&mut counts));
                    suffixes.push("*".to_string());
                    number = *target;
                    continue;
                }
                Some(VariableType::String(_, count)) => {
                    if *count > 0 {
                        counts += &format!("[{count}]");
                    }
                    "str"
                }
                Some(VariableType::StringAddress(_)) => "const str",
                None => "?",
                Some(VariableType::Number { name, .. }) => name,
                Some(VariableType::Truth) => "bool",
                Some(VariableType::Character) => "char",
                Some(VariableType::Void) => "void",
                Some(VariableType::Function) => "function",
                Some(VariableType::Structure { name, .. }) => name,
            };
            suffixes.push(counts);
            suffixes.reverse();
            return format!("{name}{}", suffixes.concat());
        }
        "?".to_string()
    }
}
