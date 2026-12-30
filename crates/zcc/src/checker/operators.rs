//! What operators do with types.
//!
//! **Two numbers** are calculated with the smallest type that has all values
//! of both sides. So two `u8` stay a `u8`, and a `u8` with an `i8` becomes
//! `i16`. The list `U8, I8, I16, U16` is gone through until one fits. As
//! in C, the signed type comes first: only a `u16` or a constant above 32767
//! leads to `u16`.
//!
//! **`u16` with a signed number** has no type for all values. As in C, `u16`
//! wins, and -1 becomes 65535. For `+` and `-` this gives the right result,
//! but `large > -1` is never true.
//!
//! A flexible constant only counts with its value: 5 fits into every type, so
//! the other side decides. With 300, a `u8` becomes `i16`.
//!
//! **Behind `#pragma wide on`** the list is only `I16, U16`, as in a C
//! compiler whose `int` has 16 bits.
//!
//! **Cut results.** With 8 bits, `a + b` loses the upper bits. For `u8 c = a +
//! b` this is the same as in C. So the loss is only noted, and passed on from
//! operator to operator as long as the lower 8 bits do not depend on it: `+`,
//! `-`, `*`, `<<`, `&`, `|`, `^`, `~`. A warning comes where it matters:
//!
//! | Use | Why |
//! |---|---|
//! | widened to 16 bits | the upper bits are 0 instead of the lost ones |
//! | `/`, `%`, `>>` | the upper bits come down |
//! | comparisons | 256 is larger than 250, but 0 is not |
//!
//! To warn only where something can be lost, the range of the values is
//! calculated, too: `(a & 7) + 1` is 1 to 8, which always fits.

use super::Checker;
use super::function_types::describe_missing_call;
use super::strings::concatenation::is_about_characters;
use super::strings::find_character;
use super::typed::{Typed, TypedKind};
use super::types::{KnownKind, KnownType};
use super::values::calculate_cast;
use crate::constants::{calculate_binary, calculate_unary};
use crate::messages::{MessageKind, Place, Problem};
use crate::tree::{AllowanceKind, BinaryOperation, UnaryOperation};

/// The types for a calculation, from the best to the most expensive one.
pub(super) const TYPES: [KnownKind; 4] =
    [KnownKind::U8, KnownKind::I8, KnownKind::I16, KnownKind::U16];

/// The same behind `#pragma wide on`.
const WIDE_TYPES: [KnownKind; 2] = [KnownKind::I16, KnownKind::U16];

/// What only types with 16 bits have.
const WIDE_RANGE: (i64, i64) = (0, 0x7FFF);

/// By how many bits a number can be shifted at most.
const MAXIMUM_SHIFT: i64 = 15;

impl BinaryOperation {
    /// Check whether the operation compares two values.
    ///
    /// # Returns
    /// True for `==`, `<` and the like.
    pub(crate) fn is_comparison(self) -> bool {
        matches!(
            self,
            Self::Less
                | Self::LessOrEqual
                | Self::Greater
                | Self::GreaterOrEqual
                | Self::Equal
                | Self::NotEqual
        )
    }

    /// Check whether the operation works with single bits.
    ///
    /// # Returns
    /// True for `&`, `|` and `^`.
    fn is_bitwise(self) -> bool {
        matches!(self, Self::And | Self::Or | Self::ExclusiveOr)
    }
}

