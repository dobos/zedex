//! Lowering: the checked statements become intermediate code.
//!
//! An expression is a tree, and steps are a list. The way from one to the
//! other is short: *first the left side, then the right side, then one step
//! for the operation*. Each side does the same with its own parts. For
//! `a * b + c`:
//!
//! ```text
//! +            left side:   t1 = a * b
//! ├─ *         right side:  c, no step is needed
//! │  ├─ a      operation:   t2 = t1 + c
//! │  └─ b
//! └─ c
//! ```
//!
//! So everything is calculated from left to right (D147), with one trap: in
//! `i + i++`, the left side needs no step, it is just `i`. But when the
//! operation runs, `i` has changed. If the right side changes a variable that
//! the left side is, the old value is copied first:
//!
//! ```text
//! t1 = i       the copy
//! t2 = i       the value of i++ is the old one, too
//! i = i + 1
//! t3 = t1 + t2
//! ```
//!
//! If somebody waits for the value already, it goes there directly: `x = a + b`
//! is one step, without a temporary variable.
//!
//! `conditions` has what makes blocks: conditions, loops and `switch`.
//! `addresses` has arrays, pointers and all that is in memory, `data` the start
//! values of variables that are always there, `structures` what is larger than
//! a number, `calls` how functions get their arguments and give back their
//! results, `pieces` the functions that give strings piece by piece.
//! `memory_table` lists the variables that are not stored.
//! `variables` tells the debugger what the source knows.
//!
//! What cannot be translated yet is a *gap*. It is reported and not guessed.

mod addresses;
mod blocks;
mod calls;
mod conditions;
mod data;
mod memory_table;
mod pieces;
mod strings;
mod structures;
mod variables;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Display, Formatter};
use std::path::PathBuf;

use crate::checker::Checker;
use crate::checker::checked::{
    CheckedAssembly, CheckedFunction, CheckedKind, CheckedPart,
    CheckedStatement, NewVariable,
};
use crate::checker::scopes::Local;
use crate::checker::typed::{Typed, TypedKind};
use crate::checker::types::KnownKind;
use crate::intermediate::{
    ADDRESS_TYPE, Assembly, AssemblyPart, Calculation, Data, End,
    ExternalFunction, Function, Item, Location, MemoryBlock, NumberType,
    Parameter, Section, SourceType, SourceVariable, Step, StepKind, Value,
    Variable,
};
use crate::messages::Place;
use crate::operators::Operators;
use crate::tree::{BinaryOperation, Direction, StepOperation, UnaryOperation};
use addresses::{Destination, MemoryUse};
use blocks::Blocks;
use calls::Wanted;
use conditions::Target;
use memory_table::{add_memory_table, is_memory_table, is_table_used};
use variables::Describer;

/// What is missing for constants such as `1.5`.
const FRACTIONS: &str = "numbers with a fraction";

/// What is missing for a string that is copied or put together.
const WRITTEN_STRINGS: &str = "writing a str";

/// A gap is something that lowering cannot do yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gap {
    /// The function or variable with it.
    pub name: String,
    /// What it is.
    pub text: &'static str,
    /// Where it is.
    pub place: Place,
}

impl Display for Gap {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        let line = self.place.line;
        write!(
            formatter,
            "{}, line {line}: {} cannot be translated yet",
            self.name, self.text
        )
    }
}

/// A translation is a whole program in intermediate code.
pub struct Translation {
    /// All data, or what is missing for them. The variables outside of
    /// functions come first.
    pub data: Vec<Result<Data, Gap>>,
    /// Each function with a body in the order of the source, or its first gap.
    /// Those that the compiler has made for a function are behind it.
    pub functions: Vec<Result<Function, Gap>>,
    /// The functions without a body.
    pub external_functions: Vec<ExternalFunction>,
    /// All sections.
    pub sections: Vec<Section>,
    /// What is in the table of the variables that are not stored. Nothing if
    /// the program does not use it.
    pub memory_blocks: Vec<MemoryBlock>,
    /// The paths of all files, seen from the current directory.
    pub paths: Vec<PathBuf>,
    /// The files that belong to a library, by their places on this list. What
    /// nobody uses of them is left out.
    pub libraries: BTreeSet<usize>,
    /// The functions that calculate for operators.
    pub operators: Operators,
    /// The variables outside of functions, for the debugger.
    pub variables: Vec<SourceVariable>,
    /// The types of all variables, for the debugger.
    pub types: Vec<SourceType>,
}

