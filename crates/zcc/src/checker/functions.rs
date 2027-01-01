//! Calls of functions.
//!
//! A call needs the *signature* of the function: the types of its parameters
//! and of its result. The function can stand anywhere, so the signature is
//! worked out when somebody asks for it, as all other answers.
//!
//! The compiler calls some functions itself, by a fixed name (D128). For two
//! structs of type `f5`:
//!
//! | Source | Call |
//! |---|---|
//! | `a + b`, also `- * /` | `add_f5(a, b)`, `subtract_ multiply_ divide_` |
//! | `-a` | `negate_f5(a)` |
//! | `a == b`, `a != b` | `is_equal_f5(a, b)`, and `!` for the second |
//! | `a < b`, `a > b` | `is_less_f5(a, b)`, `is_less_f5(b, a)` |
//! | `a >= b`, `a <= b` | the same two with `!` |

use super::attributes::find_attribute;
use super::conversions::name_conversion;
use super::names::SymbolKind;
use super::registers::find_name;
use super::strings::is_string;
use super::typed::{CallForm, Typed, TypedKind};
use super::types::{KnownKind, KnownType};
use super::{Checker, Question};
use crate::intermediate::{Called, Convention, Route};
use crate::messages::{MessageKind, Place};
use crate::target::{Register, find_register};
use crate::tree::{
    Argument, Attribute, BinaryOperation, Direction, Expression,
    ExpressionKind, Function, StatementKind, UnaryOperation,
};

/// A signature is what a call has to know about a function.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Signature {
    /// What it takes, in the order of the source.
    pub parameters: Vec<KnownParameter>,
    /// The type of its result. Nothing if there is a mistake in it.
    pub result: Option<KnownType>,
}

/// A known parameter is a parameter with its type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct KnownParameter {
    /// Its name. If it has none, `argument 1` and so on, for messages.
    pub name: String,
    /// What it means.
    pub direction: Direction,
    /// Whether its value stands in the program behind the call.
    pub is_at_return_address: bool,
    /// Its type. Nothing if there is a mistake in it.
    pub known: Option<KnownType>,
}

impl KnownParameter {
    /// Check whether the function gets a buffer for a string.
    ///
    /// # Returns
    /// True for `str` and `out str`. Then the address goes in, also with
    /// `out`, and the size behind it.
    pub fn is_buffer(&self) -> bool {
        let known = self.known.as_ref();
        known.is_some_and(|known| matches!(known.kind, KnownKind::String(_)))
    }
}

