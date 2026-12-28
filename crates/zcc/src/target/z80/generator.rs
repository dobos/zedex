//! The generator: simple steps become Z80 instructions.
//!
//! It is simple on purpose. Each step is translated alone: *load the values,
//! calculate, store the result*. Between two steps, nothing is in a register.
//! So no step has to know what the others do. For `count = count + 1`:
//!
//! ```text
//! LD A,(IX-3)      the first value
//! LD B,1           the second value
//! ADD A,B
//! LD (IX-3),A      the result
//! ```
//!
//! | Values with | First | Second | Result |
//! |---|---|---|---|
//! | 8 bits | `A` | `B` | `A` |
//! | 16 bits | `HL` | `DE` | `HL` |
//!
//! For a comparison, both are subtracted, and a jump asks the flags. The last
//! step of a block becomes one or two jumps. For `if a < b go to then, else
//! end`:
//!
//! ```text
//! CP B             A - B, and only the flags keep the result
//! JP C,.then       A was smaller
//! JP .end
//! ```
//!
//! A call puts its arguments where `convention` says. All registers can be
//! different afterwards. That does not matter, because nothing is in them.
//!
//! `BC` helps with addresses in the frame and counts shifts. Keeping variables
//! in registers, and leaving out what is not needed, is the work of the
//! optimizer later.
//!
//! Between the instructions are claims: what a register must hold, and what it
//! has after a calculation. The `verifier` checks them.
//!
//! What cannot be translated yet is a gap, as in lowering.

use super::convention::{assign_registers, get_pair};
use super::frame::Frame;
use super::instructions::{
    Claim, Code, Condition, Content, Instruction, Line, Operand, Operation,
    RegisterName,
};
use crate::intermediate::{
    Calculation, Call, CallArgument, Called, Comparison, End, Function,
    NumberType, Parameter, Step, StepKind, Value,
};
use crate::lowering::Gap;
use crate::messages::Place;
use crate::tree::{BinaryOperation, UnaryOperation};
use RegisterName::{A, B, BC, C, D, DE, E, H, HL, IX, L, SP};

/// What changes the sign of a number with 8 bits.
const SIGN_BIT: i64 = 0x80;

/// A generator writes the instructions of one function.
struct Generator<'a> {
    function: &'a Function,
    frame: Frame,
    /// The code so far.
    lines: Vec<Line>,
    /// How many labels it has that no block has.
    labels: usize,
    /// How many results inside of steps have a number.
    works: usize,
}

/// A test is what a comparison leaves in the flags.
#[derive(Clone, Copy)]
struct Test {
    /// It is met if the comparison is true.
    condition: Condition,
    /// The number of the result, for claims.
    work: usize,
}

/// Generate the instructions of a function.
///
/// # Arguments
/// * `function` - The function in simple steps.
///
/// # Returns
/// Its code.
///
/// # Errors
/// Fails at the first step that cannot be translated yet.
pub fn generate_function(function: &Function) -> Result<Code, Gap> {
    let place = function.blocks.first().map_or(
        Place { line: 1, column: 1 },
        // An empty function has no step, only an end.
        |block| block.steps.first().map_or(block.place, |step| step.place),
    );
    let build_gap = |text, place| Gap {
        name: function.name.clone(),
        text,
        place,
    };
    let mut parameters = function.parameters.iter();
    let text = if function.is_naked {
        Some("asm")
    } else if function.has_convention {
        Some("registers that the source names")
    } else if parameters.any(|p| matches!(p, Parameter::Bytes(_))) {
        Some("structs that are passed as copies")
    } else {
        None
    };
    if let Some(text) = text {
        return Err(build_gap(text, place));
    }
    let frame = Frame::build(function).ok_or_else(|| {
        build_gap("more than 128 bytes of variables and values", place)
    })?;
    let mut generator = Generator {
        function,
        frame,
        lines: vec![],
        labels: 0,
        works: 0,
    };
    generator.open_frame();
    let ends = function.blocks.iter().map(|block| &block.end);
    let targets: Vec<usize> = ends.flat_map(End::list_targets).collect();
    for (index, block) in function.blocks.iter().enumerate() {
        if targets.contains(&index) {
            let label = name_block(&block.name);
            generator.lines.push(Line::Label(label));
        }
        for step in &block.steps {
            generator
                .generate_step(step)
                .map_err(|text| build_gap(text, step.place))?;
        }
        generator
            .generate_end(&block.end, block.place)
            .map_err(|text| build_gap(text, block.place))?;
    }
    Ok(Code {
        name: function.name.clone(),
        lines: generator.lines,
        frame: generator.frame,
    })
}

