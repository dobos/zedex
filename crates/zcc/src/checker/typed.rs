//! Expressions with their types.
//!
//! The tree of the parser says what was written, this one says what happens.
//! For `u16 a = b + 1`, where `b` is a `u8`:
//!
//! ```text
//! convert: u16
//! └─ +: u8
//!    ├─ b: u8
//!    └─ 1: u8
//! ```
//!
//! - Each part has a type, and both sides of an operator have the same one.
//! - Each conversion is a part of its own, silent ones and casts alike.
//! - Constants are numbers, and `ball->x` is `(*ball).x`.
//! - An operator between structs is a call of its function.
//!
//! Beside the type, four facts are noted, which only the checker needs:
//!
//! - The *range* of a number: `b & 7` has 0 to 7, whatever `b` is.
//! - Whether it is *flexible*: `5` has no type of its own, it takes that of
//!   the other side.
//! - Whether it is a value of an `enum`, as it is written. `FIRE` also becomes
//!   a `char`, but `FIRE + 1` is a number like any other.
//! - Whether it is *cut*: `b + 1` can be 256, but only 8 bits are left. In C,
//!   it would be 256. As long as only the lower 8 bits are used, this makes no
//!   difference. Where it does, there is a warning.

use super::types::{KnownKind, KnownType};
use crate::messages::Place;
use crate::tree::{BinaryOperation, Overflow, StepOperation, UnaryOperation};

/// A typed expression is one whose type is known.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Typed {
    /// What it is.
    pub kind: TypedKind,
    /// Its type.
    pub known: KnownType,
    /// Where it is in the source. For an operation, where its sign is.
    pub place: Place,
    /// The least and the largest value that it can have. Both are 0 if it is
    /// no number.
    pub range: (i64, i64),
    /// Whether it takes the type of the other side.
    pub is_flexible: bool,
    /// Whether it is a value of an `enum`, which also becomes a `char`.
    pub is_enum_value: bool,
    /// Whether it can differ from the same calculation with 16 bits.
    pub is_cut: bool,
}

/// A typed kind says how a value comes about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum TypedKind {
    /// A number that is known when compiling, also a character or `true`.
    Constant(i64),
    /// A number with a fraction, as it was written.
    Fraction(String),
    /// A string. A 0 follows in memory.
    StringConstant(Vec<u8>),
    /// A variable or parameter. If it is a local one, with its place among the
    /// locals of the function: two blocks can have variables with one name.
    Name(String, Option<usize>),
    /// The address of a function.
    Function(String),
    /// The size of the buffer behind a parameter `str`, by its place among the
    /// locals. The caller passes it, so only the running program knows it.
    StringSize(usize),
    /// The values of an array or struct. If there are too few, 0 follows.
    List(Vec<Typed>),
    /// Strings and characters that become one string.
    Concatenation(Vec<Typed>),
    /// A value as a string, made by this call, and what happens if it does not
    /// fit. With stars, it can also be a constant string.
    FormattedValue(Box<Typed>, Overflow),
    /// A string with exactly so many characters: spaces fill the rest, and what
    /// is too long is cut off. If the number is negative, the string stands on
    /// the left side.
    AlignedString(Box<Typed>, i64),
    /// A copy of a string in a place of its own, made by a cast. The compiler
    /// makes one if a string in pieces has something that can change, also of a
    /// struct.
    Copy(Box<Typed>),
    /// The address of a function that gives this string piece by piece. It is a
    /// `const str`, which is one piece, or a concatenated string.
    StringPieces(Box<Typed>),
    /// An operation with one value.
    Unary(UnaryOperation, Box<Typed>),
    /// An operation with two values.
    Binary(BinaryOperation, Box<Typed>, Box<Typed>),
    /// The second value is stored in the first one. With an operation, it is
    /// first calculated with the old value.
    Assign(Option<BinaryOperation>, Box<Typed>, Box<Typed>),
    /// A variable changes by 1, a pointer by one element.
    Step(StepOperation, Box<Typed>),
    /// One of two values.
    Conditional(Box<Typed>, Box<Typed>, Box<Typed>),
    /// The same value with another type.
    Convert(Box<Typed>),
    /// An element of an array, or of what a pointer points to.
    Element(Box<Typed>, Box<Typed>),
    /// A field of a struct.
    Field(Box<Typed>, String),
    /// A call of a function of the program. If a pointer leads to it, the name
    /// is that of its type.
    Call(String, Vec<Typed>, CallForm),
    /// `out` alone, a result that is not needed.
    IgnoredResult,
}

/// A call form says how a call is written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CallForm {
    /// With the name of the function, or as a conversion.
    Named,
    /// As an operator between structs.
    Operator,
    /// The same, but the second argument stands first: `a > b` is
    /// `is_less(b, a)`, and `a` is calculated first.
    SwappedOperator,
    /// With this function pointer. It is calculated before the arguments.
    Pointer(Box<Typed>),
}

impl Typed {
    /// Build an expression with all values that its type has.
    ///
    /// # Arguments
    /// * `kind` - What it is.
    /// * `known` - Its type.
    /// * `place` - Where it is.
    ///
    /// # Returns
    /// The expression, neither flexible nor cut.
    pub fn new(kind: TypedKind, known: KnownType, place: Place) -> Self {
        let range = known.get_range().unwrap_or((0, 0));
        Self {
            kind,
            known,
            place,
            range,
            is_flexible: false,
            is_enum_value: false,
            is_cut: false,
        }
    }