impl Checker<'_> {
    /// Find the signature of a function.
    ///
    /// # Arguments
    /// * `index` - Its symbol.
    ///
    /// # Returns
    /// The signature. Nothing if it is no function and no type of one, or if
    /// it needs itself.
    pub(super) fn find_signature(&mut self, index: usize) -> Option<Signature> {
        if let Some(answer) = self.signatures.get(&index) {
            return answer.clone();
        }
        let function = self.get_function(index)?;
        if !self.begin_step(Question::Signature, index) {
            return None;
        }
        let parameters = (1..).zip(&function.parameters);
        let parameters = parameters.map(|(number, parameter)| KnownParameter {
            name: if parameter.name.is_empty() {
                format!("argument {number}")
            } else {
                parameter.name.clone()
            },
            direction: parameter.direction,
            is_at_return_address: find_attribute(
                &parameter.attributes,
                "atreturnaddress",
            )
            .is_some(),
            known: self.resolve_type(&parameter.wanted),
        });
        let parameters = parameters.collect();
        let result = self.resolve_type(&function.result);
        self.end_step();
        let answer = Some(Signature { parameters, result });
        self.signatures.insert(index, answer.clone());
        answer
    }

    /// List the parameters of a function, in a program without mistakes.
    ///
    /// # Arguments
    /// * `name` - The function.
    ///
    /// # Returns
    /// The parameters in the order of the source.
    pub(crate) fn list_parameters(&self, name: &str) -> &[KnownParameter] {
        let signature = self.get_signature(name);
        signature.map_or(&[], |signature| &signature.parameters)
    }

    /// Find what a call has to know about a function.
    ///
    /// # Arguments
    /// * `name` - The function.
    ///
    /// # Returns
    /// Its types. Nothing if there is no such function.
    pub(crate) fn get_signature(&self, name: &str) -> Option<&Signature> {
        let (index, _) = self.find_symbol(name)?;
        self.signatures.get(&index)?.as_ref()
    }

    /// Check whether a function never comes back.
    ///
    /// # Arguments
    /// * `name` - The function.
    ///
    /// # Returns
    /// True if it is `[noreturn]`.
    pub(crate) fn is_without_return(&self, name: &str) -> bool {
        let found = self.find_symbol(name);
        found.is_some_and(|(index, _)| self.has_attribute(index, "noreturn"))
    }

    /// Check whether the compiler does not write the code of a function.
    ///
    /// # Arguments
    /// * `name` - The function.
    ///
    /// # Returns
    /// True if it is `extern` or `naked`.
    pub(super) fn is_foreign(&self, name: &str) -> bool {
        let Some((index, symbol)) = self.find_symbol(name) else {
            return false;
        };
        let SymbolKind::Function(function) = symbol.kind else {
            return false;
        };
        function.body.is_none() || self.is_naked(index)
    }

    /// Check whether the assembly of a function takes the place of each call.
    ///
    /// # Arguments
    /// * `name` - The function.
    ///
    /// # Returns
    /// True if it is `naked inline`. It has no way back, so this always
    /// happens. For others, `inline` is only a wish.
    pub(crate) fn is_inserted(&self, name: &str) -> bool {
        let found = self.find_symbol(name).map(|(_, symbol)| symbol.kind);
        matches!(found, Some(SymbolKind::Function(function))
            if function.is_inserted())
    }

    /// Find out how a function is called by its name.
    ///
    /// # Arguments
    /// * `name` - The function.
    ///
    /// # Returns
    /// The function for a step.
    pub(crate) fn build_called(&self, name: &str) -> Called {
        if self.is_inserted(name) {
            Called::Inserted(name.to_string())
        } else {
            Called::Function(name.to_string())
        }
    }

    /// Find out what the source says about the calls of a function.
    ///
    /// # Arguments
    /// * `name` - The function, or a type of function pointers.
    ///
    /// # Returns
    /// How everything travels, and what changes.
    pub(crate) fn find_convention(&self, name: &str) -> Convention {
        let mut convention = Convention::default();
        let Some((index, symbol)) = self.find_symbol(name) else {
            return convention;
        };
        let (SymbolKind::Function(function)
        | SymbolKind::FunctionType(function)) = symbol.kind
        else {
            return convention;
        };
        let signature = self.signatures.get(&index).and_then(Option::as_ref);
        let result = signature.and_then(|known| known.result.as_ref());
        match result.map(|known| &known.kind) {
            None | Some(KnownKind::Void) => {}
            // The address of the place for it is the first argument.
            Some(KnownKind::Structure(_)) => {
                convention.arguments.push(Route::Usual);
            }
            // For a string, its size follows. Where the string ends comes back,
            // with the number of bytes that are left there.
            Some(KnownKind::String(_)) => {
                convention.arguments.extend([Route::Usual; 2]);
                convention.results.extend([Route::Usual; 2]);
            }
            Some(_) => {
                let route = find_route(&function.attributes, "returns");
                convention.results.push(route);
            }
        }
        let known = signature.map_or(&[][..], |known| &known.parameters);
        for (parameter, known) in function.parameters.iter().zip(known) {
            let attributes = &parameter.attributes;
            if find_attribute(attributes, "atreturnaddress").is_some() {
                continue;
            }
            let route = find_route(attributes, "register");
            if known.is_buffer() {
                convention.arguments.extend([route, Route::Usual]);
            } else if parameter.direction == Direction::Out {
                convention.results.push(route);
            } else {
                convention.arguments.push(route);
            }
        }
        let changes = find_attribute(&function.attributes, "changes");
        convention.changes = changes.map(|changes| {
            let values = changes.values.iter();
            values.filter_map(find_named_register).collect()
        });
        convention
    }

    /// Check whether a function needs a place of its own for its result.
    ///
    /// # Arguments
    /// * `name` - The function.
    ///
    /// # Returns
    /// True if it is `[careful]`.
    pub(crate) fn is_careful(&self, name: &str) -> bool {
        let found = self.find_symbol(name);
        found.is_some_and(|(index, _)| self.has_attribute(index, "careful"))
    }

    /// Find the value that a constant function returns, with its types.
    ///
    /// # Arguments
    /// * `index` - Its symbol.
    ///
    /// # Returns
    /// The value, in which the parameters are names. Nothing after a mistake,
    /// or if it is no constant function.
    pub(super) fn find_body(&mut self, index: usize) -> Option<Typed> {
        if let Some(answer) = self.bodies.get(&index) {
            return answer.clone();
        }
        let SymbolKind::Function(function) = self.symbols[index].kind else {
            return None;
        };
        let value = get_returned_value(function)?;
        let result = self.find_signature(index)?.result;
        if !self.begin_step(Question::Body, index) {
            return None;
        }
        self.position.is_in_function = true;
        self.position.scopes.begin();
        self.add_parameters(function);
        let answer = result.and_then(|result| self.type_for(value, &result));
        self.report_unknown_names();
        self.end_step();
        self.bodies.insert(index, answer.clone());
        answer
    }

    /// Find the types of a call.
    ///
    /// # Arguments
    /// * `function` - What is called.
    /// * `arguments` - What is passed to it.
    /// * `place` - Where the call is.
    ///
    /// # Returns
    /// The call, or nothing after a mistake.
    pub(super) fn type_call(
        &mut self,
        function: &Expression,
        arguments: &[Argument],
        place: Place,
    ) -> Option<Typed> {
        let called = self.find_called(function);
        let signature = called
            .as_ref()
            .and_then(|(index, ..)| self.find_signature(*index));
        let (Some((index, name, form)), Some(signature)) = (called, signature)
        else {
            self.type_lost_arguments(arguments);
            return None;
        };
        if self.has_attribute(index, "interrupt") {
            let text = format!(
                "{name} is an interrupt function, only the hardware calls it"
            );
            self.report(place, MessageKind::WrongCall, text);
        }
        let expected = signature.parameters.len();
        if arguments.len() != expected {
            let unit = if expected == 1 { "" } else { "s" };
            let text = format!(
                "{name} needs {expected} argument{unit}, not {}",
                arguments.len()
            );
            self.report(place, MessageKind::WrongArguments, text);
            self.type_lost_arguments(arguments);
            return None;
        }
        let mut values = Vec::new();
        for (argument, parameter) in arguments.iter().zip(&signature.parameters)
        {
            values.push(self.type_argument(argument, parameter, place));
        }
        let values = values.into_iter().collect::<Option<Vec<_>>>()?;
        let values =
            self.verify_string_pieces(values, &signature.parameters)?;
        let kind = TypedKind::Call(name, values, form);
        let result = KnownType::new(signature.result?.kind);
        Some(Typed::new(kind, result, place))
    }

    /// Find the function that is called.
    ///
    /// # Arguments
    /// * `function` - What stands in front of the brackets.
    ///
    /// # Returns
    /// Its symbol and name, and how it is called. If a pointer leads to it,
    /// they are those of the type. Nothing after a mistake.
    fn find_called(
        &mut self,
        function: &Expression,
    ) -> Option<(usize, String, CallForm)> {
        let place = function.place;
        if let ExpressionKind::Name(name) = &function.kind
            && self.position.scopes.find(name).is_none()
            && let Some((_, symbol)) = self.find_symbol(name)
            && !matches!(
                symbol.kind,
                SymbolKind::Function(_) | SymbolKind::Variable(..)
            )
        {
            let found = symbol.kind.describe();
            let text = format!("{name} is {found}, not a function");
            self.report(place, MessageKind::WrongName, text);
            return None;
        }
        // Only here can it be inline. Everywhere else, its name is an address.
        if let ExpressionKind::Name(name) = &function.kind
            && self.position.scopes.find(name).is_none()
            && let Some((index, symbol)) = self.find_symbol(name)
            && let SymbolKind::Function(_) = symbol.kind
        {
            return Some((index, name.clone(), CallForm::Named));
        }
        let pointer = self.type_expression(function)?;
        if let KnownKind::Function(name) = &pointer.known.kind {
            let name = name.clone();
            let (index, _) = self.find_symbol(&name)?;
            let form = match pointer.kind {
                TypedKind::Function(_) => CallForm::Named,
                _ => CallForm::Pointer(Box::new(pointer)),
            };
            return Some((index, name, form));
        }
        let text = format!(
            "only a function or a function pointer can be called, but this \
             is {}",
            pointer.known
        );
        self.report(place, MessageKind::WrongName, text);
        None
    }

    /// Find the types in arguments that belong to a mistake.
    ///
    /// # Arguments
    /// * `arguments` - The arguments.
    fn type_lost_arguments(&mut self, arguments: &[Argument]) {
        for argument in arguments {
            if let Argument::Value(value) | Argument::Result(value) = argument {
                self.type_lost_expression(value);
            }
        }
    }

    /// Find the types of an argument, and convert it for its parameter.
    ///
    /// # Arguments
    /// * `argument` - The argument.
    /// * `parameter` - The parameter.
    /// * `place` - Where the call is.
    ///
    /// # Returns
    /// The argument, or nothing after a mistake.
    fn type_argument(
        &mut self,
        argument: &Argument,
        parameter: &KnownParameter,
        place: Place,
    ) -> Option<Typed> {
        let name = &parameter.name;
        let is_result = parameter.direction == Direction::Out;
        match (argument, &parameter.known) {
            (Argument::Value(value), _) if is_result => {
                self.type_lost_expression(value);
                let text = format!(
                    "{name} is a result, so write out in front of the variable"
                );
                self.report(value.place, MessageKind::WrongArguments, text);
                None
            }
            (Argument::Result(value), _) if !is_result => {
                self.type_lost_expression(value);
                let text =
                    format!("{name} is no result, so out is not possible here");
                self.report(value.place, MessageKind::WrongArguments, text);
                None
            }
            (Argument::IgnoredResult, _) if !is_result => {
                let text = format!("the value for {name} is missing");
                self.report(place, MessageKind::WrongArguments, text);
                None
            }
            (Argument::Value(value) | Argument::Result(value), None) => {
                self.type_lost_expression(value);
                None
            }
            (Argument::IgnoredResult, known) => {
                let known = KnownType::new(known.as_ref()?.kind.clone());
                Some(Typed::new(TypedKind::IgnoredResult, known, place))
            }
            (Argument::Value(value), Some(known))
                if matches!(known.kind, KnownKind::Array(_, Some(_)))
                    && !parameter.is_at_return_address
                    && !matches!(
                        value.kind,
                        ExpressionKind::List(_)
                            | ExpressionKind::StringConstant(_)
                    ) =>
            {
                let typed = self.type_expression(value)?;
                self.locate_array(typed, parameter, known)
            }
            (Argument::Value(value), Some(known))
                if matches!(known.kind, KnownKind::String(_)) =>
            {
                let typed = self.type_expression(value)?;
                self.locate_string(typed, name)
            }
            (Argument::Value(value), Some(known))
                if self.is_piece_type(&known.kind) =>
            {
                let typed = self.type_expression(value)?;
                match is_string(&typed) {
                    true => self.build_string_pieces(typed, known),
                    false => self.convert(typed, known),
                }
            }
            (Argument::Value(value), Some(known)) => {
                let typed = self.type_for(value, known)?;
                if parameter.is_at_return_address {
                    self.evaluate_data(typed)
                } else {
                    Some(typed)
                }
            }
            (Argument::Result(value), Some(known)) => {
                let target = self.type_expression(value)?;
                self.verify_target(&target)?;
                let is_same = match known.kind {
                    // Its size travels with it, so any is possible.
                    KnownKind::String(_) => {
                        matches!(target.known.kind, KnownKind::String(_))
                    }
                    _ => target.known.kind == known.kind,
                };
                if is_same {
                    return Some(target);
                }
                let text = format!(
                    "{name} is {known}, so the variable for it has to be, \
                     too, not {}",
                    target.known
                );
                self.report(value.place, MessageKind::WrongArguments, text);
                None
            }
        }
    }

    /// Build the address of an array for a parameter that is an array.
    ///
    /// # Arguments
    /// * `value` - The argument.
    /// * `parameter` - The parameter.
    /// * `known` - Its type.
    ///
    /// # Returns
    /// The address, or nothing after a mistake.
    ///
    /// # Details
    /// The function works with the array of the caller. So an array that can
    /// only be read needs a parameter that is not changed either.
    fn locate_array(
        &mut self,
        value: Typed,
        parameter: &KnownParameter,
        known: &KnownType,
    ) -> Option<Typed> {
        let name = &parameter.name;
        if value.known.to_constant() != known.to_constant() {
            let mut text =
                format!("{name} is {known}, but this is {}", value.known);
            if let KnownKind::Array(element, _) = &known.kind {
                text += &format!(
                    "; a parameter {element}* takes arrays of any size"
                );
            }
            self.report(value.place, MessageKind::WrongType, text);
            return None;
        }
        let is_kept =
            parameter.direction == Direction::In || known.is_read_only();
        if !is_kept && (value.known.is_read_only() || self.is_input(&value)) {
            let text = format!(
                "this array can only be read, but the function can change \
                 {name}, which is not const"
            );
            self.report(value.place, MessageKind::ReadOnly, text);
            return None;
        }
        let place = value.place;
        let pointer = KnownKind::Pointer(Box::new(known.clone()));
        let kind = TypedKind::Unary(UnaryOperation::Locate, Box::new(value));
        Some(Typed::new(kind, KnownType::new(pointer), place))
    }

    /// Build an operation with a struct on at least one side.
    ///
    /// # Arguments
    /// * `operation` - The operation.
    /// * `left` - The value in front of its sign.
    /// * `right` - The value behind it.
    /// * `place` - Where the sign is.
    ///
    /// # Returns
    /// The call of its function, or nothing after a mistake.
    pub(super) fn build_struct_operation(
        &mut self,
        operation: BinaryOperation,
        left: Typed,
        right: Typed,
        place: Place,
    ) -> Option<Typed> {
        use BinaryOperation as Operation;
        // The function, whether the sides are swapped, and whether ! follows.
        let (prefix, is_swapped, is_inverted) = match operation {
            Operation::Add => ("add", false, false),
            Operation::Subtract => ("subtract", false, false),
            Operation::Multiply => ("multiply", false, false),
            Operation::Divide => ("divide", false, false),
            Operation::Equal => ("is_equal", false, false),
            Operation::NotEqual => ("is_equal", false, true),
            Operation::Less => ("is_less", false, false),
            Operation::Greater => ("is_less", true, false),
            Operation::LessOrEqual => ("is_less", true, true),
            Operation::GreaterOrEqual => ("is_less", false, true),
            _ => {
                self.report_operands(operation, &left, &right, place);
                return None;
            }
        };
        let is_left = matches!(left.known.kind, KnownKind::Structure(_));
        let known = if is_left { &left.known } else { &right.known };
        let known = KnownType::new(known.kind.clone());
        let KnownKind::Structure(name) = &known.kind else {
            return None;
        };
        if !self.can_become(&left.known, &known)
            || !self.can_become(&right.known, &known)
        {
            self.report_operands(operation, &left, &right, place);
            return None;
        }
        let left = self.convert(left, &known)?;
        let right = self.convert(right, &known)?;
        let values = if is_swapped {
            vec![right, left]
        } else {
            vec![left, right]
        };
        let mut call = self.build_struct_call(prefix, name, values, place)?;
        if let TypedKind::Call(_, _, form) = &mut call.kind
            && is_swapped
        {
            *form = CallForm::SwappedOperator;
        }
        if !is_inverted {
            return Some(call);
        }
        let known = call.known.clone();
        let kind = TypedKind::Unary(UnaryOperation::Not, Box::new(call));
        Some(Typed::new(kind, known, place))
    }

    /// Build the call of the function for an operator between structs.
    ///
    /// # Arguments
    /// * `prefix` - What its name begins with, such as `add`.
    /// * `name` - The struct.
    /// * `values` - The operands, all with this type.
    /// * `place` - Where the sign is.
    ///
    /// # Returns
    /// The call, or nothing if there is no such function, which is reported.
    pub(super) fn build_struct_call(
        &mut self,
        prefix: &str,
        name: &str,
        values: Vec<Typed>,
        place: Place,
    ) -> Option<Typed> {
        let function = format!("{prefix}_{name}");
        let structure = KnownKind::Structure(name.to_string());
        let result = if prefix.starts_with("is_") {
            KnownKind::Bool
        } else {
            structure.clone()
        };
        let kinds = vec![structure; values.len()];
        self.build_fixed_call(&function, values, &kinds, &result, place)
    }

    /// Build the call of a function that converts a value.
    ///
    /// # Arguments
    /// * `value` - The value.
    /// * `wanted` - The type that it gets.
    /// * `place` - Where the conversion is.
    ///
    /// # Returns
    /// The call, or nothing after a mistake.
    pub(super) fn build_conversion(
        &mut self,
        value: Typed,
        wanted: &KnownKind,
        place: Place,
    ) -> Option<Typed> {
        let kinds = [value.known.kind.clone()];
        let function = name_conversion(&kinds[0], wanted);
        self.build_fixed_call(&function, vec![value], &kinds, wanted, place)
    }

    /// Build the call of a function that the compiler finds by its name.
    ///
    /// # Arguments
    /// * `function` - Its name.
    /// * `values` - The arguments.
    /// * `kinds` - The types that its parameters need.
    /// * `result` - The type that its result needs.
    /// * `place` - Where it is needed.
    ///
    /// # Returns
    /// The call. Nothing if there is no such function, or if its types are
    /// others, which is reported.
    fn build_fixed_call(
        &mut self,
        function: &str,
        values: Vec<Typed>,
        kinds: &[KnownKind],
        result: &KnownKind,
        place: Place,
    ) -> Option<Typed> {
        let found = self.find_symbol(function);
        let Some((index, SymbolKind::Function(_))) =
            found.map(|(index, symbol)| (index, symbol.kind))
        else {
            let text = format!("this needs a function {function}");
            self.report(place, MessageKind::WrongType, text);
            return None;
        };
        let signature = self.find_signature(index)?;
        let is_right = signature.parameters.len() == kinds.len()
            && signature.parameters.iter().zip(kinds).all(|(found, kind)| {
                found.direction != Direction::Out
                    && found.known.as_ref().is_none_or(|k| k.kind == *kind)
            })
            && signature.result.as_ref().is_none_or(|k| k.kind == *result);
        if !is_right {
            let kinds: Vec<_> = kinds.iter().map(ToString::to_string).collect();
            let text = format!(
                "this needs {result} {function}({}), but the function with \
                 this name has other types",
                kinds.join(", ")
            );
            self.report(place, MessageKind::WrongArguments, text);
            return None;
        }
        // Only conversions have one value of another type.
        let form = if result == &kinds[0] || kinds.len() > 1 {
            CallForm::Operator
        } else {
            CallForm::Named
        };
        let kind = TypedKind::Call(function.to_string(), values, form);
        Some(Typed::new(kind, KnownType::new(result.clone()), place))
    }
}

