//! The type of each expression.
//!
//! This goes from the leaves up: to know the type of `a + b * 2`, it asks for
//! that of `a` and of `b * 2` first. The answer is a new tree, see `typed`.
//! Only the start value of an array or struct needs its type from above, see
//! `conversions`.
//!
//! After a mistake there is no answer, but the other parts are looked at all
//! the same. So all unknown names are found, and `a + missing` gives a single
//! message.

use super::Checker;
use super::function_types::describe_missing_call;
use super::names::SymbolKind;
use super::operators::{build_number, convert_array, has_values};
use super::strings::concatenation::is_piece;
use super::strings::{find_character, is_string};
use super::typed::{Typed, TypedKind};
use super::types::{KnownKind, KnownType};
use super::values::is_constant_number;
use crate::messages::{MessageKind, Place};
use crate::tree::{
    BinaryOperation, Expression, ExpressionKind, StepOperation, UnaryOperation,
};

/// Up to this size, an index with 8 bits reaches every element.
const SMALL_ARRAY: i64 = 0x100;

impl Checker<'_> {
    /// Check a whole expression that needs no certain type.
    ///
    /// # Arguments
    /// * `expression` - The expression.
    ///
    /// # Returns
    /// The expression with its types, or nothing after a mistake.
    pub(super) fn check_expression(
        &mut self,
        expression: &Expression,
    ) -> Option<Typed> {
        let typed = self.type_expression(expression);
        self.finish_expression(typed)
    }

    /// Check a whole expression whose value is stored somewhere.
    ///
    /// # Arguments
    /// * `expression` - The expression, or a list of values.
    /// * `wanted` - The type that is needed there.
    ///
    /// # Returns
    /// The expression with its types, or nothing after a mistake.
    pub(super) fn check_expression_for(
        &mut self,
        expression: &Expression,
        wanted: &KnownType,
    ) -> Option<Typed> {
        let typed = self.type_for(expression, wanted);
        self.finish_expression(typed)
    }

    /// Check a condition.
    ///
    /// # Arguments
    /// * `expression` - The condition of an `if` or a loop.
    ///
    /// # Returns
    /// The condition with its types, or nothing after a mistake.
    pub(super) fn check_condition(
        &mut self,
        expression: &Expression,
    ) -> Option<Typed> {
        let typed = self.check_expression(expression)?;
        self.verify_condition(&typed, "a condition")?;
        Some(typed)
    }

    /// Check an expression without a known type for it, after a mistake.
    ///
    /// # Arguments
    /// * `expression` - The expression, or a list of values.
    pub(super) fn check_lost_expression(&mut self, expression: &Expression) {
        self.type_lost_expression(expression);
        self.finish_expression(None);
    }

    /// End a whole expression.
    ///
    /// # Arguments
    /// * `typed` - What was found.
    ///
    /// # Returns
    /// The same.
    pub(super) fn finish_expression(
        &mut self,
        typed: Option<Typed>,
    ) -> Option<Typed> {
        // In a function, they are kept until its end is reached.
        if !self.position.is_in_function {
            self.report_unknown_names();
        }
        typed
    }

    /// Find the types in something that belongs to a mistake.
    ///
    /// # Arguments
    /// * `expression` - The expression, or a list of values.
    pub(super) fn type_lost_expression(&mut self, expression: &Expression) {
        if let ExpressionKind::List(values) = &expression.kind {
            for value in values {
                self.type_lost_expression(value);
            }
        } else {
            self.type_expression(expression);
        }
    }

    /// Find the types of an expression and all its parts.
    ///
    /// # Arguments
    /// * `expression` - The expression.
    ///
    /// # Returns
    /// The expression with its types, or nothing after a mistake.
    pub(super) fn type_expression(
        &mut self,
        expression: &Expression,
    ) -> Option<Typed> {
        use ExpressionKind as Kind;
        let place = expression.place;
        match &expression.kind {
            Kind::Number(value) => Some(build_number(*value, place)),
            Kind::Character(byte) => {
                let value = i64::from(*byte);
                Some(Typed::from_value(value, KnownKind::Char, place))
            }
            Kind::Truth(value) => {
                let value = i64::from(*value);
                Some(Typed::from_value(value, KnownKind::Bool, place))
            }
            Kind::Fraction(text) => {
                let kind = TypedKind::Fraction(text.clone());
                let known = KnownType::new(KnownKind::Fraction);
                Some(Typed::new(kind, known, place))
            }
            Kind::StringConstant(characters) => {
                Some(build_string(characters, place))
            }
            Kind::InterpolatedString(parts) => {
                self.type_interpolated_string(parts, place)
            }
            Kind::Name(name) => self.type_name(name, place),
            Kind::List(_) => {
                self.type_lost_expression(expression);
                let text = "a list of values is only possible for an array \
                            or a struct";
                self.report(place, MessageKind::WrongType, text.to_string());
                None
            }
            Kind::Unary(operation, value) => {
                self.position.is_located = *operation == UnaryOperation::Locate
                    && matches!(value.kind, Kind::Element(..));
                let value = self.type_expression(value)?;
                match operation {
                    UnaryOperation::Follow => self.build_follow(value, place),
                    UnaryOperation::Locate => self.build_locate(value, place),
                    _ => self.build_unary(*operation, value, place),
                }
            }
            Kind::Binary(
                operation @ (BinaryOperation::LogicalAnd
                | BinaryOperation::LogicalOr),
                left,
                right,
            ) => self.type_logical(*operation, left, right, place),
            Kind::Binary(operation, left, right) => {
                let left = self.type_expression(left);
                let right = self.type_expression(right);
                self.build_binary(*operation, left?, right?, place)
            }
            Kind::Assign(operation, target, value) => {
                self.type_assignment(*operation, target, value, place)
            }
            Kind::Step(operation, target) => {
                let target = self.type_expression(target)?;
                self.build_step(*operation, target, place)
            }
            Kind::Conditional(condition, yes, no) => {
                self.type_conditional(condition, yes, no, place)
            }
            Kind::Cast(wanted, value) => {
                let known = self.resolve_type(wanted);
                let value = self.type_expression(value);
                self.build_cast(value?, &known?, place)
            }
            Kind::TypeSize(measured) => {
                let known = self.resolve_type(measured)?;
                self.verify_measured(&known, measured.place)?;
                let size = self.measure_type(&known, measured.place)?;
                Some(build_number(size, place))
            }
            Kind::ValueSize(value) => {
                let known = self.find_measured_type(value)?;
                if let Some(size) = self.build_string_size(value, &known, place)
                {
                    return Some(size);
                }
                self.verify_measured(&known, place)?;
                let size = self.measure_type(&known, place)?;
                Some(build_number(size, place))
            }
            Kind::Element(array, index) => {
                let is_located = std::mem::take(&mut self.position.is_located);
                let array = self.type_expression(array);
                let index = self.type_expression(index);
                let (array, index) = (array?, index?);
                self.verify_index(&array, &index, is_located);
                self.build_element(array, index, place)
            }
            Kind::Field(value, name) => {
                let value = self.type_expression(value)?;
                self.build_field(value, name, place)
            }
            Kind::PointedField(value, name) => {
                let value = self.type_expression(value)?;
                let value = self.build_follow(value, place)?;
                self.build_field(value, name, place)
            }
            Kind::Call(function, arguments) => {
                self.type_call(function, arguments, place)
            }
        }
    }

    /// Find the type of a part that is never calculated.
    ///
    /// # Arguments
    /// * `expression` - The expression.
    /// * `is_skipped` - Whether this is such a part.
    ///
    /// # Returns
    /// The expression with its types, or nothing after a mistake. A division
    /// by 0 is not reported if it never happens.
    pub(super) fn type_part(
        &mut self,
        expression: &Expression,
        is_skipped: bool,
    ) -> Option<Typed> {
        self.position.skipped += usize::from(is_skipped);
        let typed = self.type_expression(expression);
        self.position.skipped -= usize::from(is_skipped);
        typed
    }

    /// Find the type of a name that stands for a value.
    ///
    /// # Arguments
    /// * `name` - The name.
    /// * `place` - Where it is.
    ///
    /// # Returns
    /// A constant or a variable, or nothing after a mistake.
    fn type_name(&mut self, name: &str, place: Place) -> Option<Typed> {
        let local = self.position.scopes.find_with_index(name);
        let index = local.map(|(index, _)| index);
        let (known, value) = if let Some((_, local)) = local {
            let known = local.known.clone()?;
            if is_constant_number(&known) && local.word == "const" {
                // Without a value, there was a mistake in it.
                (known, Some(local.value?))
            } else if local.word == "in" {
                (known.to_constant(), None)
            } else {
                (known, None)
            }
        } else {
            let Some((index, symbol)) = self.find_symbol(name) else {
                self.position.unknown.push((name.to_string(), place));
                return None;
            };
            match symbol.kind {
                SymbolKind::EnumValue(..) => {
                    let value = self.find_symbol_value(index)?;
                    let mut typed = build_number(value, place);
                    typed.is_enum_value = true;
                    return Some(typed);
                }
                SymbolKind::Variable(..) => {
                    let known = self.find_type(index)?;
                    if self.is_number_constant(index) {
                        (known, Some(self.find_symbol_value(index)?))
                    } else {
                        (known, None)
                    }
                }
                SymbolKind::Function(function) => {
                    if function.is_inline {
                        let text = format!(
                            "{name} is inline, so it can only be called by \
                             its name; its address cannot be used"
                        );
                        let kind = MessageKind::InlineAddress;
                        self.report(place, kind, text);
                        return None;
                    }
                    let known = KnownKind::Function(name.to_string());
                    let kind = TypedKind::Function(name.to_string());
                    let known = KnownType::new(known);
                    return Some(Typed::new(kind, known, place));
                }
                kind => {
                    let text =
                        format!("{name} is {}, not a value", kind.describe());
                    self.report(place, MessageKind::WrongName, text);
                    return None;
                }
            }
        };
        if let Some(value) = value {
            // It has a type of its own, other than a number or an enum value.
            let mut typed = Typed::from_value(value, known.kind, place);
            typed.is_flexible = false;
            return Some(typed);
        }
        Some(Typed::new(
            TypedKind::Name(name.to_string(), index),
            known,
            place,
        ))
    }

    /// Find the type of `&&` or `||`.
    ///
    /// # Arguments
    /// * `operation` - The operation.
    /// * `left` - The condition in front of its sign.
    /// * `right` - The one behind it. If the left one decides, it is skipped.
    /// * `place` - Where the sign is.
    ///
    /// # Returns
    /// The operation, or nothing after a mistake.
    fn type_logical(
        &mut self,
        operation: BinaryOperation,
        left: &Expression,
        right: &Expression,
        place: Place,
    ) -> Option<Typed> {
        let left = self.type_expression(left);
        let is_and = operation == BinaryOperation::LogicalAnd;
        let decided = left.as_ref().filter(|left| {
            left.known.kind == KnownKind::Bool
                && left.get_value() == Some(i64::from(!is_and))
        });
        let decided = decided.cloned();
        let right = self.type_part(right, decided.is_some());
        match (decided, right) {
            (Some(left), None) => Some(Typed { place, ..left }),
            (_, right) => self.build_binary(operation, left?, right?, place),
        }
    }

    /// Find the type of `? :`.
    ///
    /// # Arguments
    /// * `condition` - The condition.
    /// * `yes` - The value if it is true.
    /// * `no` - The value if it is false.
    /// * `place` - Where the `?` is.
    ///
    /// # Returns
    /// The expression, or nothing after a mistake. If the condition is known,
    /// only the value that it chooses.
    fn type_conditional(
        &mut self,
        condition: &Expression,
        yes: &Expression,
        no: &Expression,
        place: Place,
    ) -> Option<Typed> {
        let condition = self.type_expression(condition).filter(|condition| {
            self.verify_condition(condition, "? :").is_some()
        });
        let choice = condition.as_ref().and_then(Typed::get_value);
        let yes = self.type_part(yes, choice == Some(0));
        let no = self.type_part(no, choice == Some(1));
        let condition = condition?;
        let (yes, no) = match (choice, yes, no) {
            (Some(0), None, chosen) | (Some(_), chosen, None) => {
                return chosen;
            }
            (_, yes, no) => (yes?, no?),
        };
        let is_flexible = yes.is_flexible && no.is_flexible;
        if let Some(choice) = choice
            && is_flexible
            && yes.known.is_number()
            && no.known.is_number()
        {
            // Constants are exact, so they need no common type.
            return Some(if choice == 0 { no } else { yes });
        }
        let is_enum_value = yes.is_enum_value && no.is_enum_value;
        let (yes, no, kind) = self.combine_values(yes, no, place)?;
        if let Some(choice) = choice {
            let chosen = if choice == 0 { no } else { yes };
            return Some(Typed {
                is_flexible,
                ..chosen
            });
        }
        let range = (yes.range.0.min(no.range.0), yes.range.1.max(no.range.1));
        let is_cut = yes.is_cut || no.is_cut;
        let parts = (Box::new(condition), Box::new(yes), Box::new(no));
        let conditional = TypedKind::Conditional(parts.0, parts.1, parts.2);
        let mut typed = Typed::new(conditional, KnownType::new(kind), place);
        typed.range = range;
        typed.is_cut = is_cut;
        typed.is_flexible = is_flexible;
        typed.is_enum_value = is_enum_value;
        Some(typed)
    }

    /// Give both values of `? :` the same type.
    ///
    /// # Arguments
    /// * `yes` - One value.
    /// * `no` - The other one.
    /// * `place` - Where the `?` is.
    ///
    /// # Returns
    /// Both values and their type, or nothing after a mistake.
    fn combine_values(
        &mut self,
        yes: Typed,
        no: Typed,
        place: Place,
    ) -> Option<(Typed, Typed, KnownKind)> {
        self.verify_value(&yes)?;
        self.verify_value(&no)?;
        if is_string(&yes) && is_string(&no) {
            let known = KnownType::new(KnownKind::StringAddress);
            let yes = self.convert(yes, &known)?;
            let no = self.convert(no, &known)?;
            return Some((yes, no, known.kind));
        }
        let (yes, no) = (convert_array(yes), convert_array(no));
        let (yes, no) = self.convert_compared(yes, no)?;
        if let (KnownKind::Function(_), KnownKind::Function(_)) =
            (&yes.known.kind, &no.known.kind)
        {
            return self.combine_functions(yes, no, place);
        }
        // Beside a character, a value of an enum is one, too.
        let is_character = |typed: &Typed| typed.known.kind == KnownKind::Char;
        let has_character = is_character(&yes) || is_character(&no);
        let mut convert_enum_value = |typed: Typed| {
            if has_character && typed.is_enum_value {
                return self.convert_number(typed, &KnownKind::Char);
            }
            Some(typed)
        };
        let yes = convert_enum_value(yes)?;
        let no = convert_enum_value(no)?;
        let is_number = yes.known.is_number() && no.known.is_number();
        let is_flexible = yes.is_flexible || no.is_flexible;
        let kind = match (&yes.known.kind, &no.known.kind) {
            (KnownKind::Char, KnownKind::Char) => KnownKind::Char,
            (first, second)
                if first == second
                    && *first != KnownKind::Fraction
                    && !(is_number && is_flexible) =>
            {
                first.clone()
            }
            _ if is_number => {
                let kind = self.find_common_type(&yes, &no, place)?;
                let yes = self.widen(yes, &kind);
                let no = self.widen(no, &kind);
                return Some((yes, no, kind));
            }
            // The one that is more general, such as const u8* for u8*.
            _ => {
                let kinds = [&yes.known, &no.known];
                let [first, second] = kinds;
                let is_first = self.can_become(second, first);
                if !is_first && !self.can_become(first, second) {
                    let text = format!(
                        "both values of ? : need the same type, but these \
                         are {first} and {second}"
                    );
                    self.report(place, MessageKind::WrongType, text);
                    return None;
                }
                let known = if is_first { first } else { second }.clone();
                let yes = self.convert(yes, &known)?;
                let no = self.convert(no, &known)?;
                return Some((yes, no, known.kind));
            }
        };
        Some((yes, no, kind))
    }

    /// Find the type of an assignment.
    ///
    /// # Arguments
    /// * `operation` - The operation in front of the `=`, if there is one.
    /// * `target` - Where the value is stored.
    /// * `value` - The value.
    /// * `place` - Where the sign is.
    ///
    /// # Returns
    /// The assignment, or nothing after a mistake. Its value is what was
    /// stored.
    fn type_assignment(
        &mut self,
        operation: Option<BinaryOperation>,
        target: &Expression,
        value: &Expression,
        place: Place,
    ) -> Option<Typed> {
        let target = self.type_expression(target);
        let target = target.filter(|t| self.verify_target(t).is_some());
        let Some(target) = target else {
            self.type_lost_expression(value);
            return None;
        };
        let known = KnownType::new(target.known.kind.clone());
        let value = match operation {
            None => self.type_for(value, &known)?,
            Some(operation) => {
                let value = self.type_expression(value)?;
                self.convert_change(operation, &target, value, place)?
            }
        };
        // a += b with structs is a = add_P(a, b), and the value is the call.
        let is_structure = matches!(known.kind, KnownKind::Structure(_));
        let operation = operation.filter(|_| !is_structure);
        let (target, value) = (Box::new(target), Box::new(value));
        let kind = TypedKind::Assign(operation, target, value);
        Some(Typed::new(kind, known, place))
    }

    /// Convert the value of `+=` and the like to what its operation needs.
    ///
    /// # Arguments
    /// * `operation` - The operation.
    /// * `target` - What is changed.
    /// * `value` - The value.
    /// * `place` - Where the sign is.
    ///
    /// # Returns
    /// The value, or nothing after a mistake. For structs, the call that
    /// calculates the new value.
    ///
    /// # Details
    /// The rule of C#: the value has to become the type of the target without
    /// a cast. Then it is calculated with this type. No bits are lost that the
    /// target could store, so `x += y` needs no cast where `x = x + y` with 16
    /// bits would.
    ///
    /// More than in C#: a `char` can change by a number with `+=` and `-=`.
    fn convert_change(
        &mut self,
        operation: BinaryOperation,
        target: &Typed,
        value: Typed,
        place: Place,
    ) -> Option<Typed> {
        self.verify_value(&value)?;
        let known = KnownType::new(target.known.kind.clone());
        let old = Typed::new(target.kind.clone(), known.clone(), target.place);
        match &known.kind {
            KnownKind::Structure(_) => {
                if target.has_effect() {
                    let text = format!(
                        "the place in front of {operation}= is needed twice \
                         here, and it would change something each time; store \
                         its address first"
                    );
                    self.report(place, MessageKind::WrongAssignment, text);
                    return None;
                }
                let value = self.convert(value, &known)?;
                self.build_binary(operation, old, value, place)
            }
            KnownKind::String(size)
                if operation == BinaryOperation::Add && is_piece(&value) =>
            {
                self.verify_least_size(&value, *size)?;
                // How long the string in front of it is, nobody knows.
                self.warn_truncated_value(&value, None);
                Some(value)
            }
            KnownKind::String(_) => {
                self.report_string_operation(operation, target, &value, place);
                None
            }
            KnownKind::Pointer(_) if value.known.is_number() => {
                let changed =
                    self.build_binary(operation, old, value, place)?;
                match changed.kind {
                    TypedKind::Binary(_, _, value) => Some(*value),
                    _ => None,
                }
            }
            KnownKind::Bool if value.known.kind == KnownKind::Bool => {
                self.build_binary(operation, old, value.clone(), place)?;
                Some(value)
            }
            _ if known.is_number() => {
                let is_shift = matches!(
                    operation,
                    BinaryOperation::ShiftLeft | BinaryOperation::ShiftRight
                );
                if is_shift && value.known.is_number() {
                    // The type of the number of bits does not matter.
                    self.build_binary(operation, old, value.clone(), place)?;
                    return Some(value);
                }
                if matches!(
                    operation,
                    BinaryOperation::Divide | BinaryOperation::Remainder
                ) {
                    self.warn_lost_bits(&value);
                }
                let is_sum = matches!(
                    operation,
                    BinaryOperation::Add | BinaryOperation::Subtract
                );
                if known.kind == KnownKind::Char
                    && is_sum
                    && value.known.is_number()
                {
                    // As with ++, it stays a character.
                    return self.convert_number(value, &KnownKind::U8);
                }
                if known.kind == KnownKind::U16
                    && value.known.is_number()
                    && has_values(&KnownKind::I16, value.get_wanted_range())
                {
                    // As x = x + y, which needs no cast either.
                    let value = self.widen(value, &known.kind);
                    if value.get_value() == Some(0) {
                        self.build_binary(
                            operation,
                            old,
                            value.clone(),
                            place,
                        )?;
                    }
                    return Some(value);
                }
                let is_zero = value.get_value() == Some(0);
                let value = self.convert(value, &known)?;
                if is_zero {
                    // Only a division can be a mistake here.
                    self.build_binary(operation, old, value.clone(), place)?;
                }
                Some(value)
            }
            _ => {
                self.report_operands(operation, target, &value, place);
                None
            }
        }
    }

    /// Verify that something can be changed.
    ///
    /// # Arguments
    /// * `target` - What stands in front of the `=`.
    ///
    /// # Returns
    /// Nothing if it cannot, which is reported.
    pub(super) fn verify_target(&mut self, target: &Typed) -> Option<()> {
        let (kind, text) = if target.get_value().is_some() {
            let text = "this is a constant, it cannot be changed".to_string();
            (MessageKind::ReadOnly, text)
        } else if !target.is_in_memory() {
            let text = "this is only a value, nothing can be stored in it";
            (MessageKind::WrongAssignment, text.to_string())
        } else if self.is_input(target) && target.known.is_read_only() {
            let name = target.find_variable().unwrap_or_default();
            let text = format!("{name} is in, it can only be read");
            (MessageKind::ReadOnly, text)
        } else if target.known.is_read_only() {
            let hint = match target.known.kind {
                KnownKind::StringAddress => {
                    "; a const char* can lead to another string"
                }
                _ => "",
            };
            let text =
                format!("this is {}, it can only be read{hint}", target.known);
            (MessageKind::ReadOnly, text)
        } else if let KnownKind::Array(..) = target.known.kind {
            let text = "an array cannot be changed as a whole, only its \
                        elements";
            (MessageKind::WrongType, text.to_string())
        } else {
            return Some(());
        };
        self.report(target.place, kind, text);
        None
    }

    /// Check whether something belongs to an `in` parameter.
    ///
    /// # Arguments
    /// * `value` - The expression.
    ///
    /// # Returns
    /// True for the parameter and its parts.
    pub(super) fn is_input(&self, value: &Typed) -> bool {
        let local = value
            .find_variable()
            .and_then(|n| self.position.scopes.find(n));
        local.is_some_and(|local| local.word == "in")
    }

    /// Build a step such as `x++`.
    ///
    /// # Arguments
    /// * `operation` - The operation.
    /// * `target` - What is changed.
    /// * `place` - Where the sign is.
    ///
    /// # Returns
    /// The step, or nothing after a mistake.
    fn build_step(
        &mut self,
        operation: StepOperation,
        target: Typed,
        place: Place,
    ) -> Option<Typed> {
        self.verify_target(&target)?;
        let is_possible = match &target.known.kind {
            KnownKind::Pointer(pointed) => pointed.kind != KnownKind::Void,
            _ => target.known.is_number(),
        };
        if !is_possible {
            let text = format!(
                "++ and -- need a number or an address, but this is {}",
                target.known
            );
            self.report(place, MessageKind::WrongType, text);
            return None;
        }
        let known = KnownType::new(target.known.kind.clone());
        let kind = TypedKind::Step(operation, Box::new(target));
        Some(Typed::new(kind, known, place))
    }

    /// Build what is at an address.
    ///
    /// # Arguments
    /// * `value` - The address.
    /// * `place` - Where the `*` or `->` is.
    ///
    /// # Returns
    /// The expression, or nothing after a mistake.
    fn build_follow(&mut self, value: Typed, place: Place) -> Option<Typed> {
        self.verify_string_place(&value)?;
        let value = convert_array(value);
        if let KnownKind::Function(_) = value.known.kind {
            return Some(follow_function(value));
        }
        let KnownKind::Pointer(target) = &value.known.kind else {
            let text =
                format!("an address is needed here, not {}", value.known);
            self.report(place, MessageKind::WrongType, text);
            return None;
        };
        let target = self.verify_pointed(target, place)?;
        let kind = TypedKind::Unary(UnaryOperation::Follow, Box::new(value));
        Some(Typed::new(kind, target, place))
    }

    /// Verify that it is known what is at an address.
    ///
    /// # Arguments
    /// * `target` - The type behind the pointer.
    /// * `place` - Where the address is used.
    ///
    /// # Returns
    /// The type, or nothing for `void`, which is reported.
    fn verify_pointed(
        &mut self,
        target: &KnownType,
        place: Place,
    ) -> Option<KnownType> {
        if target.kind != KnownKind::Void {
            return Some(target.clone());
        }
        let text = "void* does not say what is at the address; a cast to \
                    another pointer does";
        self.report(place, MessageKind::WrongType, text.to_string());
        None
    }

    /// Build the address of something.
    ///
    /// # Arguments
    /// * `value` - What the address is wanted of.
    /// * `place` - Where the `&` is.
    ///
    /// # Returns
    /// The address, or nothing after a mistake.
    fn build_locate(&mut self, value: Typed, place: Place) -> Option<Typed> {
        // The name of a function is its address already. As in C, both ways to
        // write it mean the same.
        if let TypedKind::Function(_) = value.kind {
            return Some(value);
        }
        if !value.is_in_memory() {
            let text = "only something in memory has an address, not a \
                        number or a calculation";
            self.report(place, MessageKind::WrongType, text.to_string());
            return None;
        }
        if self.is_input(&value) {
            let name = value.find_variable().unwrap_or_default();
            let text = format!(
                "{name} is in, so it may be only in a register, and has no \
                 address"
            );
            self.report(place, MessageKind::ReadOnly, text);
            return None;
        }
        if value.known.kind == KnownKind::String(None) {
            let name = value.find_variable().unwrap_or_default();
            let text = format!(
                "the size of {name} is only known when the program runs, so \
                 there is no type for its address; {name} alone becomes a \
                 char* with the same address"
            );
            self.report(place, MessageKind::WrongType, text);
            return None;
        }
        let pointer = KnownKind::Pointer(Box::new(value.known.clone()));
        let kind = TypedKind::Unary(UnaryOperation::Locate, Box::new(value));
        Some(Typed::new(kind, KnownType::new(pointer), place))
    }

    /// Warn if a constant index is not in its array.
    ///
    /// # Arguments
    /// * `array` - The array. Nobody knows how much is behind an address.
    /// * `index` - The number of the element. Only constants are checked, the
    ///   running program never checks an index.
    /// * `is_located` - Whether only its address is needed. The one behind the
    ///   last element is possible then, as the end of a loop.
    fn verify_index(&mut self, array: &Typed, index: &Typed, is_located: bool) {
        let (count, word) = match &array.known.kind {
            KnownKind::Array(_, Some(count)) => (count, "array"),
            KnownKind::String(Some(count)) => (count, "string"),
            _ => return,
        };
        let Some(number) = index.get_value() else {
            return;
        };
        let end = count + i64::from(is_located);
        if index.known.is_number() && !(0..end).contains(&number) {
            let text = format!(
                "this {word} has the elements 0 to {}, but not {number}; the \
                 program will not check it",
                count - 1
            );
            self.warn(index.place, MessageKind::WrongIndex, text);
        }
    }

    /// Build an element of an array, or of what a pointer points to.
    ///
    /// # Arguments
    /// * `array` - The array or address.
    /// * `index` - The number of the element.
    /// * `place` - Where the `[` is.
    ///
    /// # Returns
    /// The element, or nothing after a mistake.
    fn build_element(
        &mut self,
        mut array: Typed,
        mut index: Typed,
        place: Place,
    ) -> Option<Typed> {
        self.verify_string_place(&array)?;
        if array.known.kind == KnownKind::StringAddress {
            array = convert_array(array);
        }
        let element = match &array.known.kind {
            KnownKind::Array(element, count) => {
                // Lost bits cannot matter: C would leave the array here.
                if count.is_some_and(|count| count <= SMALL_ARRAY) {
                    index.is_cut = false;
                }
                (**element).clone()
            }
            KnownKind::String(_) => {
                index.is_cut = false;
                find_character(&array.known)
            }
            KnownKind::Pointer(target) => self.verify_pointed(target, place)?,
            _ => {
                let text = format!(
                    "[ ] needs an array or an address, not {}",
                    array.known
                );
                self.report(place, MessageKind::WrongType, text);
                return None;
            }
        };
        if !index.known.is_number() {
            let text = format!(
                "a number is needed between [ and ], not {}",
                index.known
            );
            self.report(index.place, MessageKind::WrongType, text);
            return None;
        }
        let index = self.widen_index(index)?;
        let kind = TypedKind::Element(Box::new(array), Box::new(index));
        Some(Typed::new(kind, element, place))
    }

    /// Build a field of a struct.
    ///
    /// # Arguments
    /// * `value` - The struct.
    /// * `name` - The name of the field.
    /// * `place` - Where the `.` or `->` is.
    ///
    /// # Returns
    /// The field, or nothing after a mistake.
    fn build_field(
        &mut self,
        value: Typed,
        name: &str,
        place: Place,
    ) -> Option<Typed> {
        let KnownKind::Structure(structure) = &value.known.kind else {
            let is_pointer = matches!(
                &value.known.kind,
                KnownKind::Pointer(target)
                    if matches!(target.kind, KnownKind::Structure(_))
            );
            let mut text =
                format!("a struct is needed here, not {}", value.known);
            if is_pointer {
                text += &format!("; behind an address, write ->{name}");
            }
            self.report(place, MessageKind::WrongType, text);
            return None;
        };
        let (index, _) = self.find_symbol(structure)?;
        let mut fields = self.find_layout(index)?.fields.into_iter();
        let Some(field) = fields.find(|field| field.name == name) else {
            let text = format!("{structure} has no field {name}");
            self.report(place, MessageKind::UnknownName, text);
            return None;
        };
        let known = if value.known.is_constant {
            field.known.to_constant()
        } else {
            field.known
        };
        let kind = TypedKind::Field(Box::new(value), name.to_string());
        Some(Typed::new(kind, known, place))
    }

    /// Verify that something has a value at all.
    ///
    /// # Arguments
    /// * `value` - The expression.
    ///
    /// # Returns
    /// Nothing for the call of a `void` function, which is reported.
    pub(super) fn verify_value(&mut self, value: &Typed) -> Option<()> {
        if value.known.kind != KnownKind::Void {
            return Some(());
        }
        let text = "a value is needed here, but this is void".to_string();
        self.report(value.place, MessageKind::WrongType, text);
        None
    }

    /// Verify that something is a condition.
    ///
    /// # Arguments
    /// * `value` - The expression.
    /// * `user` - What needs the condition.
    ///
    /// # Returns
    /// Nothing if it is none, which is reported.
    fn verify_condition(&mut self, value: &Typed, user: &str) -> Option<()> {
        if value.known.kind == KnownKind::Bool {
            return Some(());
        }
        self.report_no_condition(value, user);
        None
    }

    /// Report that something is no condition.
    ///
    /// # Arguments
    /// * `value` - The expression.
    /// * `user` - What needs the condition.
    pub(super) fn report_no_condition(&mut self, value: &Typed, user: &str) {
        let mut text = format!(
            "{user} needs a comparison or a bool, but this is {}",
            value.known
        );
        if value.known.is_number() {
            text += "; for a number write x != 0";
        }
        text += describe_missing_call(value);
        self.report(value.place, MessageKind::WrongType, text);
    }

    /// Find the type of what `sizeof` measures.
    ///
    /// # Arguments
    /// * `expression` - A name, a string or a part of something in memory.
    ///
    /// # Returns
    /// The type, or nothing after a mistake.
    fn find_measured_type(
        &mut self,
        expression: &Expression,
    ) -> Option<KnownType> {
        let place = expression.place;
        match &expression.kind {
            ExpressionKind::Name(name) => self.find_name_type(name, place),
            ExpressionKind::StringConstant(_)
            | ExpressionKind::Field(..)
            | ExpressionKind::PointedField(..)
            | ExpressionKind::Element(..)
            | ExpressionKind::Unary(UnaryOperation::Follow, _) => {
                Some(self.type_part(expression, true)?.known)
            }
            _ => {
                self.type_part(expression, true);
                let text = "sizeof is only possible for a type or something \
                            in memory, not for a calculation";
                self.report(place, MessageKind::NoConstant, text.to_string());
                None
            }
        }
    }

    /// Find the type of a variable or constant, or a type itself.
    ///
    /// # Arguments
    /// * `name` - The name.
    /// * `place` - Where it is used.
    ///
    /// # Returns
    /// The type, or nothing after a mistake.
    ///
    /// # Details
    /// The value of a constant is not asked for, so `sizeof(X)` is possible in
    /// the value of `X`.
    fn find_name_type(
        &mut self,
        name: &str,
        place: Place,
    ) -> Option<KnownType> {
        if let Some(local) = self.position.scopes.find(name) {
            return local.known.clone();
        }
        let Some((index, symbol)) = self.find_symbol(name) else {
            self.position.unknown.push((name.to_string(), place));
            return None;
        };
        let text = match symbol.kind {
            SymbolKind::Structure(_) => {
                let kind = KnownKind::Structure(name.to_string());
                return Some(KnownType::new(kind));
            }
            SymbolKind::FunctionType(_) => {
                let kind = KnownKind::Function(name.to_string());
                return Some(KnownType::new(kind));
            }
            SymbolKind::Alias(_) | SymbolKind::Variable(..) => {
                return self.find_type(index);
            }
            SymbolKind::EnumValue(..) => {
                format!("{name} is only a number, it has no type and no size")
            }
            kind => format!("{name} is {}, it has no size", kind.describe()),
        };
        self.report(place, MessageKind::WrongName, text);
        None
    }

    /// Report all unknown names since the last time, each once.
    ///
    /// # Details
    /// At the end of a function, all its variables are known. So the message
    /// can say whether there is one with this name at another place.
    ///
    /// The steps of a `for` are checked behind its body, but the first place in
    /// the source is reported.
    pub(super) fn report_unknown_names(&mut self) {
        let mut reported: Vec<String> = Vec::new();
        let mut unknown = std::mem::take(&mut self.position.unknown);
        unknown.sort_by_key(|(_, place)| (place.line, place.column));
        for (name, place) in unknown {
            if reported.contains(&name) {
                continue;
            }
            let text = match self.position.scopes.find_anywhere(&name) {
                Some(local) => format!(
                    "{name} is not known here; the one in line {} begins \
                     behind its declaration and ends with its block",
                    local.place.line
                ),
                None => format!("{name} is unknown"),
            };
            self.report(place, MessageKind::UnknownName, text);
            reported.push(name);
        }
    }
}

/// Build a string. It is an array of characters that can only be read.
///
/// # Arguments
/// * `characters` - Its characters.
/// * `place` - Where it is.
///
/// # Returns
/// The string. Its type has room for the 0 that follows.
pub(super) fn build_string(characters: &[u8], place: Place) -> Typed {
    let element = KnownType {
        kind: KnownKind::Char,
        is_constant: true,
    };
    let count = characters.len() as i64 + 1;
    let kind = KnownKind::Array(Box::new(element), Some(count));
    let value = TypedKind::StringConstant(characters.to_vec());
    Typed::new(value, KnownType::new(kind), place)
}

/// Build the function that a pointer leads to, as in `(*handler)(5)`.
///
/// # Arguments
/// * `value` - The pointer, or the name of a function.
///
/// # Returns
/// The same address, as in C. It is only a value: `*handler = on_key` does not
/// change the pointer.
fn follow_function(value: Typed) -> Typed {
    if let TypedKind::Function(_) = value.kind {
        return value;
    }
    let (known, place) = (value.known.clone(), value.place);
    Typed::new(TypedKind::Convert(Box::new(value)), known, place)
}

#[cfg(test)]
#[path = "../../tests/unit/checker/test_expressions.rs"]
mod tests;