/// Translate a program.
///
/// # Arguments
/// * `checker` - The checked program. It has no mistakes.
///
/// # Returns
/// Its data and functions.
pub fn translate_program(checker: &Checker) -> Translation {
    let mut data = Vec::new();
    let mut describer = Describer::new(checker);
    let mut variables = Vec::new();
    // Where the first use of the table is.
    let mut table_location = None;
    let mut has_table = false;
    for variable in checker.list_variables() {
        if is_memory_table(&variable) {
            has_table = true;
            continue;
        }
        let first = data.len();
        variables.push(describer.describe_global(&variable));
        let found = data::translate_variable(checker, &variable, &mut data);
        data.push(found);
        if table_location.is_none() && is_table_used(&data[first..], &[]) {
            table_location = Some(Location {
                placement: variable.constants,
                ..variable.location
            });
        }
    }
    let mut functions = Vec::new();
    for source in checker.list_functions() {
        let firsts = (data.len(), functions.len());
        let memory = MemoryUse::find(&source);
        for new in memory.list_statics(source.statements) {
            let found = data::translate_static(
                checker, &source, &memory, new, &mut data,
            );
            data.extend(found);
        }
        let translator = Translator::new(checker, &source, &memory, &mut data);
        match translator.translate_function() {
            Ok((mut function, hidden)) => {
                function.locals =
                    describer.describe_locals(&source, &memory, &function);
                functions.push(Ok(function));
                functions.extend(hidden.into_iter().map(Ok));
            }
            Err(gap) => functions.push(Err(gap)),
        }
        if table_location.is_none()
            && is_table_used(&data[firsts.0..], &functions[firsts.1..])
        {
            table_location = Some(Location {
                placement: source.constants.clone(),
                ..source.location.clone()
            });
        }
    }
    let sections = checker.list_sections();
    let table_location = table_location.filter(|_| has_table);
    let memory_blocks = table_location.map_or(vec![], |location| {
        add_memory_table(&mut data, &sections, &location)
    });
    Translation {
        data,
        functions,
        external_functions: checker.list_external_functions(),
        sections,
        memory_blocks,
        paths: checker.list_paths(),
        libraries: checker.list_libraries(),
        operators: Operators::find(checker),
        variables,
        types: describer.types,
    }
}

/// Name a local so that no other one of the function has this name.
///
/// # Arguments
/// * `locals` - All locals of the function.
/// * `local` - Which one it is.
///
/// # Returns
/// Its name. For a second one with this name in another block, it is `i.2`.
fn name_local(locals: &[Local], local: usize) -> String {
    let name = &locals[local].name;
    let others = locals[..local].iter().filter(|other| other.name == *name);
    match others.count() {
        0 => name.clone(),
        count => format!("{name}.{}", count + 1),
    }
}

/// A translator writes the steps of one function.
struct Translator<'a> {
    checker: &'a Checker<'a>,
    source: &'a CheckedFunction<'a>,
    /// Which locals are in memory.
    memory: &'a MemoryUse,
    /// The data of the program so far. Strings are added.
    data: &'a mut Vec<Result<Data, Gap>>,
    /// The functions that this one needs, but that the source does not have.
    hidden: Vec<Function>,
    /// All that the function uses in memory so far.
    items: Vec<Item>,
    /// The last item without a name in the current statement.
    last_temporary_item: Option<usize>,
    /// All variables so far.
    variables: Vec<Variable>,
    /// The variable for each local of the source.
    locals: BTreeMap<usize, usize>,
    /// The variable with the address for the result, if it is a struct or a
    /// string.
    result_address: Option<usize>,
    /// The variable with the size of the place there, if it is a string.
    result_size: Option<usize>,
    /// The variable with the size of each parameter `str`.
    string_sizes: BTreeMap<usize, usize>,
    /// How many names for temporary variables were tried.
    temporaries: usize,
    /// All blocks, also those that are not written yet.
    blocks: Blocks,
    /// The loops and `switch` statements around the current statement. The
    /// last one is inside.
    targets: Vec<Target>,
    /// Where the current statement is.
    place: Place,
}

impl<'a> Translator<'a> {
    /// Build a translator that has not begun yet.
    ///
    /// # Arguments
    /// * `checker` - The checked program.
    /// * `source` - The function.
    /// * `memory` - Which of its locals are in memory.
    /// * `data` - The data of the program so far.
    ///
    /// # Returns
    /// The translator.
    fn new(
        checker: &'a Checker<'a>,
        source: &'a CheckedFunction<'a>,
        memory: &'a MemoryUse,
        data: &'a mut Vec<Result<Data, Gap>>,
    ) -> Self {
        Self {
            checker,
            source,
            memory,
            data,
            hidden: vec![],
            items: vec![],
            last_temporary_item: None,
            variables: vec![],
            locals: BTreeMap::new(),
            result_address: None,
            result_size: None,
            string_sizes: BTreeMap::new(),
            temporaries: 0,
            blocks: Blocks::new(),
            targets: vec![],
            place: source.location.place,
        }
    }

