//! Types and sizes.
//!
//! The parser only knows how a type was written: `f5[SIZE]`. Here it becomes a
//! known type, with a number for each size and without names from `typedef`.
//!
//! There are two questions about a struct: *is* this a type, and how large is
//! it? For a pointer, the first is enough. So a struct can have a pointer to
//! itself, but it cannot contain itself.
//!
//! The fields of a struct are in the order of the source, without gaps: the
//! Z80 can read two bytes from any address.

use std::fmt::{self, Display, Formatter};

use super::attributes::find_attribute;
use super::names::SymbolKind;
use super::{Checker, Position, Question};
use crate::messages::{MessageKind, Place};
use crate::target::{MAXIMUM_SIZE, POINTER_SIZE};
use crate::tree::{
    Direction, Expression, ExpressionKind, Function, Storage, Structure, Type,
    TypeKind,
};

/// A known type is a type whose names are all resolved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct KnownType {
    /// What it is.
    pub kind: KnownKind,
    /// Whether it can only be read. For an array, its elements say so.
    pub is_constant: bool,
}

/// A known kind says how a known type is built.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum KnownKind {
    /// No value.
    Void,
    /// `true` or `false`.
    Bool,
    /// A character.
    Char,
    /// 0 to 255.
    U8,
    /// -128 to 127.
    I8,
    /// 0 to 65535.
    U16,
    /// -32768 to 32767.
    I16,
    /// A struct with this name.
    Structure(String),
    /// The address of something.
    Pointer(Box<KnownType>),
    /// The address of a function. The name is that of the type,
    /// `function void key_callback(u8 key);`. For `on_key` as a value, it is
    /// that of the function, which says the same about a call.
    Function(String),
    /// `str[20]`, a buffer for a string with a 0 at its end, and how many bytes
    /// it has. Nothing for a parameter `str`, whose size travels with it.
    String(Option<i64>),
    /// `const str`, the address of a string that can only be read.
    StringAddress,
    /// Several of the same type, and how many. Nothing if that is open.
    Array(Box<KnownType>, Option<i64>),
    /// A number with a fraction, as `1.5`. It is no type of the language: only
    /// a struct such as `f5` can hold it.
    Fraction,
}

/// A layout says how a struct looks in memory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Layout {
    /// The fields in their order.
    pub fields: Vec<LayoutField>,
    /// How many bytes the struct has.
    pub size: i64,
}

/// A layout field is a field with its place in the struct.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct LayoutField {
    /// Its name.
    pub name: String,
    /// Its type.
    pub known: KnownType,
    /// How many bytes are in front of it.
    pub offset: i64,
}

impl KnownKind {
    /// Check whether it lies in memory as an array.
    ///
    /// # Returns
    /// True for an array and for `str[20]`, which has the characters in it.
    /// The address of the first element stands for both.
    pub fn is_array(&self) -> bool {
        matches!(self, Self::Array(..) | Self::String(_))
    }

    /// Check whether it is a string.
    ///
    /// # Returns
    /// True for `str` with and without a size, and for `const str`.
    pub fn is_string(&self) -> bool {
        matches!(self, Self::String(_) | Self::StringAddress)
    }
}

impl KnownType {
    /// Build a type that can be changed.
    ///
    /// # Arguments
    /// * `kind` - What it is.
    ///
    /// # Returns
    /// The type.
    pub fn new(kind: KnownKind) -> Self {
        let is_constant = false;
        Self { kind, is_constant }
    }

    /// Add `const` to the type.
    ///
    /// # Returns
    /// The type. For an array, its elements are constant.
    pub fn to_constant(&self) -> Self {
        let kind = match &self.kind {
            KnownKind::Array(element, count) => {
                KnownKind::Array(Box::new(element.to_constant()), *count)
            }
            kind => kind.clone(),
        };
        let is_constant = !matches!(kind, KnownKind::Array(..));
        Self { kind, is_constant }
    }

    /// Check whether something with this type can only be read.
    ///
    /// # Returns
    /// True for a `const`. For `const u8*` it is false, since the pointer can
    /// change.
    pub fn is_read_only(&self) -> bool {
        match &self.kind {
            KnownKind::Array(element, _) => element.is_read_only(),
            _ => self.is_constant,
        }
    }