    /// Build a constant that takes the type of the other side.
    ///
    /// # Arguments
    /// * `value` - The value.
    /// * `kind` - Its type if there is no other side.
    /// * `place` - Where it is.
    ///
    /// # Returns
    /// The expression.
    pub fn from_value(value: i64, kind: KnownKind, place: Place) -> Self {
        let kind_of_value = TypedKind::Constant(value);
        let mut typed = Self::new(kind_of_value, KnownType::new(kind), place);
        typed.range = (value, value);
        typed.is_flexible = true;
        typed
    }

    /// Get the value of a constant.
    ///
    /// # Returns
    /// The value, or nothing if it is something else.
    pub fn get_value(&self) -> Option<i64> {
        match self.kind {
            TypedKind::Constant(value) => Some(value),
            _ => None,
        }
    }

    /// Check whether it is a constant that can stand for an address.
    ///
    /// # Returns
    /// True for whole numbers, but not for characters.
    pub fn is_address_constant(&self) -> bool {
        self.get_value().is_some()
            && self.known.is_number()
            && self.known.kind != KnownKind::Char
    }

    /// Get the values that count when a type is chosen for it.
    ///
    /// # Returns
    /// The real ones if it is flexible, otherwise all of its type.
    pub fn get_wanted_range(&self) -> (i64, i64) {
        if self.is_flexible {
            self.range
        } else {
            self.known.get_range().unwrap_or(self.range)
        }
    }

    /// List the expressions that it consists of.
    ///
    /// # Returns
    /// The parts directly in it, in the order of the source.
    pub fn list_parts(&self) -> Vec<&Self> {
        match &self.kind {
            TypedKind::Constant(_)
            | TypedKind::Fraction(_)
            | TypedKind::StringConstant(_)
            | TypedKind::Name(..)
            | TypedKind::Function(_)
            | TypedKind::StringSize(_)
            | TypedKind::IgnoredResult => vec![],
            TypedKind::Step(_, inner)
            | TypedKind::Unary(_, inner)
            | TypedKind::Convert(inner)
            | TypedKind::Copy(inner)
            | TypedKind::StringPieces(inner)
            | TypedKind::AlignedString(inner, _)
            | TypedKind::FormattedValue(inner, _)
            | TypedKind::Field(inner, _) => vec![inner],
            TypedKind::Assign(_, first, second)
            | TypedKind::Binary(_, first, second)
            | TypedKind::Element(first, second) => vec![first, second],
            TypedKind::Conditional(condition, yes, no) => {
                vec![condition, yes, no]
            }
            TypedKind::Call(_, values, CallForm::SwappedOperator) => {
                values.iter().rev().collect()
            }
            TypedKind::Call(_, values, CallForm::Pointer(pointer)) => {
                std::iter::once(&**pointer).chain(values).collect()
            }
            TypedKind::List(values)
            | TypedKind::Concatenation(values)
            | TypedKind::Call(_, values, _) => values.iter().collect(),
        }
    }

    /// Check whether something can change while it is calculated.
    ///
    /// # Returns
    /// True if there is an assignment, a step or a call in it.
    pub fn has_effect(&self) -> bool {
        matches!(
            self.kind,
            TypedKind::Assign(..) | TypedKind::Step(..) | TypedKind::Call(..)
        ) || self.list_parts().into_iter().any(Self::has_effect)
    }

    /// Check whether it is known when compiling, as a start value.
    ///
    /// # Returns
    /// True for numbers, strings, addresses of strings and functions, and
    /// lists of them. Addresses of variables do not count here, they only cost
    /// one step.
    pub fn is_known(&self) -> bool {
        match &self.kind {
            TypedKind::Constant(_)
            | TypedKind::StringConstant(_)
            | TypedKind::Function(_) => true,
            TypedKind::Convert(inner) => {
                matches!(
                    inner.kind,
                    TypedKind::StringConstant(_) | TypedKind::Function(_)
                )
            }
            TypedKind::List(values) => values.iter().all(Self::is_known),
            _ => false,
        }
    }

    /// Check whether it is something in memory.
    ///
    /// # Returns
    /// True for what can have an address, or stand in front of a `=` if it is
    /// no constant.
    pub fn is_in_memory(&self) -> bool {
        match &self.kind {
            TypedKind::Name(..) => true,
            TypedKind::Unary(UnaryOperation::Follow, _) => true,
            TypedKind::Element(array, _) => {
                matches!(array.known.kind, KnownKind::Pointer(_))
                    || array.is_in_memory()
            }
            TypedKind::Field(value, _) => value.is_in_memory(),
            _ => false,
        }
    }

    /// Find the variable that it is a part of.
    ///
    /// # Returns
    /// Its name. Nothing if a pointer leads to it.
    pub fn find_variable(&self) -> Option<&str> {
        match &self.kind {
            TypedKind::Name(name, _) => Some(name),
            TypedKind::Field(value, _) => value.find_variable(),
            TypedKind::Element(array, _) if array.known.kind.is_array() => {
                array.find_variable()
            }
            _ => None,
        }
    }
}