    /// Translate the function.
    ///
    /// # Returns
    /// Its steps, and the functions that it needs, but that the source does not
    /// have.
    ///
    /// # Errors
    /// Fails at the first gap.
    fn translate_function(self) -> Result<(Function, Vec<Function>), Gap> {
        let mut translator = self;
        let source = translator.source;
        let mut parameters = Vec::new();
        let results = match source.result {
            KnownKind::Void => vec![],
            KnownKind::Structure(_) => {
                let address = translator.add_result_address();
                parameters.push(Parameter::ResultAddress(address));
                vec![]
            }
            KnownKind::String(_) => {
                let address = translator.add_result_address();
                let size = translator.add_string_size(address);
                translator.result_size = Some(size);
                parameters.push(Parameter::ResultAddress(address));
                parameters.push(Parameter::Input(size));
                // Where the string ends, and how many bytes are left there.
                vec![ADDRESS_TYPE, NumberType::U8]
            }
            kind => vec![translator.find_type(kind)?],
        };
        for local in 0..source.parameters {
            if translator.is_string(local) {
                // The characters stay with the caller, also for out.
                let address = translator.find_variable(local)?;
                let size = translator.add_string_size(address);
                translator.string_sizes.insert(local, size);
                parameters.push(Parameter::Input(address));
                parameters.push(Parameter::Input(size));
                continue;
            }
            if translator.is_structure(local)
                && !translator.is_address_parameter(local)
            {
                let item = translator.find_local_item(local);
                parameters.push(Parameter::Bytes(item));
                continue;
            }
            let variable = translator.find_variable(local)?;
            if source.locals[local].word == "out" {
                parameters.push(Parameter::Output(variable));
                continue;
            }
            parameters.push(Parameter::Input(variable));
            // It comes as a value. If something needs its address, it goes to
            // memory first.
            if translator.is_in_memory(local)
                && !translator.is_address_parameter(local)
            {
                let address =
                    Value::Address(translator.find_local_item(local), 0);
                let kind = translator.variables[variable].kind;
                let value = Value::Variable(variable);
                translator.store_value(kind, address, value);
            }
        }
        translator.translate_statements(source.statements)?;
        // Without a return, a void function ends with its last statement.
        if source.is_naked {
            // It has a RET of its own, or something else.
            translator.end_block(End::Nowhere);
        } else if *source.result == KnownKind::Void {
            translator.return_values(vec![]);
        } else if let KnownKind::String(_) = source.result {
            // The caller goes on at the end of the string, so there has to be
            // one, even if a return was forgotten.
            let end = translator.return_empty_string();
            translator.return_values(end);
        } else {
            translator.end_block(End::Return(vec![]));
        }
        Ok(translator.finish_function(results, parameters))
    }

    /// Finish the function when all its steps are written.
    ///
    /// # Arguments
    /// * `results` - The types of its own results.
    /// * `parameters` - What it gets and gives back.
    ///
    /// # Returns
    /// The function, and those that it needs, but that the source does not
    /// have.
    fn finish_function(
        self,
        results: Vec<NumberType>,
        parameters: Vec<Parameter>,
    ) -> (Function, Vec<Function>) {
        let source = self.source;
        let function = Function {
            name: source.name.to_string(),
            location: source.location.clone(),
            is_naked: source.is_naked,
            is_inline: source.is_inline,
            is_interrupt: source.is_interrupt,
            convention: source.convention.clone(),
            results,
            parameters,
            variables: self.variables,
            items: self.items,
            blocks: self.blocks.finish(),
            // They are described when all is translated.
            locals: vec![],
        };
        (function, self.hidden)
    }

    /// Locate a constant without a name in the source.
    ///
    /// # Returns
    /// Where it is, if the current statement needs it.
    fn locate_constant(&self) -> Location {
        Location {
            placement: self.source.constants.clone(),
            source: self.source.location.source,
            place: self.place,
        }
    }

    /// Add the parameter for the size of a buffer.
    ///
    /// # Arguments
    /// * `address` - The variable with the address of the buffer.
    ///
    /// # Returns
    /// The variable, `line.size` for `line`. No name of the source has a point.
    fn add_string_size(&mut self, address: usize) -> usize {
        let name = format!("{}.size", self.variables[address].name);
        self.variables.push(Variable {
            name,
            kind: NumberType::U8,
            is_temporary: false,
        });
        self.variables.len() - 1
    }

    /// Add the parameter for the address of a struct or string as result.
    ///
    /// # Returns
    /// The variable.
    fn add_result_address(&mut self) -> usize {
        let mut name = "result".to_string();
        if self.has_name(&name) {
            // No name of the source has a point.
            name += ".0";
        }
        self.variables.push(Variable {
            name,
            kind: ADDRESS_TYPE,
            is_temporary: false,
        });
        let variable = self.variables.len() - 1;
        self.result_address = Some(variable);
        variable
    }