    /// Check whether this is a number.
    ///
    /// # Returns
    /// True for all types with which the compiler calculates, also `char`.
    pub fn is_number(&self) -> bool {
        !self.is_condition() && self.get_range().is_some()
    }

    /// Check whether this is `bool`.
    ///
    /// # Returns
    /// True for a condition.
    pub fn is_condition(&self) -> bool {
        self.kind == KnownKind::Bool
    }

    /// Check whether this is an address.
    ///
    /// # Returns
    /// True for a pointer. An array is none, even if it becomes one easily.
    pub fn is_pointer(&self) -> bool {
        matches!(self.kind, KnownKind::Pointer(_))
    }

    /// Check whether this is an address of any kind.
    ///
    /// # Returns
    /// True for a pointer, also for one to a function, and for `const str`.
    pub fn is_address(&self) -> bool {
        self.is_pointer()
            || matches!(
                self.kind,
                KnownKind::Function(_) | KnownKind::StringAddress
            )
    }

    /// Check whether a value fits into one byte.
    ///
    /// # Returns
    /// True for `u8` and the like, false for 16 bits and everything else.
    pub fn has_8_bits(&self) -> bool {
        matches!(
            self.kind,
            KnownKind::Bool | KnownKind::Char | KnownKind::U8 | KnownKind::I8
        )
    }

    /// Get the values that the type can have.
    ///
    /// # Returns
    /// The least and the largest one, or nothing if it is no single number.
    pub fn get_range(&self) -> Option<(i64, i64)> {
        match self.kind {
            KnownKind::Bool => Some((0, 1)),
            KnownKind::Char | KnownKind::U8 => Some((0, 0xFF)),
            KnownKind::I8 => Some((-0x80, 0x7F)),
            KnownKind::U16 => Some((0, 0xFFFF)),
            KnownKind::I16 => Some((-0x8000, 0x7FFF)),
            _ => None,
        }
    }
}