impl Checker<'_> {
    /// Build an operation with two values.
    ///
    /// # Arguments
    /// * `operation` - The operation.
    /// * `left` - The value in front of its sign.
    /// * `right` - The value behind it.
    /// * `place` - Where the sign is.
    ///
    /// # Returns
    /// The operation, or nothing after a mistake.
    pub(super) fn build_binary(
        &mut self,
        operation: BinaryOperation,
        left: Typed,
        right: Typed,
        place: Place,
    ) -> Option<Typed> {
        use KnownKind::{Bool, Fraction, Function, Pointer, Structure};
        self.verify_value(&left)?;
        self.verify_value(&right)?;
        let is_logical = matches!(
            operation,
            BinaryOperation::LogicalAnd | BinaryOperation::LogicalOr
        );
        if is_about_characters(operation, &left, &right)
            || (!is_logical
                && (left.known.kind.is_string()
                    || right.known.kind.is_string()))
        {
            return self.build_string_operation(operation, left, right, place);
        }
        let left = convert_array(left);
        let right = convert_array(right);
        match (&left.known.kind, &right.known.kind) {
            (Structure(_), _) | (_, Structure(_)) if !is_logical => {
                self.build_struct_operation(operation, left, right, place)
            }
            (Fraction, _) | (_, Fraction) => {
                let text = "a number with a fraction needs a struct such as \
                            f5 on the other side; the compiler itself does \
                            not calculate with them";
                self.report(place, MessageKind::WrongType, text.to_string());
                None
            }
            (Bool, Bool)
                if is_logical
                    || operation.is_bitwise()
                    || matches!(
                        operation,
                        BinaryOperation::Equal | BinaryOperation::NotEqual
                    ) =>
            {
                self.build_same(operation, left, right, Bool, place)
            }
            _ if is_logical => {
                let is_left = left.known.kind != Bool;
                let wrong = if is_left { &left } else { &right };
                self.report_no_condition(wrong, &operation.to_string());
                None
            }
            (Pointer(_), _) | (_, Pointer(_)) => {
                self.build_pointer_operation(operation, left, right, place)
            }
            (Function(_), _) | (_, Function(_)) => {
                self.build_function_comparison(operation, left, right, place)
            }
            _ if !left.known.is_number() || !right.known.is_number() => {
                self.report_operands(operation, &left, &right, place);
                None
            }
            _ if matches!(
                operation,
                BinaryOperation::ShiftLeft | BinaryOperation::ShiftRight
            ) =>
            {
                self.build_shift(operation, left, right, place)
            }
            _ => self.build_number_operation(operation, left, right, place),
        }
    }

    /// Build an operation whose sides have the same type already.
    ///
    /// # Arguments
    /// * `operation` - The operation.
    /// * `left` - The value in front of its sign.
    /// * `right` - The value behind it.
    /// * `result` - The type of the result.
    /// * `place` - Where the sign is.
    ///
    /// # Returns
    /// The operation. If both values are known, its result.
    fn build_same(
        &mut self,
        operation: BinaryOperation,
        left: Typed,
        right: Typed,
        result: KnownKind,
        place: Place,
    ) -> Option<Typed> {
        let values = (left.get_value(), right.get_value());
        let decided = match (operation, values.0) {
            (BinaryOperation::LogicalAnd, Some(0)) => Some(0),
            (BinaryOperation::LogicalOr, Some(1)) => Some(1),
            _ => None,
        };
        let value = match (decided, values) {
            (Some(value), _) => Some(value),
            (None, (Some(left), Some(right))) => {
                Some(self.calculate_known(operation, left, right, place)?)
            }
            _ => None,
        };
        if let Some(value) = value {
            return Some(Typed::from_value(value, result, place));
        }
        let kind =
            TypedKind::Binary(operation, Box::new(left), Box::new(right));
        Some(Typed::new(kind, KnownType::new(result), place))
    }

    /// Calculate an operation with two known values.
    ///
    /// # Arguments
    /// * `operation` - The operation.
    /// * `left` - The value in front of its sign.
    /// * `right` - The value behind it.
    /// * `place` - Where the sign is.
    ///
    /// # Returns
    /// The exact result, or nothing after a mistake.
    fn calculate_known(
        &mut self,
        operation: BinaryOperation,
        left: i64,
        right: i64,
        place: Place,
    ) -> Option<i64> {
        match calculate_binary(operation, left, right, place) {
            Ok(value) => Some(value),
            Err(problem) => {
                self.report_calculation(problem);
                None
            }
        }
    }

    /// Report a calculation without a result, unless it never happens.
    ///
    /// # Arguments
    /// * `problem` - The problem.
    fn report_calculation(&mut self, problem: Problem) {
        if self.position.skipped == 0 {
            self.report(problem.place, problem.kind, problem.text);
        }
    }

    /// Build a calculation or comparison with two numbers.
    ///
    /// # Arguments
    /// * `operation` - The operation, no shift.
    /// * `left` - The value in front of its sign.
    /// * `right` - The value behind it.
    /// * `place` - Where the sign is.
    ///
    /// # Returns
    /// The operation, or nothing after a mistake.
    fn build_number_operation(
        &mut self,
        operation: BinaryOperation,
        left: Typed,
        right: Typed,
        place: Place,
    ) -> Option<Typed> {
        if let (Some(first), Some(second)) =
            (left.get_value(), right.get_value())
        {
            let value =
                self.calculate_known(operation, first, second, place)?;
            if operation.is_comparison() {
                return Some(Typed::from_value(value, KnownKind::Bool, place));
            }
            return Some(build_folded(value, &[&left, &right], place));
        }
        let is_division = matches!(
            operation,
            BinaryOperation::Divide | BinaryOperation::Remainder
        );
        if is_division && right.get_value() == Some(0) {
            let kind = MessageKind::WrongCalculation;
            let text = "this divides by 0".to_string();
            self.report_calculation(Problem::new(place, kind, text));
            return None;
        }
        let common = self.find_common_type(&left, &right, place)?;
        let (mut left, mut right) = (left, right);
        // These use more than the lower 8 bits of their operands.
        if is_division {
            self.warn_lost_bits(&left);
            self.warn_lost_bits(&right);
        } else if operation.is_comparison() {
            self.warn_lost_comparison(&mut left);
            self.warn_lost_comparison(&mut right);
        }
        if operation.is_comparison() && common == KnownKind::U16 {
            self.warn_mixed_signs(&left, place);
            self.warn_mixed_signs(&right, place);
        }
        let left = self.widen_operand(left, &common);
        let right = self.widen_operand(right, &common);
        if operation.is_comparison() {
            return self.build_same(
                operation,
                left,
                right,
                KnownKind::Bool,
                place,
            );
        }
        let range = calculate_range(operation, &left, &right);
        let is_cut = match operation {
            BinaryOperation::Divide | BinaryOperation::Remainder => false,
            // Lost bits do no harm if the other side removes them.
            BinaryOperation::And => {
                let is_mask = |side: &Typed| !side.is_cut && side.range.0 >= 0;
                (left.is_cut || right.is_cut)
                    && !is_mask(&left)
                    && !is_mask(&right)
            }
            _ => left.is_cut || right.is_cut,
        };
        let kind =
            TypedKind::Binary(operation, Box::new(left), Box::new(right));
        Some(build_result(kind, common, range, is_cut, place))
    }

    /// Find the type for a calculation with two numbers.
    ///
    /// # Arguments
    /// * `left` - One side.
    /// * `right` - The other one.
    /// * `place` - Where the sign is.
    ///
    /// # Returns
    /// The smallest type that has all values of both, or `u16` for one with a
    /// sign and one that needs `u16`. Nothing if a constant has more than 16
    /// bits, or for two constants without a type; that is reported.
    pub(super) fn find_common_type(
        &mut self,
        left: &Typed,
        right: &Typed,
        place: Place,
    ) -> Option<KnownKind> {
        let first = left.get_wanted_range();
        let second = right.get_wanted_range();
        let range = (first.0.min(second.0), first.1.max(second.1));
        let mut common = self.find_smallest_type(range, place);
        let has_16_bits =
            |range| WIDE_TYPES.iter().any(|kind| has_values(kind, range));
        let is_exact = left.is_flexible && right.is_flexible;
        if !is_exact && has_16_bits(first) && has_16_bits(second) {
            common = common.or(Some(KnownKind::U16));
        }
        if common.is_none() {
            let describe = |side: &Typed| match side.get_value() {
                Some(value) if side.is_flexible => value.to_string(),
                _ => side.known.kind.to_string(),
            };
            let text = format!(
                "no type has all values of {} and {}; one of them needs a \
                 cast",
                describe(left),
                describe(right)
            );
            self.report(place, MessageKind::NoCommonType, text);
        }
        common
    }

    /// Find the smallest type for calculations that has certain values.
    ///
    /// # Arguments
    /// * `range` - The least and the largest value.
    /// * `place` - Where the calculation is. Behind `#pragma wide on`, it has
    ///   at least 16 bits.
    ///
    /// # Returns
    /// The type, or nothing if there is none.
    fn find_smallest_type(
        &self,
        range: (i64, i64),
        place: Place,
    ) -> Option<KnownKind> {
        let types: &[KnownKind] = if self.is_widened(place) {
            &WIDE_TYPES
        } else {
            &TYPES
        };
        types.iter().find(|kind| has_values(kind, range)).cloned()
    }

    /// Check whether a calculation has at least 16 bits.
    ///
    /// # Arguments
    /// * `place` - Where it is in the current file.
    ///
    /// # Returns
    /// True behind `#pragma wide on`.
    fn is_widened(&self, place: Place) -> bool {
        self.is_allowed(AllowanceKind::Wide, place)
    }

    /// Convert an operand to the type of the calculation.
    ///
    /// # Arguments
    /// * `operand` - The operand.
    /// * `common` - The type. It has all values of the operand, or is `u16`.
    ///
    /// # Returns
    /// The operand with this type.
    fn widen_operand(&mut self, operand: Typed, common: &KnownKind) -> Typed {
        let is_wider =
            operand.known.has_8_bits() && has_values(common, WIDE_RANGE);
        if is_wider && !operand.is_flexible && !self.is_widened(operand.place) {
            let text = format!(
                "this {} is widened to {common}, which makes the calculation \
                 slower; a cast shows that it is wanted",
                operand.known.kind
            );
            self.warn(operand.place, MessageKind::WideOperand, text);
        }
        self.widen(operand, common)
    }

    /// Give a number the type of a calculation.
    ///
    /// # Arguments
    /// * `value` - The number.
    /// * `kind` - The type.
    ///
    /// # Returns
    /// The number with this type. If bits may have been lost before, there is
    /// a warning.
    pub(super) fn widen(&mut self, value: Typed, kind: &KnownKind) -> Typed {
        let known = KnownType::new(kind.clone());
        if let Some(number) = value.get_value() {
            // Only a negative one beside a u16 changes.
            let number = calculate_cast(number, kind);
            let kind = TypedKind::Constant(number);
            let mut typed = Typed::new(kind, known, value.place);
            typed.range = (number, number);
            return typed;
        }
        if value.known.kind == *kind {
            return Typed {
                is_flexible: false,
                ..value
            };
        }
        let mut is_cut = value.is_cut;
        if !known.has_8_bits() {
            self.warn_lost_bits(&value);
            is_cut = false;
        }
        let (range, place) = (value.range, value.place);
        let kind = TypedKind::Convert(Box::new(value));
        let mut typed = Typed::new(kind, known, place);
        // Otherwise -1 has become 65535, and all values are possible.
        if has_values(&typed.known.kind, range) {
            typed.range = range;
        }
        typed.is_cut = is_cut;
        typed
    }

    /// Warn if a number has lost bits that matter now.
    ///
    /// # Arguments
    /// * `value` - The number.
    pub(super) fn warn_lost_bits(&mut self, value: &Typed) {
        self.warn_cut_value(value, MessageKind::LostBits);
    }

    /// Warn if a number that is compared has lost bits. This is very common,
    /// so it has a warning of its own, which is off by default.
    ///
    /// # Arguments
    /// * `value` - The number. It counts as complete afterwards, so that there
    ///   is no other warning if it is widened.
    pub(super) fn warn_lost_comparison(&mut self, value: &mut Typed) {
        self.warn_cut_value(value, MessageKind::LostComparison);
        value.is_cut = false;
    }

    /// Warn if a number has lost bits.
    ///
    /// # Arguments
    /// * `value` - The number.
    /// * `warning` - Which warning it is.
    fn warn_cut_value(&mut self, value: &Typed, warning: MessageKind) {
        if !value.is_cut {
            return;
        }
        let kind = &value.known.kind;
        let wide = if *kind == KnownKind::I8 { "i16" } else { "u16" };
        let text = format!(
            "this is calculated with 8 bits, and the result may need more; \
             ({wide}) at one operand keeps all bits, ({kind}) around the \
             result says that 8 are enough"
        );
        self.warn(value.place, warning, text);
    }

    /// Warn if a number can be negative, but is compared without a sign.
    ///
    /// # Arguments
    /// * `value` - One side of a comparison with `u16`.
    /// * `place` - Where the sign of the comparison is.
    fn warn_mixed_signs(&mut self, value: &Typed, place: Place) {
        if value.range.0 >= 0 {
            return;
        }
        let text = format!(
            "this compares u16 with {}, as if both had no sign: -1 counts as \
             65535; a cast says what is meant",
            value.known.kind
        );
        self.warn(place, MessageKind::MixedSigns, text);
    }

    /// Build a shift.
    ///
    /// # Arguments
    /// * `operation` - The operation.
    /// * `left` - The number that is shifted. It decides about the type.
    /// * `right` - By how many bits.
    /// * `place` - Where the sign is.
    ///
    /// # Returns
    /// The operation, or nothing after a mistake.
    fn build_shift(
        &mut self,
        operation: BinaryOperation,
        left: Typed,
        right: Typed,
        place: Place,
    ) -> Option<Typed> {
        if let (Some(first), Some(second)) =
            (left.get_value(), right.get_value())
        {
            let value =
                self.calculate_known(operation, first, second, place)?;
            return Some(build_folded(value, &[&left], place));
        }
        if let Some(count) = right.get_value()
            && !(0..=MAXIMUM_SHIFT).contains(&count)
        {
            let kind = MessageKind::WrongCalculation;
            let text = format!(
                "a number can be shifted by 0 to {MAXIMUM_SHIFT}, not {count}"
            );
            self.report_calculation(Problem::new(place, kind, text));
            return None;
        }
        let Some(common) =
            self.find_smallest_type(left.get_wanted_range(), place)
        else {
            self.report_too_large(&left);
            return None;
        };
        self.warn_lost_bits(&right);
        let is_right = operation == BinaryOperation::ShiftRight;
        if is_right {
            self.warn_lost_bits(&left);
        }
        let left = self.widen_operand(left, &common);
        let (least, largest) = left.range;
        let range = match (is_right, right.get_value()) {
            (true, Some(count)) => (least >> count, largest >> count),
            (true, None) => (least.min(0), largest.max(0)),
            (false, Some(count)) => (least << count, largest << count),
            (false, None) => (least << MAXIMUM_SHIFT, largest << MAXIMUM_SHIFT),
        };
        let is_cut = !is_right && left.is_cut;
        let kind =
            TypedKind::Binary(operation, Box::new(left), Box::new(right));
        Some(build_result(kind, common, range, is_cut, place))
    }

    /// Report a constant that no type for calculations has.
    ///
    /// # Arguments
    /// * `value` - The constant.
    fn report_too_large(&mut self, value: &Typed) {
        let text = "this number does not fit into 16 bits".to_string();
        self.report(value.place, MessageKind::ValueTooLarge, text);
    }

    /// Build an operation with a pointer.
    ///
    /// # Arguments
    /// * `operation` - The operation.
    /// * `left` - The value in front of its sign.
    /// * `right` - The value behind it.
    /// * `place` - Where the sign is.
    ///
    /// # Returns
    /// The operation, or nothing after a mistake.
    fn build_pointer_operation(
        &mut self,
        operation: BinaryOperation,
        left: Typed,
        right: Typed,
        place: Place,
    ) -> Option<Typed> {
        use KnownKind::Pointer;
        let (left, right) = if operation.is_comparison() {
            self.convert_compared(left, right)?
        } else {
            (left, right)
        };
        let result = match (operation, &left.known.kind, &right.known.kind) {
            (_, Pointer(first), Pointer(second)) => {
                let is_same = first.kind == second.kind;
                let has_void = first.kind == KnownKind::Void
                    || second.kind == KnownKind::Void;
                match operation {
                    BinaryOperation::Subtract if is_same && !has_void => {
                        KnownKind::I16
                    }
                    _ if operation.is_comparison() && (is_same || has_void) => {
                        KnownKind::Bool
                    }
                    _ => {
                        self.report_operands(operation, &left, &right, place);
                        return None;
                    }
                }
            }
            (
                BinaryOperation::Add | BinaryOperation::Subtract,
                Pointer(target),
                _,
            ) if target.kind != KnownKind::Void && right.known.is_number() => {
                left.known.kind.clone()
            }
            (BinaryOperation::Add, _, Pointer(target))
                if target.kind != KnownKind::Void && left.known.is_number() =>
            {
                right.known.kind.clone()
            }
            _ => {
                self.report_operands(operation, &left, &right, place);
                return None;
            }
        };
        // An address has 16 bits, so that of a number are needed, too.
        let mut widen_index = |side: Typed| {
            if side.known.is_number() {
                self.widen_index(side)
            } else {
                Some(side)
            }
        };
        let left = Box::new(widen_index(left)?);
        let right = Box::new(widen_index(right)?);
        let kind = TypedKind::Binary(operation, left, right);
        Some(Typed::new(kind, KnownType::new(result), place))
    }

    /// Turn a constant into an address if it is compared with one.
    ///
    /// # Arguments
    /// * `left` - One side.
    /// * `right` - The other one.
    ///
    /// # Returns
    /// Both sides, or nothing after a mistake.
    pub(super) fn convert_compared(
        &mut self,
        left: Typed,
        right: Typed,
    ) -> Option<(Typed, Typed)> {
        if left.known.is_address() && right.is_address_constant() {
            let right = self.convert(right, &left.known)?;
            return Some((left, right));
        }
        if right.known.is_address() && left.is_address_constant() {
            let left = self.convert(left, &right.known)?;
            return Some((left, right));
        }
        Some((left, right))
    }

    /// Give a number the 16 bits that an address needs.
    ///
    /// # Arguments
    /// * `index` - The number.
    ///
    /// # Returns
    /// The number, or nothing if it is a constant with more bits.
    pub(super) fn widen_index(&mut self, index: Typed) -> Option<Typed> {
        let range = index.get_wanted_range();
        let mut types = [KnownKind::U16, KnownKind::I16].into_iter();
        let Some(kind) = types.find(|kind| has_values(kind, range)) else {
            self.report_too_large(&index);
            return None;
        };
        Some(self.widen(index, &kind))
    }

    /// Build an operation with one number or condition.
    ///
    /// # Arguments
    /// * `operation` - `-`, `~` or `!`.
    /// * `value` - The value behind it.
    /// * `place` - Where the sign is.
    ///
    /// # Returns
    /// The operation, or nothing after a mistake.
    pub(super) fn build_unary(
        &mut self,
        operation: UnaryOperation,
        value: Typed,
        place: Place,
    ) -> Option<Typed> {
        self.verify_value(&value)?;
        if operation == UnaryOperation::Not {
            if value.known.kind != KnownKind::Bool {
                self.report_no_condition(&value, "!");
                return None;
            }
            if let Some(number) = value.get_value() {
                let result = i64::from(number == 0);
                return Some(Typed::from_value(result, KnownKind::Bool, place));
            }
            let kind = TypedKind::Unary(operation, Box::new(value));
            return Some(Typed::new(
                kind,
                KnownType::new(KnownKind::Bool),
                place,
            ));
        }
        let is_minus = operation == UnaryOperation::Negate;
        if is_minus && let KnownKind::Structure(name) = &value.known.kind {
            let name = name.clone();
            return self.build_struct_call("negate", &name, vec![value], place);
        }
        if is_minus && let TypedKind::Fraction(text) = &value.kind {
            let kind = TypedKind::Fraction(match text.strip_prefix('-') {
                Some(text) => text.to_string(),
                None => format!("-{text}"),
            });
            return Some(Typed { kind, ..value });
        }
        if !value.known.is_number() {
            let text = format!(
                "{operation} needs a number, but this is {}",
                value.known
            );
            self.report(place, MessageKind::WrongType, text);
            return None;
        }
        if let Some(number) = value.get_value() {
            let Some(result) = calculate_unary(operation, number) else {
                let kind = MessageKind::WrongCalculation;
                let text = "the result does not fit into 64 bits".to_string();
                self.report_calculation(Problem::new(place, kind, text));
                return None;
            };
            return Some(build_folded(result, &[&value], place));
        }
        let Some(common) =
            self.find_smallest_type(value.get_wanted_range(), place)
        else {
            self.report_too_large(&value);
            return None;
        };
        let value = self.widen_operand(value, &common);
        let (least, largest) = value.range;
        let range = if is_minus {
            (-largest, -least)
        } else {
            (!largest, !least)
        };
        let is_cut = value.is_cut;
        let kind = TypedKind::Unary(operation, Box::new(value));
        Some(build_result(kind, common, range, is_cut, place))
    }

    /// Report that an operator does not know the types of its sides.
    ///
    /// # Arguments
    /// * `operation` - The operation.
    /// * `left` - The value in front of its sign.
    /// * `right` - The value behind it.
    /// * `place` - Where the sign is.
    pub(super) fn report_operands(
        &mut self,
        operation: BinaryOperation,
        left: &Typed,
        right: &Typed,
        place: Place,
    ) {
        // Beside a pointer, the name of a function is what was wanted.
        let is_pointer = |value: &Typed| {
            matches!(value.known.kind, KnownKind::Function(_))
                && !matches!(value.kind, TypedKind::Function(_))
        };
        let hint = match describe_missing_call(left) {
            _ if is_pointer(left) || is_pointer(right) => "",
            "" => describe_missing_call(right),
            hint => hint,
        };
        let text = format!(
            "{operation} is not possible with {} and {}{hint}",
            left.known, right.known
        );
        self.report(place, MessageKind::WrongType, text);
    }
}