    /// End the function and give its results back.
    ///
    /// # Arguments
    /// * `values` - Its own results. Those of `out` are added.
    fn return_values(&mut self, mut values: Vec<Value>) {
        for local in 0..self.source.parameters {
            // A string is where the caller wants it already.
            if self.source.locals[local].word != "out" || self.is_string(local)
            {
                continue;
            }
            let Some(variable) = self.locals.get(&local).copied() else {
                continue;
            };
            values.push(if self.is_in_memory(local) {
                let address = Value::Address(self.find_local_item(local), 0);
                let kind = self.variables[variable].kind;
                self.add_calculation(kind, Calculation::Load(address))
            } else {
                Value::Variable(variable)
            });
        }
        self.end_block(End::Return(values));
    }

    /// Translate statements.
    ///
    /// # Arguments
    /// * `statements` - The statements.
    ///
    /// # Errors
    /// Fails at the first gap.
    fn translate_statements(
        &mut self,
        statements: &[CheckedStatement],
    ) -> Result<(), Gap> {
        for statement in statements {
            // Behind a return or break, nothing can jump into the rest.
            if !self.blocks.is_open() {
                break;
            }
            self.begin_statement(statement.place);
            self.translate_statement(&statement.kind)?;
        }
        Ok(())
    }

    /// Begin a statement, or a condition that is calculated on its own.
    ///
    /// # Arguments
    /// * `place` - Where it is.
    ///
    /// # Details
    /// Nobody needs the items without a name any more that came before. This
    /// is also right inside of an `if`, a loop or a `switch`: its condition has
    /// been decided when the statements in it begin.
    fn begin_statement(&mut self, place: Place) {
        self.place = place;
        self.last_temporary_item = None;
    }

    /// Translate a statement.
    ///
    /// # Arguments
    /// * `kind` - What it does.
    ///
    /// # Errors
    /// Fails at a gap.
    fn translate_statement(&mut self, kind: &CheckedKind) -> Result<(), Gap> {
        match kind {
            CheckedKind::Block(statements) => {
                self.translate_statements(statements)
            }
            CheckedKind::Variables(variables) => {
                self.translate_variables(variables)
            }
            CheckedKind::Action(action) => self.translate_action(action),
            CheckedKind::Return(value) => {
                let values = match (value, self.result_address) {
                    (Some(value), Some(result)) => {
                        let target = Value::Variable(result);
                        if let Some(size) = self.result_size {
                            let size = Value::Variable(size);
                            self.translate_returned_string(value, target, size)?
                        } else {
                            let kind = self.source.result;
                            self.translate_whole(value, kind, target)?;
                            vec![]
                        }
                    }
                    (Some(value), None) => vec![self.translate_value(value)?],
                    (None, _) => vec![],
                };
                self.return_values(values);
                Ok(())
            }
            CheckedKind::If(branches, otherwise) => {
                self.translate_branches(branches, otherwise.as_deref())
            }
            CheckedKind::Loop(parts) => self.translate_loop(parts),
            CheckedKind::Switch(value, cases) => {
                self.translate_switch(value, cases)
            }
            CheckedKind::Break => {
                self.leave_target(|target| Some(target.breaks));
                Ok(())
            }
            CheckedKind::Continue => {
                self.leave_target(|target| target.continues);
                Ok(())
            }
            CheckedKind::Goto(value) => {
                self.leave_target(|target| target.find_case(*value));
                Ok(())
            }
            CheckedKind::Assembly(assembly) => {
                let assembly = self.translate_assembly(assembly)?;
                self.add_step_kind(StepKind::Assembly(assembly));
                Ok(())
            }
        }
    }

    /// Translate an `asm` block. Its variables get their places.
    ///
    /// # Arguments
    /// * `assembly` - The block.
    ///
    /// # Returns
    /// The same for the assembler.
    ///
    /// # Errors
    /// Fails at a gap.
    fn translate_assembly(
        &mut self,
        assembly: &CheckedAssembly,
    ) -> Result<Assembly, Gap> {
        let mut parts = Vec::new();
        for part in &assembly.parts {
            parts.push(match part {
                CheckedPart::Text(text) => AssemblyPart::Text(text.clone()),
                CheckedPart::Name(name) => AssemblyPart::Address(name.clone()),
                CheckedPart::Local(local) => {
                    self.translate_assembly_local(*local)?
                }
            });
        }
        // Without a promise of its own, that of the function counts.
        let promise = if assembly.promise.is_given() {
            &assembly.promise
        } else {
            &self.source.convention.promise
        };
        Ok(Assembly {
            promise: promise.clone(),
            parts,
            line: assembly.line,
        })
    }

    /// Translate a local variable in an `asm` block.
    ///
    /// # Arguments
    /// * `local` - Its place among the locals.
    ///
    /// # Returns
    /// Its address if it is static, otherwise where it is in the frame. For a
    /// parameter that comes as an address, this is the place of the address.
    ///
    /// # Errors
    /// Fails at a gap.
    fn translate_assembly_local(
        &mut self,
        local: usize,
    ) -> Result<AssemblyPart, Gap> {
        if let Some(name) = self.memory.find_static(local) {
            return Ok(AssemblyPart::Address(name.to_string()));
        }
        if self.is_in_memory(local) && !self.is_address_parameter(local) {
            return Ok(AssemblyPart::Item(self.find_local_item(local)));
        }
        self.find_variable(local).map(AssemblyPart::Variable)
    }