/// Get the value that a constant function returns.
///
/// # Arguments
/// * `function` - Any function.
///
/// # Returns
/// The expression, or nothing if this is not a single `return` with a value,
/// or if there are further results.
pub(super) fn get_returned_value(function: &Function) -> Option<&Expression> {
    let mut parameters = function.parameters.iter();
    if parameters.any(|parameter| parameter.direction == Direction::Out) {
        return None;
    }
    match function.body.as_deref()? {
        [statement] => match &statement.kind {
            StatementKind::Return(value) => value.as_ref(),
            _ => None,
        },
        _ => None,
    }
}

/// Find out how a value travels.
///
/// # Arguments
/// * `attributes` - The attributes of a parameter, or of a function for its
///   result.
/// * `name` - The attribute with the register.
///
/// # Returns
/// The route.
fn find_route(attributes: &[Attribute], name: &str) -> Route {
    if let Some(register) =
        find_name(attributes, name).and_then(find_named_register)
    {
        Route::Register(register)
    } else if find_attribute(attributes, "stack").is_some() {
        Route::Stack
    } else {
        Route::Usual
    }
}

/// Find the register that a value of an attribute names.
///
/// # Arguments
/// * `value` - The value.
///
/// # Returns
/// The register. Nothing if there is none, which was reported already.
fn find_named_register(value: &Expression) -> Option<&'static Register> {
    let ExpressionKind::Name(name) = &value.kind else {
        return None;
    };
    find_register(name)
}

#[cfg(test)]
#[path = "../../tests/unit/checker/test_functions.rs"]
mod tests;