impl Generator<'_> {
    /// Add an instruction.
    ///
    /// # Arguments
    /// * `operation` - What it does.
    /// * `operands` - With what.
    fn add<const COUNT: usize>(
        &mut self,
        operation: Operation,
        operands: [Operand; COUNT],
    ) {
        self.lines.push(Line::Instruction(Instruction {
            operation,
            operands: operands.into(),
        }));
    }

    /// Add an instruction that loads something.
    ///
    /// # Arguments
    /// * `target` - What changes.
    /// * `source` - What it gets.
    fn load(&mut self, target: impl Into<Operand>, source: impl Into<Operand>) {
        self.add(Operation::Load, [target.into(), source.into()]);
    }

    /// Claim that a register holds something that is needed now.
    ///
    /// # Arguments
    /// * `target` - The register, or a condition for its flag.
    /// * `content` - What it holds.
    fn assert_content(
        &mut self,
        target: impl Into<Operand>,
        content: impl Into<Content>,
    ) {
        let claim = Claim::Needs(target.into(), content.into());
        self.lines.push(Line::Claim(claim));
    }

    /// Claim that a register has got something new.
    ///
    /// # Arguments
    /// * `target` - The register, or a condition for its flag.
    /// * `content` - What it holds.
    fn announce(
        &mut self,
        target: impl Into<Operand>,
        content: impl Into<Content>,
    ) {
        let claim = Claim::Has(target.into(), content.into());
        self.lines.push(Line::Claim(claim));
    }

    /// Claim that a register has got a result inside of a step.
    ///
    /// # Arguments
    /// * `target` - The register, or a condition for its flag.
    ///
    /// # Returns
    /// The number of the result.
    fn announce_work(&mut self, target: impl Into<Operand>) -> usize {
        self.works += 1;
        self.announce(target, Content::Work(self.works));
        self.works
    }

    /// Begin the function: `IX` gets the address of the frame, arguments go
    /// there from their registers, and the rest is reserved.
    ///
    /// # Details
    /// There is no `LD IX,SP`, so 0 is added to `SP`.
    fn open_frame(&mut self) {
        if self.frame.is_empty() {
            return;
        }
        let text = self.frame.describe(self.function);
        self.lines.push(Line::Note(text, None));
        self.add(Operation::Push, [IX.into()]);
        self.load(IX, Operand::Number(0));
        self.add(Operation::Add, [IX.into(), SP.into()]);
        for register in self.frame.pushed.clone() {
            self.add(Operation::Push, [register.into()]);
        }
        if self.frame.reserved > 0 {
            // The arguments are safe already, so HL is free.
            self.load(HL, Operand::Number(-self.frame.reserved));
            self.add(Operation::Add, [HL.into(), SP.into()]);
            self.load(SP, HL);
        }
    }

    /// Generate the end of a block.
    ///
    /// # Arguments
    /// * `end` - The end.
    /// * `place` - Where it is in the source.
    ///
    /// # Errors
    /// Fails with what is missing.
    fn generate_end(
        &mut self,
        end: &End,
        place: Place,
    ) -> Result<(), &'static str> {
        let text = self.function.describe_end(end).join(" ");
        self.lines.push(Line::Note(text, Some(place)));
        match end {
            End::Return(values) => self.return_values(values)?,
            End::Nowhere => self.lines.push(Line::Claim(Claim::Unreachable)),
            End::Jump(target) => self.jump(None, *target),
            End::Branch(comparison, yes, no) => {
                let test = self.test_values(*comparison);
                let condition = Operand::Condition(test.condition);
                self.assert_content(condition, Content::Work(test.work));
                self.jump(Some(test.condition), *yes);
                self.jump(None, *no);
            }
            End::Switch(..) => return Err("switch"),
        }
        Ok(())
    }

    /// Go on with another block.
    ///
    /// # Arguments
    /// * `condition` - When to jump, or nothing for always.
    /// * `target` - The block, by its place on the list of the function.
    fn jump(&mut self, condition: Option<Condition>, target: usize) {
        let label = name_block(&self.function.blocks[target].name);
        let label = Operand::Label(label);
        match condition {
            Some(condition) => self
                .add(Operation::Jump, [Operand::Condition(condition), label]),
            None => self.add(Operation::Jump, [label]),
        }
    }

    /// Go back to the caller.
    ///
    /// # Arguments
    /// * `values` - The results.
    ///
    /// # Errors
    /// Fails with what is missing.
    fn return_values(&mut self, values: &[Value]) -> Result<(), &'static str> {
        let kinds = self.function.list_result_types();
        // In a function that can end without its result, there is none.
        let kinds = &kinds[..values.len()];
        let registers = find_result_registers(kinds)?;
        let results: Vec<_> =
            registers.into_iter().zip(values.iter().copied()).collect();
        self.load_registers(&results);
        if !self.frame.is_empty() {
            // All variables are gone at once.
            self.load(SP, IX);
            self.add(Operation::Pop, [IX.into()]);
        }
        for (register, value) in results {
            self.assert_content(register, value);
        }
        self.add(Operation::Return, []);
        Ok(())
    }

    /// Generate a step.
    ///
    /// # Arguments
    /// * `step` - The step.
    ///
    /// # Errors
    /// Fails with what is missing.
    fn generate_step(&mut self, step: &Step) -> Result<(), &'static str> {
        let text = self.function.describe_step(step);
        self.lines.push(Line::Note(text, Some(step.place)));
        match &step.kind {
            StepKind::Calculate(target, calculation) => {
                self.generate_calculation(*target, *calculation)?;
            }
            StepKind::Store(kind, address, value) if kind.get_size() == 1 => {
                self.load_byte(A, *value);
                self.load_word(HL, *address);
                self.assert_content(A, *value);
                self.assert_content(HL, *address);
                self.load(Operand::Pointed(HL), A);
            }
            StepKind::Store(_, address, value) => {
                self.load_words(*address, *value);
                self.load(Operand::Pointed(HL), E);
                self.add(Operation::Increment, [HL.into()]);
                self.load(Operand::Pointed(HL), D);
            }
            StepKind::Copy(..) | StepKind::Clear(..) => {
                return Err("structs and lists");
            }
            StepKind::Call(call) => self.generate_call(call)?,
            StepKind::Assembly(..) => return Err("asm"),
        }
        Ok(())
    }

    /// Generate a call.
    ///
    /// # Arguments
    /// * `call` - The call.
    ///
    /// # Errors
    /// Fails with what is missing.
    ///
    /// # Details
    /// What does not fit into registers is pushed first, the last one before
    /// all others, so that the first one is on top. The caller also takes it
    /// away again. For `t1 = call f(a, b)` with one of them on the stack:
    ///
    /// ```text
    /// LD L,(IX-4)      b, which is pushed
    /// LD H,(IX-3)
    /// PUSH HL
    /// LD A,(IX-1)      a, in its register
    /// CALL f
    /// POP BC           b is not needed any more
    /// LD (IX-5),A      the result
    /// ```
    fn generate_call(&mut self, call: &Call) -> Result<(), &'static str> {
        let Called::Function(name) = &call.function else {
            return Err("calls of function pointers");
        };
        if call.has_convention {
            return Err("registers that the source names");
        }
        if !call.trailing.is_empty() {
            return Err("[atreturnaddress]");
        }
        let results = find_result_registers(&call.result_types)?;
        let arguments = call.arguments.iter().map(|argument| match argument {
            CallArgument::Value(value) => Ok(*value),
            CallArgument::Bytes(..) => Err("structs that are passed as copies"),
        });
        let arguments = arguments.collect::<Result<Vec<_>, _>>()?;
        let sizes = call.argument_types.iter().map(|kind| kind.get_size());
        let sizes: Vec<_> = sizes.collect();
        let mut loaded = vec![];
        let mut stacked = vec![];
        let places = assign_registers(&sizes);
        for ((value, place), size) in arguments.iter().zip(places).zip(sizes) {
            match place {
                Some(register) => loaded.push((register, *value)),
                None => stacked.push((*value, size)),
            }
        }
        for (value, size) in stacked.iter().rev() {
            if *size == 1 {
                self.load_byte(L, *value);
                self.assert_content(L, *value);
            } else {
                self.load_word(HL, *value);
                self.assert_content(HL, *value);
            }
            self.add(Operation::Push, [HL.into()]);
        }
        self.load_registers(&loaded);
        for (register, value) in &loaded {
            self.assert_content(*register, *value);
        }
        self.add(Operation::Call, [Operand::Address(name.clone(), 0)]);
        // Before anything else, because all registers can have a result.
        let results = results.into_iter().zip(&call.results);
        let results: Vec<_> = results
            .filter_map(|(register, target)| Some((register, (*target)?)))
            .collect();
        for (register, target) in &results {
            self.announce(*register, Value::Variable(*target));
        }
        let is_free = |pair: &RegisterName| {
            results
                .iter()
                .all(|(register, _)| get_pair(*register) != *pair)
        };
        let free = [BC, DE, HL].into_iter().find(is_free);
        for _ in &stacked {
            match free {
                Some(pair) => self.add(Operation::Pop, [pair.into()]),
                None => {
                    self.add(Operation::Increment, [SP.into()]);
                    self.add(Operation::Increment, [SP.into()]);
                }
            }
        }
        for (register, target) in results {
            self.store_register(register, target);
        }
        Ok(())
    }

    /// Load several values into registers.
    ///
    /// # Arguments
    /// * `wanted` - The registers with their values. None has a part in common
    ///   with another.
    ///
    /// # Details
    /// Most values only need their own register. An address in the frame is
    /// calculated with `HL` and `BC`. So these come first and wait on the
    /// stack until all others are loaded.
    fn load_registers(&mut self, wanted: &[(RegisterName, Value)]) {
        let is_byte = |register| get_pair(register) != register;
        let (calculated, simple): (Vec<_>, Vec<_>) =
            wanted.iter().copied().partition(|(register, value)| {
                let Value::Address(index, _) = value else {
                    return false;
                };
                is_byte(*register) || self.frame.items[*index].is_some()
            });
        if let ([(HL, value)], []) = (&calculated[..], &simple[..]) {
            self.load_word(HL, *value);
            return;
        }
        for (register, value) in &calculated {
            self.load_word(HL, *value);
            if *register == A {
                // A is the upper half of AF.
                self.load(H, L);
            }
            self.add(Operation::Push, [HL.into()]);
        }
        for (register, value) in simple {
            if is_byte(register) {
                self.load_byte(register, value);
            } else {
                self.load_word(register, value);
            }
        }
        for (register, _) in calculated.iter().rev() {
            self.add(Operation::Pop, [get_pair(*register).into()]);
        }
    }

    /// Generate a calculation, and store its result.
    ///
    /// # Arguments
    /// * `target` - The variable that gets it.
    /// * `calculation` - What is calculated.
    ///
    /// # Errors
    /// Fails with what is missing.
    fn generate_calculation(
        &mut self,
        target: usize,
        calculation: Calculation,
    ) -> Result<(), &'static str> {
        let is_byte = self.function.variables[target].kind.get_size() == 1;
        match calculation {
            // The lower byte of a value is its value with 8 bits.
            Calculation::Copy(value) | Calculation::Convert(value)
                if is_byte =>
            {
                self.load_byte(A, value);
                self.assert_content(A, value);
            }
            Calculation::Copy(value) => {
                self.load_word(HL, value);
                self.assert_content(HL, value);
            }
            Calculation::Convert(value) => self.widen_value(value),
            Calculation::Load(address) => {
                self.load_word(HL, address);
                self.assert_content(HL, address);
                if is_byte {
                    self.load(A, Operand::Pointed(HL));
                } else {
                    self.load(E, Operand::Pointed(HL));
                    self.add(Operation::Increment, [HL.into()]);
                    self.load(D, Operand::Pointed(HL));
                    self.add(Operation::Exchange, [DE.into(), HL.into()]);
                }
            }
            Calculation::Unary(operation, value) => {
                self.calculate_unary(operation, value, is_byte)?;
            }
            Calculation::Binary(kind, operation, left, right) => {
                self.calculate_binary(kind, operation, left, right)?;
            }
        }
        self.store_result(target);
        Ok(())
    }

    /// Load a value with 8 bits.
    ///
    /// # Arguments
    /// * `register` - Where it goes, a register with 8 bits.
    /// * `value` - The value. Of one with 16 bits, only the lower byte counts.
    fn load_byte(&mut self, register: RegisterName, value: Value) {
        match value {
            Value::Constant(number) => {
                let number = NumberType::U8.convert_value(number);
                self.load(register, Operand::Number(number));
            }
            Value::Variable(index) => {
                let place = self.frame.variables[index];
                self.load(register, Operand::Frame(place));
            }
            Value::Address(..) => {
                self.load_word(HL, value);
                self.load(register, L);
            }
        }
    }

    /// Load a value with 16 bits.
    ///
    /// # Arguments
    /// * `register` - Where it goes, `HL` or `DE`. For anything but an address
    ///   in the frame, also `BC`.
    /// * `value` - The value.
    ///
    /// # Details
    /// The address of something in the frame is calculated, which needs `HL`
    /// and `BC`.
    fn load_word(&mut self, register: RegisterName, value: Value) {
        match value {
            Value::Constant(number) => {
                let number = NumberType::U16.convert_value(number);
                self.load(register, Operand::Number(number));
            }
            Value::Variable(index) => {
                let variable = &self.function.variables[index];
                assert_eq!(variable.kind.get_size(), 2, "{}", variable.name);
                let place = self.frame.variables[index];
                let (high, low) = split_pair(register);
                self.load(low, Operand::Frame(place));
                self.load(high, Operand::Frame(place + 1));
            }
            Value::Address(index, distance) => {
                let Some(place) = self.frame.items[index] else {
                    let name = self.function.items[index].name.clone();
                    self.load(register, Operand::Address(name, distance));
                    return;
                };
                self.add(Operation::Push, [IX.into()]);
                self.add(Operation::Pop, [HL.into()]);
                self.load(BC, Operand::Number(place + distance));
                self.add(Operation::Add, [HL.into(), BC.into()]);
                if register == DE {
                    self.add(Operation::Exchange, [DE.into(), HL.into()]);
                }
            }
        }
    }

    /// Load two values with 16 bits.
    ///
    /// # Arguments
    /// * `first` - Goes to `HL`.
    /// * `second` - Goes to `DE`. It is loaded first, because this can need
    ///   `HL`.
    fn load_words(&mut self, first: Value, second: Value) {
        self.load_word(DE, second);
        self.load_word(HL, first);
        self.assert_content(HL, first);
        self.assert_content(DE, second);
    }

    /// Store a result in a variable.
    ///
    /// # Arguments
    /// * `target` - The variable. The result is in `A`, or in `HL` if it has 16
    ///   bits.
    fn store_result(&mut self, target: usize) {
        let is_byte = self.function.variables[target].kind.get_size() == 1;
        let register = if is_byte { A } else { HL };
        self.announce(register, Value::Variable(target));
        self.store_register(register, target);
    }

    /// Store a register in a variable.
    ///
    /// # Arguments
    /// * `register` - The register, as large as the variable.
    /// * `target` - The variable.
    fn store_register(&mut self, register: RegisterName, target: usize) {
        let place = self.frame.variables[target];
        if get_pair(register) == register {
            let (high, low) = split_pair(register);
            self.load(Operand::Frame(place), low);
            self.load(Operand::Frame(place + 1), high);
        } else {
            self.load(Operand::Frame(place), register);
        }
    }

    /// Load a value into `HL`, with 16 bits instead of its 8.
    ///
    /// # Arguments
    /// * `value` - The value.
    ///
    /// # Details
    /// Without a sign, the upper byte is 0. With one, all its bits are the
    /// sign: `ADD A,A` moves it to the carry, and `SBC A,A` is 0 or -1.
    fn widen_value(&mut self, value: Value) {
        let kind = match value {
            Value::Variable(index) => self.function.variables[index].kind,
            _ => NumberType::U16,
        };
        match kind {
            NumberType::U16 | NumberType::I16 => {
                self.load_word(HL, value);
                self.assert_content(HL, value);
            }
            NumberType::U8 => {
                self.load_byte(L, value);
                self.load(H, Operand::Number(0));
                self.assert_content(L, value);
                self.assert_content(H, Value::Constant(0));
            }
            NumberType::I8 => {
                self.load_byte(A, value);
                self.load(L, A);
                self.add(Operation::Add, [A.into(), A.into()]);
                self.add(Operation::SubtractWithCarry, [A.into(), A.into()]);
                self.load(H, A);
                self.assert_content(L, value);
            }
        }
    }

    /// Calculate `-x` or `~x`.
    ///
    /// # Arguments
    /// * `operation` - The operation.
    /// * `value` - The value.
    /// * `is_byte` - Whether it has 8 bits.
    ///
    /// # Errors
    /// Fails with what is missing.
    fn calculate_unary(
        &mut self,
        operation: UnaryOperation,
        value: Value,
        is_byte: bool,
    ) -> Result<(), &'static str> {
        match operation {
            UnaryOperation::Negate if is_byte => {
                self.load_byte(A, value);
                self.assert_content(A, value);
                self.add(Operation::Negate, []);
            }
            UnaryOperation::Negate => {
                self.load_words(Value::Constant(0), value);
                self.subtract_words();
            }
            UnaryOperation::Invert if is_byte => {
                self.load_byte(A, value);
                self.assert_content(A, value);
                self.add(Operation::Complement, []);
            }
            UnaryOperation::Invert => {
                self.load_word(HL, value);
                self.assert_content(HL, value);
                for half in [L, H] {
                    self.load(A, half);
                    self.add(Operation::Complement, []);
                    self.load(half, A);
                }
            }
            // Lowering has other steps for these.
            UnaryOperation::Not
            | UnaryOperation::Follow
            | UnaryOperation::Locate => return Err("this operation"),
        }
        Ok(())
    }

    /// Calculate an operation with two values.
    ///
    /// # Arguments
    /// * `kind` - The type that it is calculated with.
    /// * `operation` - The operation.
    /// * `left` - The first value.
    /// * `right` - The second value.
    ///
    /// # Errors
    /// Fails with what is missing.
    fn calculate_binary(
        &mut self,
        kind: NumberType,
        operation: BinaryOperation,
        left: Value,
        right: Value,
    ) -> Result<(), &'static str> {
        let is_byte = kind.get_size() == 1;
        let instruction = match operation {
            BinaryOperation::Add => Operation::Add,
            BinaryOperation::Subtract => Operation::Subtract,
            BinaryOperation::And => Operation::And,
            BinaryOperation::Or => Operation::Or,
            BinaryOperation::ExclusiveOr => Operation::ExclusiveOr,
            BinaryOperation::ShiftLeft | BinaryOperation::ShiftRight => {
                let is_left = operation == BinaryOperation::ShiftLeft;
                self.shift_value(kind, is_left, left, right);
                return Ok(());
            }
            BinaryOperation::Multiply
            | BinaryOperation::Divide
            | BinaryOperation::Remainder => return Err("*, / and %"),
            BinaryOperation::Less
            | BinaryOperation::LessOrEqual
            | BinaryOperation::Greater
            | BinaryOperation::GreaterOrEqual
            | BinaryOperation::Equal
            | BinaryOperation::NotEqual => {
                self.calculate_condition(Comparison {
                    kind,
                    operation,
                    left,
                    right,
                });
                return Ok(());
            }
            BinaryOperation::LogicalAnd | BinaryOperation::LogicalOr => {
                return Err("this operation");
            }
        };
        if is_byte {
            self.load_byte(A, left);
            self.load_byte(B, right);
            self.assert_content(A, left);
            self.assert_content(B, right);
            if instruction == Operation::Add {
                self.add(instruction, [A.into(), B.into()]);
            } else {
                self.add(instruction, [B.into()]);
            }
            return Ok(());
        }
        self.load_words(left, right);
        match instruction {
            Operation::Add => {
                self.add(instruction, [HL.into(), DE.into()]);
            }
            Operation::Subtract => self.subtract_words(),
            // There is no AND HL,DE, so one half after the other.
            _ => {
                for (half, other) in [(L, E), (H, D)] {
                    self.assert_content(DE, right);
                    self.load(A, half);
                    self.add(instruction, [other.into()]);
                    self.load(half, A);
                }
            }
        }
        Ok(())
    }

    /// Calculate whether a comparison is true. The result in `A` is 1 or 0.
    ///
    /// # Arguments
    /// * `comparison` - The comparison.
    ///
    /// # Details
    /// `LD` does not change the flags, so `A` can already get the 1 before
    /// they are asked.
    fn calculate_condition(&mut self, comparison: Comparison) {
        let test = self.test_values(comparison);
        let condition = Operand::Condition(test.condition);
        let known = self.name_label("known");
        self.load(A, Operand::Number(1));
        self.assert_content(condition.clone(), Content::Work(test.work));
        self.add(
            Operation::JumpNear,
            [condition, Operand::Label(known.clone())],
        );
        self.load(A, Operand::Number(0));
        self.lines.push(Line::Label(known));
    }

    /// Compare two values, so that the flags know the answer.
    ///
    /// # Arguments
    /// * `comparison` - The comparison.
    ///
    /// # Returns
    /// The condition that is met if it is true, and the number of the result.
    ///
    /// # Details
    /// The flags know whether the first value is smaller, but not whether it
    /// is larger. So `a > b` is `b < a`, and `a <= b` is `b >= a`.
    fn test_values(&mut self, comparison: Comparison) -> Test {
        let Comparison {
            kind,
            operation,
            left,
            right,
        } = comparison;
        let (condition, is_swapped) = match operation {
            BinaryOperation::Equal => (Condition::Zero, false),
            BinaryOperation::NotEqual => (Condition::NotZero, false),
            BinaryOperation::Less => (Condition::Carry, false),
            BinaryOperation::GreaterOrEqual => (Condition::NoCarry, false),
            BinaryOperation::Greater => (Condition::Carry, true),
            BinaryOperation::LessOrEqual => (Condition::NoCarry, true),
            _ => unreachable!("{operation} is no comparison"),
        };
        let (first, second) = match is_swapped {
            true => (right, left),
            false => (left, right),
        };
        // Which one is smaller depends on the sign, but not whether both are
        // the same.
        let has_order =
            !matches!(condition, Condition::Zero | Condition::NotZero);
        let has_sign =
            has_order && matches!(kind, NumberType::I8 | NumberType::I16);
        if kind.get_size() == 2 {
            self.load_words(first, second);
            if has_sign {
                let high = self.shift_range(H);
                let other = self.shift_range(D);
                self.assert_content(H, Content::Work(high));
                self.assert_content(D, Content::Work(other));
                self.assert_content(L, first);
                self.assert_content(E, second);
            }
            self.subtract_words();
        } else if has_sign {
            self.load_byte(B, second);
            self.assert_content(B, second);
            let other = self.shift_range(B);
            self.load_byte(A, first);
            self.assert_content(A, first);
            self.add(Operation::ExclusiveOr, [Operand::Number(SIGN_BIT)]);
            self.assert_content(B, Content::Work(other));
            self.add(Operation::Compare, [B.into()]);
        } else {
            self.load_byte(A, first);
            self.load_byte(B, second);
            self.assert_content(A, first);
            self.assert_content(B, second);
            self.add(Operation::Compare, [B.into()]);
        }
        let work = self.announce_work(Operand::Condition(condition));
        Test { condition, work }
    }

    /// Move a number with a sign to where numbers without one are. `A` changes.
    ///
    /// # Arguments
    /// * `register` - The number, or its upper byte.
    ///
    /// # Returns
    /// The number of the result, for claims.
    ///
    /// # Details
    /// The carry only knows numbers without a sign, where -1 is 255 and so
    /// larger than 0. With the upper bit inverted, -128 to 127 become 0 to
    /// 255, and their order is right.
    fn shift_range(&mut self, register: RegisterName) -> usize {
        self.load(A, register);
        self.add(Operation::ExclusiveOr, [Operand::Number(SIGN_BIT)]);
        self.load(register, A);
        self.announce_work(register)
    }

    /// Subtract `DE` from `HL`.
    ///
    /// # Details
    /// There is only an instruction that also subtracts the carry. `OR A`
    /// makes it 0 and changes nothing else.
    fn subtract_words(&mut self) {
        self.add(Operation::Or, [A.into()]);
        self.assert_content(
            Operand::Condition(Condition::Carry),
            Value::Constant(0),
        );
        self.add(Operation::SubtractWithCarry, [HL.into(), DE.into()]);
    }

    /// Shift a value. The result is in `A` or `HL`.
    ///
    /// # Arguments
    /// * `kind` - The type of the value. With a sign, it stays the same when
    ///   shifting to the right.
    /// * `is_left` - Whether the bits go to the left.
    /// * `value` - The value.
    /// * `count` - How many bits. If it is a constant, the instruction is
    ///   there as often, otherwise in a loop.
    fn shift_value(
        &mut self,
        kind: NumberType,
        is_left: bool,
        value: Value,
        count: Value,
    ) {
        let is_byte = kind.get_size() == 1;
        if let Value::Constant(count) = count {
            if is_byte {
                self.load_byte(A, value);
                self.assert_content(A, value);
            } else {
                self.load_word(HL, value);
                self.assert_content(HL, value);
            }
            // With more, nothing but the sign is left either.
            let bits = 8 * kind.get_size();
            let count = NumberType::U16.convert_value(count).min(bits);
            for _ in 0..count {
                self.shift_once(kind, is_left);
            }
            return;
        }
        let register = if is_byte { A } else { HL };
        let number = if is_byte {
            let number = self.load_count(count);
            self.load_byte(A, value);
            number
        } else {
            // In DE, it is not in the way.
            self.load_word(DE, value);
            let number = self.load_count(count);
            self.add(Operation::Exchange, [DE.into(), HL.into()]);
            number
        };
        self.assert_content(register, value);
        self.assert_content(B, Content::Work(number));
        // What is between two rounds, the same two at each label.
        let shifted = Content::Work(self.announce_work(register));
        // DJNZ counts down before it tests. So the loop begins with it, and B
        // has one more.
        let shift = self.name_label("shift");
        let count = self.name_label("count");
        self.add(Operation::Increment, [B.into()]);
        let rounds = Content::Work(self.announce_work(B));
        self.add(Operation::JumpNear, [Operand::Label(count.clone())]);
        self.lines.push(Line::Label(shift.clone()));
        self.assert_content(register, shifted);
        self.shift_once(kind, is_left);
        self.announce(register, shifted);
        self.lines.push(Line::Label(count));
        self.assert_content(register, shifted);
        self.assert_content(B, rounds);
        self.add(Operation::CountDown, [Operand::Label(shift)]);
    }

    /// Load the number of bits for a shift into `B`.
    ///
    /// # Arguments
    /// * `count` - The number. Of one with 16 bits, everything above 255 is
    ///   255, which leaves nothing of the value either.
    ///
    /// # Returns
    /// The number of what is in `B` now, for claims.
    fn load_count(&mut self, count: Value) -> usize {
        let is_word = match count {
            Value::Variable(index) => {
                self.function.variables[index].kind.get_size() == 2
            }
            _ => true,
        };
        if !is_word {
            self.load_byte(B, count);
            self.assert_content(B, count);
            return self.announce_work(B);
        }
        let small = self.name_label("small");
        self.load_word(HL, count);
        self.assert_content(HL, count);
        self.load(A, H);
        self.add(Operation::Or, [A.into()]);
        self.add(
            Operation::JumpNear,
            [
                Operand::Condition(Condition::Zero),
                Operand::Label(small.clone()),
            ],
        );
        self.load(L, Operand::Number(0xFF));
        self.lines.push(Line::Label(small));
        self.load(B, L);
        self.announce_work(B)
    }

    /// Shift `A` or `HL` by one bit.
    ///
    /// # Arguments
    /// * `kind` - The type of the value.
    /// * `is_left` - Whether the bits go to the left. That is the same as
    ///   adding the value to itself.
    fn shift_once(&mut self, kind: NumberType, is_left: bool) {
        let register = if kind.get_size() == 1 { A } else { HL };
        if is_left {
            self.add(Operation::Add, [register.into(), register.into()]);
            return;
        }
        let shift = match kind {
            NumberType::U8 | NumberType::U16 => Operation::ShiftRight,
            NumberType::I8 | NumberType::I16 => Operation::ShiftRightSigned,
        };
        if register == A {
            self.add(shift, [A.into()]);
        } else {
            // The lowest bit of H goes to L through the carry.
            self.add(shift, [H.into()]);
            self.add(Operation::RotateRight, [L.into()]);
        }
    }

    /// Name a label inside of a step.
    ///
    /// # Arguments
    /// * `word` - What it is for. No block has a name with this word.
    ///
    /// # Returns
    /// The name, such as `shift_1`.
    fn name_label(&mut self, word: &str) -> String {
        self.labels += 1;
        format!("{word}_{}", self.labels)
    }
}