    /// Translate a declaration. Only a start value needs a step.
    ///
    /// # Arguments
    /// * `variables` - The new variables.
    ///
    /// # Errors
    /// Fails at a gap.
    fn translate_variables(
        &mut self,
        variables: &[NewVariable],
    ) -> Result<(), Gap> {
        for new in variables {
            // These have their value before the program starts.
            if self.memory.statics.contains_key(&new.local) {
                continue;
            }
            if !self.is_in_memory(new.local) {
                let variable = self.find_variable(new.local)?;
                if let Some(value) = &new.value {
                    self.translate_to(value, Some(variable))?;
                }
            } else if let Some(value) = &new.value {
                // For a string, the value is an address, but not the variable.
                let known = self.source.locals[new.local].known.as_ref();
                let kind = known.map_or(&value.known.kind, |k| &k.kind);
                let size = self.checker.get_size(kind);
                let address =
                    Value::Address(self.find_local_item(new.local), 0);
                self.translate_start(value, kind, address, size)?;
            }
        }
        Ok(())
    }

    /// Translate an action, whose own value nobody needs.
    ///
    /// # Arguments
    /// * `action` - An assignment, a step or a call.
    ///
    /// # Errors
    /// Fails at a gap.
    fn translate_action(&mut self, action: &Typed) -> Result<(), Gap> {
        if let TypedKind::Step(operation, changed) = &action.kind {
            // Without a value, x++ needs no copy of the old one.
            self.translate_change(*operation, changed, false)?;
        } else if let TypedKind::Call(..) = action.kind {
            self.translate_call_action(action)?;
        } else {
            self.translate_value(action)?;
        }
        Ok(())
    }

    /// Translate an expression to steps that calculate it.
    ///
    /// # Arguments
    /// * `value` - The expression.
    ///
    /// # Returns
    /// Where its value is then. A variable of the source can still change.
    ///
    /// # Errors
    /// Fails at a gap.
    fn translate_value(&mut self, value: &Typed) -> Result<Value, Gap> {
        self.translate_to(value, None)
    }