impl Checker<'_> {
    /// Work out all that is asked about a symbol, and report its mistakes.
    ///
    /// # Arguments
    /// * `index` - The symbol.
    pub(super) fn resolve_symbol(&mut self, index: usize) {
        let symbol = self.symbols[index];
        self.position = Position {
            source: symbol.source,
            ..Position::default()
        };
        match symbol.kind {
            SymbolKind::Function(function) => {
                self.resolve_function(function, function.body.is_none());
            }
            SymbolKind::FunctionType(function) => {
                self.resolve_function(function, false);
            }
            SymbolKind::Variable(variables, variable) => {
                let known = self.find_type(index);
                self.verify_start_value(
                    variables.storage,
                    variable,
                    known.as_ref(),
                );
                if self.is_number_constant(index) {
                    self.find_symbol_value(index);
                } else if let Some(value) = &variable.value {
                    let value = self.check_stored_value(value, known.as_ref());
                    if let Some(value) = value {
                        self.start_values.insert(index, value);
                    }
                }
            }
            SymbolKind::EnumValue(..) => {
                self.find_symbol_value(index);
            }
            SymbolKind::Structure(_) => {
                self.find_layout(index);
            }
            SymbolKind::Alias(alias) => {
                let kind = self.find_type(index).map(|known| known.kind);
                match kind {
                    Some(KnownKind::Array(_, None)) => {
                        self.report_open_array(alias.wanted.place);
                    }
                    Some(KnownKind::String(None)) => {
                        self.report_open_string(alias.wanted.place);
                    }
                    _ => {}
                }
            }
            // The entries of a section are checked in `sections`.
            SymbolKind::Section(_) | SymbolKind::Overridden(_) => {}
        }
    }

    /// Resolve the types of a function.
    ///
    /// # Arguments
    /// * `function` - The function.
    /// * `is_external` - Whether its code exists already.
    ///
    /// # Details
    /// The types of the parameters are found again when the function is
    /// checked. The answers are the same, and mistakes are only noted once.
    fn resolve_function(&mut self, function: &Function, is_external: bool) {
        let place = function.result.place;
        if let Some(result) = self.resolve_type(&function.result) {
            if let KnownKind::Array(..) = result.kind {
                let text = format!(
                    "{} cannot return an array, only its address or a struct",
                    function.name
                );
                self.report(place, MessageKind::WrongType, text);
            } else if let KnownKind::String(size) = result.kind {
                self.verify_string_result(size, is_external, place);
            } else if result.kind != KnownKind::Void {
                self.measure_type(&result, place);
            }
        }
        for parameter in &function.parameters {
            let place = parameter.wanted.place;
            let known = self.resolve_type(&parameter.wanted);
            if let Some(known) = known {
                if known.kind.is_string() {
                    self.verify_string_parameter(
                        parameter,
                        &known,
                        is_external,
                    );
                    continue;
                }
                if let KnownKind::Array(element, None) = &known.kind {
                    // The bytes themselves stand behind the call, and the
                    // argument says how many there are.
                    let attributes = &parameter.attributes;
                    if find_attribute(attributes, "atreturnaddress").is_none() {
                        self.report_open_parameter(&known, element, place);
                    }
                    continue;
                }
                self.measure_type(&known, place);
                let is_single = !matches!(
                    known.kind,
                    KnownKind::Structure(_) | KnownKind::Array(..)
                );
                if parameter.direction == Direction::Out && !is_single {
                    let text = format!(
                        "an out parameter is a single value, not {known}; for \
                         more, a pointer is possible"
                    );
                    self.report(place, MessageKind::WrongType, text);
                }
            }
        }
    }

    /// Find the type of a symbol.
    ///
    /// # Arguments
    /// * `index` - A variable, constant or `typedef`.
    ///
    /// # Returns
    /// The type. Nothing after a mistake, or if it is something else.
    pub(super) fn find_type(&mut self, index: usize) -> Option<KnownType> {
        if let Some(answer) = self.types.get(&index) {
            return answer.clone();
        }
        if !self.begin_step(Question::Type, index) {
            return None;
        }
        let answer = match self.symbols[index].kind {
            SymbolKind::Alias(alias) => self.resolve_type(&alias.wanted),
            SymbolKind::Variable(variables, variable) => self
                .resolve_variable_type(
                    &variables.wanted,
                    variables.storage,
                    variable.value.as_ref(),
                ),
            _ => None,
        };
        self.end_step();
        self.types.insert(index, answer.clone());
        answer
    }

    /// Resolve the type of a variable, and verify that it has a size.
    ///
    /// # Arguments
    /// * `wanted` - The type as it was written.
    /// * `storage` - Where the variable is. An `extern` one can have an open
    ///   size.
    /// * `value` - Its start value. For `u8[] a = { 1, 2 }` it gives the size.
    ///
    /// # Returns
    /// The type, or nothing after a mistake.
    pub(super) fn resolve_variable_type(
        &mut self,
        wanted: &Type,
        storage: Storage,
        value: Option<&Expression>,
    ) -> Option<KnownType> {
        let mut known = self.resolve_type(wanted)?;
        if let KnownKind::Array(_, count @ None) = &mut known.kind {
            *count = match value.map(|value| &value.kind) {
                Some(ExpressionKind::List(values)) => Some(values.len() as i64),
                // A 0 is added at the end.
                Some(ExpressionKind::StringConstant(characters)) => {
                    Some(characters.len() as i64 + 1)
                }
                _ => None,
            };
            if count.is_none() && storage == Storage::External {
                return Some(known);
            }
        }
        if let (KnownKind::String(size @ None), Some(value)) =
            (&mut known.kind, value)
        {
            *size = Some(self.find_string_size_for(value)?);
        }
        self.measure_type(&known, wanted.place)?;
        Some(known)
    }

    /// Resolve a type as it was written.
    ///
    /// # Arguments
    /// * `wanted` - The type.
    ///
    /// # Returns
    /// The known type, or nothing after a mistake.
    pub(super) fn resolve_type(&mut self, wanted: &Type) -> Option<KnownType> {
        let kind = match &wanted.kind {
            TypeKind::Void => KnownKind::Void,
            TypeKind::Bool => KnownKind::Bool,
            TypeKind::Char => KnownKind::Char,
            TypeKind::U8 => KnownKind::U8,
            TypeKind::I8 => KnownKind::I8,
            TypeKind::U16 => KnownKind::U16,
            TypeKind::I16 => KnownKind::I16,
            TypeKind::String if wanted.is_constant => KnownKind::StringAddress,
            TypeKind::String => KnownKind::String(None),
            TypeKind::Named(name) => {
                let known = self.resolve_type_name(name, wanted.place)?;
                return Some(if wanted.is_constant {
                    known.to_constant()
                } else {
                    known
                });
            }
            TypeKind::Pointer(target) => {
                let known = self.resolve_type(target)?;
                if let KnownKind::Array(_, None) = known.kind {
                    self.report_open_array(target.place);
                    return None;
                }
                if let KnownKind::String(None) = known.kind {
                    self.report_open_string(target.place);
                    return None;
                }
                KnownKind::Pointer(Box::new(known))
            }
            // The last brackets of a str are its size, not a number of strings.
            TypeKind::Array(element, size)
                if element.kind == TypeKind::String && !element.is_constant =>
            {
                KnownKind::String(Some(
                    self.find_string_size(size, element.place)?,
                ))
            }
            TypeKind::Array(element, size) => {
                let count = match size {
                    Some(size) => Some(self.find_count(size)?),
                    None => None,
                };
                let known = self.resolve_type(element)?;
                match known.kind {
                    KnownKind::Void => {
                        self.report_void(element.place);
                        return None;
                    }
                    KnownKind::Array(_, None) => {
                        self.report_open_array(element.place);
                        return None;
                    }
                    KnownKind::String(None) => {
                        self.report_open_string(element.place);
                        return None;
                    }
                    _ => KnownKind::Array(Box::new(known), count),
                }
            }
        };
        let is_constant = wanted.is_constant;
        Some(KnownType { kind, is_constant })
    }

    /// Find the type that a name stands for.
    ///
    /// # Arguments
    /// * `name` - The name.
    /// * `place` - Where it is used.
    ///
    /// # Returns
    /// The type, or nothing after a mistake.
    fn resolve_type_name(
        &mut self,
        name: &str,
        place: Place,
    ) -> Option<KnownType> {
        let Some((index, symbol)) = self.find_symbol(name) else {
            let text = format!("there is no type {name}");
            self.report(place, MessageKind::UnknownName, text);
            return None;
        };
        match symbol.kind {
            SymbolKind::Structure(_) => {
                let kind = KnownKind::Structure(name.to_string());
                Some(KnownType::new(kind))
            }
            SymbolKind::FunctionType(_) => {
                let kind = KnownKind::Function(name.to_string());
                Some(KnownType::new(kind))
            }
            SymbolKind::Alias(_) => self.find_type(index),
            kind => {
                let text = format!("{name} is {}, not a type", kind.describe());
                self.report(place, MessageKind::WrongName, text);
                None
            }
        }
    }

    /// Calculate how many elements an array has.
    ///
    /// # Arguments
    /// * `size` - What stands in the brackets.
    ///
    /// # Returns
    /// The number, or nothing after a mistake.
    fn find_count(&mut self, size: &Expression) -> Option<i64> {
        let count = self.calculate_constant(size)?;
        if (1..=MAXIMUM_SIZE).contains(&count) {
            return Some(count);
        }
        let text = format!(
            "an array can have 1 to {MAXIMUM_SIZE} elements, not {count}"
        );
        self.report(size.place, MessageKind::WrongSize, text);
        None
    }

    /// Find out how many bytes a type has.
    ///
    /// # Arguments
    /// * `known` - The type.
    /// * `place` - Where it is used, for a message.
    ///
    /// # Returns
    /// The size, or nothing after a mistake.
    pub(super) fn measure_type(
        &mut self,
        known: &KnownType,
        place: Place,
    ) -> Option<i64> {
        match &known.kind {
            KnownKind::Void => {
                self.report_void(place);
                None
            }
            KnownKind::Bool
            | KnownKind::Char
            | KnownKind::U8
            | KnownKind::I8 => Some(1),
            KnownKind::U16 | KnownKind::I16 => Some(2),
            KnownKind::Pointer(_)
            | KnownKind::Function(_)
            | KnownKind::StringAddress => Some(POINTER_SIZE),
            KnownKind::String(Some(size)) => Some(*size),
            KnownKind::String(None) => {
                self.report_open_string(place);
                None
            }
            KnownKind::Structure(name) => {
                let (index, _) = self.find_symbol(name)?;
                Some(self.find_layout(index)?.size)
            }
            KnownKind::Array(_, None) => {
                self.report_open_array(place);
                None
            }
            KnownKind::Fraction => None,
            KnownKind::Array(element, Some(count)) => {
                let size = self.measure_type(element, place)? * count;
                self.verify_size(size, place)
            }
        }
    }

    /// Get how many bytes a type has, in a program without mistakes.
    ///
    /// # Arguments
    /// * `kind` - The type.
    ///
    /// # Returns
    /// The size. 0 if it has none, as an array whose size is open.
    pub(crate) fn get_size(&self, kind: &KnownKind) -> i64 {
        match kind {
            KnownKind::Void
            | KnownKind::Fraction
            | KnownKind::String(None)
            | KnownKind::Array(_, None) => 0,
            KnownKind::Bool
            | KnownKind::Char
            | KnownKind::U8
            | KnownKind::I8 => 1,
            KnownKind::U16 | KnownKind::I16 => 2,
            KnownKind::Pointer(_)
            | KnownKind::Function(_)
            | KnownKind::StringAddress => POINTER_SIZE,
            KnownKind::String(Some(size)) => *size,
            KnownKind::Structure(_) => {
                self.get_layout(kind).map_or(0, |layout| layout.size)
            }
            KnownKind::Array(element, Some(count)) => {
                self.get_size(&element.kind) * count
            }
        }
    }

    /// List the types of the fields of a struct.
    ///
    /// # Arguments
    /// * `kind` - The struct.
    ///
    /// # Returns
    /// The types in the order of the fields. None if it is no struct.
    pub(crate) fn list_fields(&self, kind: &KnownKind) -> Vec<KnownKind> {
        let fields = self.get_layout(kind).into_iter();
        let fields = fields.flat_map(|layout| &layout.fields);
        fields.map(|field| field.known.kind.clone()).collect()
    }

    /// List the names of the fields of a struct.
    ///
    /// # Arguments
    /// * `kind` - The struct.
    ///
    /// # Returns
    /// The names in their order. None if it is no struct.
    pub(crate) fn list_field_names(&self, kind: &KnownKind) -> Vec<String> {
        let fields = self.get_layout(kind).into_iter();
        let fields = fields.flat_map(|layout| &layout.fields);
        fields.map(|field| field.name.clone()).collect()
    }

    /// Get how far a field is from the beginning of its struct.
    ///
    /// # Arguments
    /// * `kind` - The struct.
    /// * `name` - The field.
    ///
    /// # Returns
    /// How many bytes are in front of it.
    pub(crate) fn get_offset(&self, kind: &KnownKind, name: &str) -> i64 {
        let layout = self.get_layout(kind);
        let mut fields = layout.into_iter().flat_map(|l| &l.fields);
        let field = fields.find(|field| field.name == name);
        field.map_or(0, |field| field.offset)
    }

    /// Get the layout of a struct that was found already.
    ///
    /// # Arguments
    /// * `kind` - The struct.
    ///
    /// # Returns
    /// Its layout, or nothing if it is no struct.
    fn get_layout(&self, kind: &KnownKind) -> Option<&Layout> {
        let KnownKind::Structure(name) = kind else {
            return None;
        };
        let (index, _) = self.find_symbol(name)?;
        self.layouts.get(&index)?.as_ref()
    }

    /// Verify that a size is possible.
    ///
    /// # Arguments
    /// * `size` - The size in bytes.
    /// * `place` - Where to report it if it is not.
    ///
    /// # Returns
    /// The size, or nothing if it is too large.
    fn verify_size(&mut self, size: i64, place: Place) -> Option<i64> {
        if size <= MAXIMUM_SIZE {
            return Some(size);
        }
        let text = format!(
            "this has {size} bytes, but only {MAXIMUM_SIZE} are possible"
        );
        self.report(place, MessageKind::WrongSize, text);
        None
    }

    /// Find out how a struct looks in memory.
    ///
    /// # Arguments
    /// * `index` - The symbol of the struct.
    ///
    /// # Returns
    /// Its layout, or nothing after a mistake.
    pub(super) fn find_layout(&mut self, index: usize) -> Option<Layout> {
        if let Some(answer) = self.layouts.get(&index) {
            return answer.clone();
        }
        let SymbolKind::Structure(structure) = self.symbols[index].kind else {
            return None;
        };
        if !self.begin_step(Question::Layout, index) {
            return None;
        }
        let answer = self.build_layout(structure);
        self.end_step();
        self.layouts.insert(index, answer.clone());
        answer
    }

    /// Put the fields of a struct one behind the other.
    ///
    /// # Arguments
    /// * `structure` - The struct.
    ///
    /// # Returns
    /// Its layout, or nothing after a mistake.
    fn build_layout(&mut self, structure: &Structure) -> Option<Layout> {
        let name = &structure.name;
        if structure.fields.is_empty() {
            let text = format!("{name} needs at least one field");
            self.report(structure.place, MessageKind::WrongSize, text);
            return None;
        }
        let mut fields: Vec<LayoutField> = Vec::new();
        let mut size = 0;
        let mut is_complete = true;
        for (index, field) in structure.fields.iter().enumerate() {
            let mut earlier = structure.fields[..index].iter();
            if let Some(first) = earlier.find(|other| other.name == field.name)
            {
                let text = format!(
                    "{name} has a field {} already, in line {}",
                    field.name, first.place.line
                );
                self.report(field.place, MessageKind::TakenName, text);
            }
            let known = self.resolve_type(&field.wanted);
            let measured = known.and_then(|known| {
                let size = self.measure_type(&known, field.wanted.place)?;
                Some((known, size))
            });
            let Some((known, field_size)) = measured else {
                is_complete = false;
                continue;
            };
            fields.push(LayoutField {
                name: field.name.clone(),
                known,
                offset: size,
            });
            size += field_size;
        }
        if !is_complete {
            return None;
        }
        let size = self.verify_size(size, structure.place)?;
        Some(Layout { fields, size })
    }

    /// Report that something has the type `void`.
    ///
    /// # Arguments
    /// * `place` - Where the type is.
    fn report_void(&mut self, place: Place) {
        let text = "void is only for functions without a result, and for \
                    void*, an address of anything";
        self.report(place, MessageKind::WrongType, text.to_string());
    }

    /// Report that the size of an array is missing.
    ///
    /// # Arguments
    /// * `place` - Where the type is.
    fn report_open_array(&mut self, place: Place) {
        let text = "the size of the array is missing; only the first size of \
                    a variable can be left out, if values or a string follow";
        self.report(place, MessageKind::WrongSize, text.to_string());
    }

    /// Report a parameter such as `u8[] a` without `[atreturnaddress]`.
    ///
    /// # Arguments
    /// * `known` - Its type.
    /// * `element` - The type of the elements.
    /// * `place` - Where it is.
    fn report_open_parameter(
        &mut self,
        known: &KnownType,
        element: &KnownType,
        place: Place,
    ) {
        let pointer = KnownType {
            kind: KnownKind::Pointer(Box::new(element.to_constant())),
            is_constant: false,
        };
        let text = format!(
            "{known} is only possible with [atreturnaddress], for bytes that \
             stand behind the call; {pointer} takes arrays of any size"
        );
        self.report(place, MessageKind::WrongSize, text);
    }
}