/// Find the registers for results.
///
/// # Arguments
/// * `kinds` - The type of each result.
///
/// # Returns
/// The registers.
///
/// # Errors
/// Fails if there are not enough.
fn find_result_registers(
    kinds: &[NumberType],
) -> Result<Vec<RegisterName>, &'static str> {
    let sizes: Vec<_> = kinds.iter().map(|kind| kind.get_size()).collect();
    let registers = assign_registers(&sizes).into_iter();
    let registers = registers.collect::<Option<Vec<_>>>();
    registers.ok_or("more results than registers")
}

/// Split a register with 16 bits.
///
/// # Arguments
/// * `register` - `HL`, `DE` or `BC`.
///
/// # Returns
/// The upper and the lower half.
fn split_pair(register: RegisterName) -> (RegisterName, RegisterName) {
    match register {
        HL => (H, L),
        DE => (D, E),
        BC => (B, C),
        _ => unreachable!("{register:?} has no halves here"),
    }
}

/// Name the label of a block.
///
/// # Arguments
/// * `name` - The name of the block, such as `end.2`.
///
/// # Returns
/// The same with characters that a label can have, `end_2`.
fn name_block(name: &str) -> String {
    name.replace(['.', ' '], "_")
}

#[cfg(test)]
#[path = "../../../tests/unit/target/z80/test_generator.rs"]
mod tests;