    /// Translate an expression, and say where its value shall be.
    ///
    /// # Arguments
    /// * `value` - The expression.
    /// * `target` - The variable that gets the value. It is written last.
    ///   Without one, the value stays where it is, or gets a new variable.
    ///
    /// # Returns
    /// Where its value is then.
    ///
    /// # Errors
    /// Fails at a gap.
    fn translate_to(
        &mut self,
        value: &Typed,
        target: Option<usize>,
    ) -> Result<Value, Gap> {
        let kind = &value.known.kind;
        let step = match &value.kind {
            TypedKind::Constant(number) => {
                let number = self.find_type(kind)?.convert_value(*number);
                return Ok(self.place_value(Value::Constant(number), target));
            }
            TypedKind::Function(name) => {
                let address = Value::Address(self.find_item(name, 0, false), 0);
                return Ok(self.place_value(address, target));
            }
            TypedKind::StringPieces(string) => {
                let address = self.translate_string_pieces(string)?;
                return Ok(self.place_value(address, target));
            }
            TypedKind::StringSize(local) => {
                let size = Value::Variable(self.string_sizes[local]);
                return Ok(self.place_value(size, target));
            }
            TypedKind::Name(_, Some(local)) if !self.is_in_memory(*local) => {
                let variable = self.find_variable(*local)?;
                return Ok(self.place_value(Value::Variable(variable), target));
            }
            TypedKind::Name(..)
            | TypedKind::Element(..)
            | TypedKind::Field(..)
            | TypedKind::Unary(UnaryOperation::Follow, _) => {
                Calculation::Load(self.translate_address(value, false)?)
            }
            TypedKind::Unary(UnaryOperation::Locate, inner) => {
                let address = self.translate_address(inner, true)?;
                return Ok(self.place_value(address, target));
            }
            TypedKind::Assign(operation, changed, new) => {
                let found =
                    self.translate_assignment(*operation, changed, new)?;
                return Ok(self.place_value(found, target));
            }
            TypedKind::Step(operation, changed) => {
                let found = self.translate_change(*operation, changed, true)?;
                return Ok(self.place_value(found, target));
            }
            // An array becomes the address of its first element.
            TypedKind::Convert(inner) if inner.known.kind.is_array() => {
                let address = self.translate_address(inner, true)?;
                return Ok(self.place_value(address, target));
            }
            TypedKind::Convert(inner) => {
                let old = self.find_type(&inner.known.kind)?;
                let new = self.find_type(kind)?;
                let is_condition = *kind == KnownKind::Bool
                    && inner.known.kind != KnownKind::Bool;
                if old == new && !is_condition {
                    // No bit changes, so this is no step.
                    return self.translate_to(inner, target);
                }
                let inner = self.translate_value(inner)?;
                if is_condition {
                    // (bool)x is x != 0.
                    let zero = Value::Constant(0);
                    Calculation::Binary(
                        old,
                        BinaryOperation::NotEqual,
                        inner,
                        zero,
                    )
                } else if let Value::Constant(number) = inner {
                    let number = Value::Constant(new.convert_value(number));
                    return Ok(self.place_value(number, target));
                } else {
                    Calculation::Convert(inner)
                }
            }
            TypedKind::Unary(UnaryOperation::Not, inner) => {
                let old = self.find_type(&inner.known.kind)?;
                let inner = self.translate_value(inner)?;
                let zero = Value::Constant(0);
                Calculation::Binary(old, BinaryOperation::Equal, inner, zero)
            }
            TypedKind::Unary(
                operation @ (UnaryOperation::Negate | UnaryOperation::Invert),
                inner,
            ) => Calculation::Unary(*operation, self.translate_value(inner)?),
            TypedKind::Binary(
                BinaryOperation::LogicalAnd | BinaryOperation::LogicalOr,
                ..,
            ) => return self.translate_logical(value, target),
            TypedKind::Conditional(condition, yes, no) => {
                let kind = self.find_type(kind)?;
                return self.translate_choice(condition, yes, no, kind, target);
            }
            TypedKind::Binary(BinaryOperation::Equal, left, right)
                if left.known.kind == KnownKind::StringAddress =>
            {
                return self.translate_string_comparison(left, right, target);
            }
            TypedKind::Binary(operation, left, right)
                if !operation.is_comparison()
                    && (left.known.is_pointer()
                        || right.known.is_pointer()) =>
            {
                match self.translate_pointer_sum(*operation, left, right)? {
                    Calculation::Copy(found) => {
                        return Ok(self.place_value(found, target));
                    }
                    sum => sum,
                }
            }
            TypedKind::Binary(operation, left, right) => {
                let (shared, first, second) =
                    self.translate_sides(left, right)?;
                Calculation::Binary(shared, *operation, first, second)
            }
            TypedKind::Call(..) => {
                return self.translate_call(value, Wanted::Number(target));
            }
            TypedKind::Fraction(_)
            | TypedKind::IgnoredResult
            | TypedKind::StringConstant(_)
            | TypedKind::Concatenation(_)
            | TypedKind::Copy(_)
            | TypedKind::FormattedValue(..)
            | TypedKind::AlignedString(..)
            | TypedKind::List(_) => return Err(self.build_gap(FRACTIONS)),
        };
        let result = match target {
            Some(target) => target,
            None => {
                let kind = self.find_type(kind)?;
                self.add_temporary(kind)
            }
        };
        self.add_step(result, step);
        Ok(Value::Variable(result))
    }

    /// Translate both sides of an operation.
    ///
    /// # Arguments
    /// * `left` - The first side.
    /// * `right` - The second side. If it changes the first one, that is saved.
    ///
    /// # Returns
    /// The type of both, and where their values are.
    ///
    /// # Errors
    /// Fails at a gap.
    fn translate_sides(
        &mut self,
        left: &Typed,
        right: &Typed,
    ) -> Result<(NumberType, Value, Value), Gap> {
        let kind = self.find_type(&left.known.kind)?;
        let first = self.translate_value(left)?;
        let first = self.save_value(first, right);
        let second = self.translate_value(right)?;
        Ok((kind, first, second))
    }

    /// Translate an assignment.
    ///
    /// # Arguments
    /// * `operation` - The one of `+=` and the like, or nothing for `=`.
    /// * `changed` - What stands in front of the sign.
    /// * `new` - What stands behind it.
    ///
    /// # Returns
    /// The value of the assignment, which is the one that was stored.
    ///
    /// # Errors
    /// Fails at a gap.
    fn translate_assignment(
        &mut self,
        operation: Option<BinaryOperation>,
        changed: &Typed,
        new: &Typed,
    ) -> Result<Value, Gap> {
        if let KnownKind::Structure(_) | KnownKind::String(_) =
            changed.known.kind
        {
            return self.translate_copy(operation, changed, new);
        }
        let destination = self.find_destination(changed, Some(new))?;
        let Some(operation) = operation else {
            return match destination {
                Destination::Variable(target) => {
                    self.translate_to(new, Some(target))
                }
                Destination::Memory(kind, address) => {
                    let new = self.translate_value(new)?;
                    self.store_value(kind, address, new);
                    Ok(new)
                }
            };
        };
        // x += y is x = x + y, and the old x is read before y.
        let old = self.load_old_value(destination);
        let old = self.save_value(old, new);
        let new = self.translate_value(new)?;
        Ok(self.change_value(destination, operation, old, new, changed))
    }