/// Turn an array or a string into the address of its first element, as C does.
///
/// # Arguments
/// * `value` - Any value.
///
/// # Returns
/// The address, or the value itself if it is neither.
pub(super) fn convert_array(value: Typed) -> Typed {
    let element = match &value.known.kind {
        KnownKind::Array(element, _) => element.clone(),
        kind if kind.is_string() => Box::new(find_character(&value.known)),
        _ => return value,
    };
    let known = KnownType::new(KnownKind::Pointer(element));
    let place = value.place;
    Typed::new(TypedKind::Convert(Box::new(value)), known, place)
}

/// Check whether a type has certain values.
///
/// # Arguments
/// * `kind` - The type.
/// * `range` - The least and the largest value.
///
/// # Returns
/// True if it has both.
pub(super) fn has_values(kind: &KnownKind, range: (i64, i64)) -> bool {
    KnownType::new(kind.clone())
        .get_range()
        .is_some_and(|(least, largest)| least <= range.0 && range.1 <= largest)
}

/// Build the result of a calculation whose operands are all known.
///
/// # Arguments
/// * `value` - The exact result.
/// * `operands` - The operands.
/// * `place` - Where the sign is.
///
/// # Returns
/// A constant. If a cast has given an operand a type, the result has a type
/// with these values, too, as long as it fits. Otherwise it is flexible.
fn build_folded(value: i64, operands: &[&Typed], place: Place) -> Typed {
    let fixed = operands.iter().filter(|operand| !operand.is_flexible);
    let ranges = fixed.map(|operand| operand.get_wanted_range());
    let range = ranges.fold((value, value), |all, range| {
        (all.0.min(range.0), all.1.max(range.1))
    });
    let is_flexible = operands.iter().all(|operand| operand.is_flexible);
    let mut types = TYPES.into_iter();
    let fixed_kind = types.find(|kind| has_values(kind, range));
    let kind = fixed_kind.clone().unwrap_or(KnownKind::U16);
    let mut typed = Typed::from_value(value, kind, place);
    typed.is_flexible = is_flexible || fixed_kind.is_none();
    typed
}