impl Display for KnownType {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        // As in the source: the outer size first, behind the element.
        let mut element = self;
        let mut sizes = String::new();
        while let KnownKind::Array(inner, count) = &element.kind {
            let count = count.map(|count| count.to_string());
            sizes += &format!("[{}]", count.unwrap_or_default());
            element = inner;
        }
        if let KnownKind::Pointer(target) = &element.kind {
            let word = if element.is_constant { " const" } else { "" };
            return write!(formatter, "{target}*{word}{sizes}");
        }
        if let KnownKind::String(Some(size)) = &element.kind {
            sizes += &format!("[{size}]");
        }
        let name = match &element.kind {
            KnownKind::Void => "void",
            KnownKind::Bool => "bool",
            KnownKind::Char => "char",
            KnownKind::U8 => "u8",
            KnownKind::I8 => "i8",
            KnownKind::U16 => "u16",
            KnownKind::I16 => "i16",
            KnownKind::Structure(name) | KnownKind::Function(name) => name,
            KnownKind::Fraction => "a number with a fraction",
            KnownKind::String(_) => "str",
            // The word belongs to it.
            KnownKind::StringAddress => {
                return write!(formatter, "const str{sizes}");
            }
            KnownKind::Pointer(_) | KnownKind::Array(..) => "",
        };
        let word = if element.is_constant { "const " } else { "" };
        write!(formatter, "{word}{name}{sizes}")
    }
}

impl Display for KnownKind {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        KnownType::new(self.clone()).fmt(formatter)
    }
}

#[cfg(test)]
#[path = "../../tests/unit/checker/test_types.rs"]
mod tests;