    /// Load the value of something that is changed next.
    ///
    /// # Arguments
    /// * `destination` - Where it is.
    ///
    /// # Returns
    /// The value.
    fn load_old_value(&mut self, destination: Destination) -> Value {
        match destination {
            Destination::Variable(variable) => Value::Variable(variable),
            Destination::Memory(kind, address) => {
                self.add_calculation(kind, Calculation::Load(address))
            }
        }
    }

    /// Change something with an operation.
    ///
    /// # Arguments
    /// * `destination` - Where it is.
    /// * `operation` - The operation.
    /// * `old` - Its value before.
    /// * `new` - The second value. For a pointer, a number of elements.
    /// * `changed` - What is changed, as it stands in the source.
    ///
    /// # Returns
    /// The new value.
    fn change_value(
        &mut self,
        destination: Destination,
        operation: BinaryOperation,
        old: Value,
        new: Value,
        changed: &Typed,
    ) -> Value {
        let kind = self.get_destination_type(destination);
        let calculation = match self.get_step_size(changed) {
            Some(size) => self.build_sum(operation, old, new, size),
            None => Calculation::Binary(kind, operation, old, new),
        };
        match destination {
            Destination::Variable(target) => {
                self.add_step(target, calculation);
                Value::Variable(target)
            }
            Destination::Memory(kind, address) => {
                let result = self.add_calculation(kind, calculation);
                self.store_value(kind, address, result);
                result
            }
        }
    }

    /// Translate `x++` and the like.
    ///
    /// # Arguments
    /// * `operation` - Which of them it is.
    /// * `changed` - What is changed.
    /// * `is_needed` - Whether somebody uses the value.
    ///
    /// # Returns
    /// The new value, or for `x++` and `x--` the old one if it is needed.
    ///
    /// # Errors
    /// Fails at a gap.
    fn translate_change(
        &mut self,
        operation: StepOperation,
        changed: &Typed,
        is_needed: bool,
    ) -> Result<Value, Gap> {
        let (sign, is_old_needed) = match operation {
            StepOperation::IncrementBefore => (BinaryOperation::Add, false),
            StepOperation::IncrementAfter => (BinaryOperation::Add, is_needed),
            StepOperation::DecrementBefore => {
                (BinaryOperation::Subtract, false)
            }
            StepOperation::DecrementAfter => {
                (BinaryOperation::Subtract, is_needed)
            }
        };
        let destination = self.find_destination(changed, None)?;
        let old = self.load_old_value(destination);
        // What comes from memory is a copy already.
        let copy = match destination {
            Destination::Variable(variable) if is_old_needed => {
                self.add_copy(variable)
            }
            _ => old,
        };
        let one = Value::Constant(1);
        let new = self.change_value(destination, sign, old, one, changed);
        Ok(if is_old_needed { copy } else { new })
    }

    /// Bring a value to where it shall be.
    ///
    /// # Arguments
    /// * `value` - The value.
    /// * `target` - The variable that gets it, if there is one.
    ///
    /// # Returns
    /// Where the value is then.
    fn place_value(&mut self, value: Value, target: Option<usize>) -> Value {
        let Some(target) = target else {
            return value;
        };
        if value != Value::Variable(target) {
            self.add_step(target, Calculation::Copy(value));
        }
        Value::Variable(target)
    }

    /// Save a value if the next expression changes it.
    ///
    /// # Arguments
    /// * `value` - The value, which is needed later.
    /// * `next` - What is calculated first.
    ///
    /// # Returns
    /// The value, or a copy of it.
    fn save_value(&mut self, value: Value, next: &Typed) -> Value {
        match value {
            Value::Variable(index)
                if !self.variables[index].is_temporary
                    && self.has_change(next, index) =>
            {
                self.add_copy(index)
            }
            _ => value,
        }
    }

    /// Check whether an expression changes a variable.
    ///
    /// # Arguments
    /// * `value` - The expression.
    /// * `variable` - The variable.
    ///
    /// # Returns
    /// True if a part of it does.
    fn has_change(&self, value: &Typed, variable: usize) -> bool {
        let is_target = |target: &Typed| match target.kind {
            TypedKind::Name(_, Some(local)) => {
                self.locals.get(&local) == Some(&variable)
            }
            _ => false,
        };
        let is_changed = match &value.kind {
            TypedKind::Assign(_, target, _) | TypedKind::Step(_, target) => {
                is_target(target)
            }
            TypedKind::Call(name, arguments, _) => {
                let parameters = self.checker.list_parameters(name).iter();
                let mut pairs = parameters.zip(arguments);
                pairs.any(|(parameter, argument)| {
                    parameter.direction == Direction::Out && is_target(argument)
                })
            }
            _ => false,
        };
        let mut parts = value.list_parts().into_iter();
        is_changed || parts.any(|part| self.has_change(part, variable))
    }