/// Build a number as it stands in the source.
///
/// # Arguments
/// * `value` - The number.
/// * `place` - Where it is.
///
/// # Returns
/// A constant that takes the type of the other side.
pub(super) fn build_number(value: i64, place: Place) -> Typed {
    build_folded(value, &[], place)
}

/// Build the result of a calculation.
///
/// # Arguments
/// * `kind` - The calculation.
/// * `common` - The type with which it is calculated.
/// * `range` - Which values it would have with any number of bits.
/// * `is_cut` - Whether its operands have lost bits already.
/// * `place` - Where the sign is.
///
/// # Returns
/// The expression. If the values do not fit into the type, the result can
/// have all values of the type, and with 8 bits it is cut.
fn build_result(
    kind: TypedKind,
    common: KnownKind,
    range: (i64, i64),
    is_cut: bool,
    place: Place,
) -> Typed {
    let fits = has_values(&common, range) && !is_cut;
    let known = KnownType::new(common);
    let has_8_bits = known.has_8_bits();
    let mut typed = Typed::new(kind, known, place);
    if fits {
        typed.range = range;
    } else {
        typed.is_cut = has_8_bits;
    }
    typed
}

/// Calculate which values an operation can have.
///
/// # Arguments
/// * `operation` - The operation.
/// * `left` - The value in front of its sign.
/// * `right` - The value behind it, of the same type.
///
/// # Returns
/// The least and the largest value with any number of bits. For some
/// operations it is only estimated, but never too small.
fn calculate_range(
    operation: BinaryOperation,
    left: &Typed,
    right: &Typed,
) -> (i64, i64) {
    let (a, b) = left.range;
    let (c, d) = right.range;
    let is_positive = a >= 0 && c >= 0;
    let all = left.known.get_range().unwrap_or((a, b));
    match operation {
        BinaryOperation::Add => (a + c, b + d),
        BinaryOperation::Subtract => (a - d, b - c),
        BinaryOperation::Multiply => {
            let products = [a * c, a * d, b * c, b * d];
            let least = products.into_iter().min().unwrap_or(0);
            let largest = products.into_iter().max().unwrap_or(0);
            (least, largest)
        }
        BinaryOperation::Divide if is_positive => (a / d.max(1), b / c.max(1)),
        // Only -128 / -1 is larger than all others.
        BinaryOperation::Divide => {
            let largest = a.abs().max(b.abs());
            let has_minus_one = c <= -1 && d >= -1;
            let is_least = a == all.0 && has_minus_one;
            (
                -largest,
                if is_least {
                    largest
                } else {
                    largest.min(all.1)
                },
            )
        }
        BinaryOperation::Remainder if is_positive => (0, b.min((d - 1).max(0))),
        BinaryOperation::And if is_positive => (0, b.min(d)),
        BinaryOperation::And if a >= 0 => (0, b),
        BinaryOperation::And if c >= 0 => (0, d),
        // No result has more bits than the longer side.
        BinaryOperation::Or | BinaryOperation::ExclusiveOr if is_positive => {
            let bits = 64 - b.max(d).leading_zeros();
            (0, (1 << bits) - 1)
        }
        _ => all,
    }
}

/// Calculate an operation as the running program does.
///
/// # Arguments
/// * `operation` - The operation.
/// * `left` - The value in front of its sign.
/// * `right` - The value behind it.
/// * `kind` - The type of the result.
/// * `place` - Where the sign is.
///
/// # Returns
/// The lower bits of the result.
///
/// # Errors
/// Fails for a division by 0.
pub(super) fn calculate_typed(
    operation: BinaryOperation,
    left: i64,
    right: i64,
    kind: &KnownKind,
    place: Place,
) -> Result<i64, Problem> {
    // Behind 16 bits, nothing is left but the sign.
    let right = match operation {
        BinaryOperation::ShiftLeft | BinaryOperation::ShiftRight => {
            (right & 0xFFFF).min(31)
        }
        _ => right,
    };
    let result = calculate_binary(operation, left, right, place)?;
    Ok(calculate_cast(result, kind))
}

#[cfg(test)]
#[path = "../../tests/unit/checker/test_operators.rs"]
mod tests;