    /// Find the variable for a local of the source, or add it.
    ///
    /// # Arguments
    /// * `local` - Its place among the locals.
    ///
    /// # Returns
    /// The variable.
    ///
    /// # Errors
    /// Fails if it is no number.
    fn find_variable(&mut self, local: usize) -> Result<usize, Gap> {
        if let Some(variable) = self.locals.get(&local) {
            return Ok(*variable);
        }
        let found = &self.source.locals[local];
        let known = found.known.as_ref().map(|known| &known.kind);
        let kind = if self.is_address_parameter(local) {
            ADDRESS_TYPE
        } else {
            self.find_type(known.unwrap_or(&KnownKind::Void))?
        };
        let name = name_local(self.source.locals, local);
        self.variables.push(Variable {
            name,
            kind,
            is_temporary: false,
        });
        let variable = self.variables.len() - 1;
        self.locals.insert(local, variable);
        Ok(variable)
    }

    /// Find the type that the values of a known type have here.
    ///
    /// # Arguments
    /// * `kind` - The known type.
    ///
    /// # Returns
    /// The type.
    ///
    /// # Errors
    /// Fails if it is no number.
    fn find_type(&self, kind: &KnownKind) -> Result<NumberType, Gap> {
        match kind {
            KnownKind::Bool | KnownKind::Char | KnownKind::U8 => {
                Ok(NumberType::U8)
            }
            KnownKind::I8 => Ok(NumberType::I8),
            KnownKind::U16 => Ok(NumberType::U16),
            KnownKind::I16 => Ok(NumberType::I16),
            KnownKind::Pointer(_)
            | KnownKind::Function(_)
            | KnownKind::StringAddress => Ok(ADDRESS_TYPE),
            KnownKind::String(_) => Err(self.build_gap(WRITTEN_STRINGS)),
            // Structs and arrays are never values, only their addresses.
            KnownKind::Void
            | KnownKind::Array(..)
            | KnownKind::Structure(_)
            | KnownKind::Fraction => Err(self.build_gap(FRACTIONS)),
        }
    }

    /// Add a step that copies a variable to a new one.
    ///
    /// # Arguments
    /// * `variable` - The variable.
    ///
    /// # Returns
    /// The copy.
    fn add_copy(&mut self, variable: usize) -> Value {
        let copy = self.add_temporary(self.variables[variable].kind);
        self.add_step(copy, Calculation::Copy(Value::Variable(variable)));
        Value::Variable(copy)
    }

    /// Add a temporary variable.
    ///
    /// # Arguments
    /// * `kind` - Its type.
    ///
    /// # Returns
    /// The variable.
    fn add_temporary(&mut self, kind: NumberType) -> usize {
        let name = self.name_temporary();
        self.variables.push(Variable {
            name,
            kind,
            is_temporary: true,
        });
        self.variables.len() - 1
    }

    /// Name something that the source does not have.
    ///
    /// # Returns
    /// A name that nothing else has.
    fn name_temporary(&mut self) -> String {
        // The program can have a t1 of its own.
        loop {
            self.temporaries += 1;
            let name = format!("t{}", self.temporaries);
            if !self.has_name(&name) {
                return name;
            }
        }
    }

    /// Check whether the source has a name.
    ///
    /// # Arguments
    /// * `name` - The name.
    ///
    /// # Returns
    /// True if a local or something outside of the function has it.
    fn has_name(&self, name: &str) -> bool {
        let mut locals = self.source.locals.iter();
        locals.any(|local| local.name == name) || self.checker.has_symbol(name)
    }

    /// Add a step to the open block.
    ///
    /// # Arguments
    /// * `target` - The variable that it writes.
    /// * `calculation` - What the variable gets.
    fn add_step(&mut self, target: usize, calculation: Calculation) {
        self.add_step_kind(StepKind::Calculate(target, calculation));
    }

    /// Add a step of any kind to the open block.
    ///
    /// # Arguments
    /// * `kind` - What it does.
    fn add_step_kind(&mut self, kind: StepKind) {
        self.blocks.add_step(Step {
            kind,
            place: self.place,
        });
    }

    /// End the open block, if there is one.
    ///
    /// # Arguments
    /// * `end` - How the function goes on.
    fn end_block(&mut self, end: End) {
        self.blocks.end_block(end, self.place);
    }

    /// Begin a block. If the one before it is still open, it goes on here.
    ///
    /// # Arguments
    /// * `label` - Its label.
    fn begin_block(&mut self, label: usize) {
        self.blocks.begin_block(label, self.place);
    }

    /// Build the gap for something at the current place.
    ///
    /// # Arguments
    /// * `text` - What is missing.
    ///
    /// # Returns
    /// The gap.
    fn build_gap(&self, text: &'static str) -> Gap {
        Gap {
            name: self.source.name.to_string(),
            text,
            place: self.place,
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/test_lowering.rs"]
pub(crate) mod tests;
