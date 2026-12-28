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
//! `BC` helps with addresses in the frame and counts shifts. Keeping variables
//! in registers, and leaving out what is not needed, is the work of the
//! optimizer later.
//!
//! What cannot be translated yet is a gap, as in lowering.

use super::frame::Frame;
use super::instructions::{
    Code, Instruction, Line, Operand, Operation, RegisterName,
};
use crate::intermediate::{
    Calculation, End, Function, NumberType, Parameter, Step, StepKind, Value,
};
use crate::lowering::Gap;
use crate::messages::Place;
use crate::tree::{BinaryOperation, UnaryOperation};
use RegisterName::{A, B, BC, D, DE, E, H, HL, IX, L, SP};

/// A generator writes the instructions of one function.
struct Generator<'a> {
    function: &'a Function,
    frame: Frame,
    /// The code so far.
    lines: Vec<Line>,
    /// How many labels it has that no block has.
    labels: usize,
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
    } else if !parameters.all(|p| matches!(p, Parameter::Input(_))) {
        Some("structs and out parameters of functions")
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
    };
    generator.open_frame();
    let [block] = &function.blocks[..] else {
        return Err(build_gap("jumps", function.blocks[0].place));
    };
    for step in &block.steps {
        generator
            .generate_step(step)
            .map_err(|text| build_gap(text, step.place))?;
    }
    generator
        .generate_end(&block.end, block.place)
        .map_err(|text| build_gap(text, block.place))?;
    Ok(Code {
        name: function.name.clone(),
        lines: generator.lines,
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
        let End::Return(values) = end else {
            return Err("jumps");
        };
        let text = self.function.describe_end(end).join(" ");
        self.lines.push(Line::Note(text, Some(place.line)));
        match (&values[..], self.function.result) {
            ([], _) => {}
            ([value], Some(kind)) if kind.get_size() == 1 => {
                self.load_byte(A, *value);
            }
            ([value], Some(_)) => self.load_word(HL, *value),
            _ => return Err("several results"),
        }
        if !self.frame.is_empty() {
            // All variables are gone at once.
            self.load(SP, IX);
            self.add(Operation::Pop, [IX.into()]);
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
        self.lines.push(Line::Note(text, Some(step.place.line)));
        match &step.kind {
            StepKind::Calculate(target, calculation) => {
                self.generate_calculation(*target, *calculation)?;
            }
            StepKind::Store(kind, address, value) if kind.get_size() == 1 => {
                self.load_byte(A, *value);
                self.load_word(HL, *address);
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
            StepKind::Call(_) => return Err("calls"),
            StepKind::Assembly(..) => return Err("asm"),
        }
        Ok(())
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
            }
            Calculation::Copy(value) => self.load_word(HL, value),
            Calculation::Convert(value) => self.widen_value(value),
            Calculation::Load(address) => {
                self.load_word(HL, address);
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
    /// * `register` - Where it goes, `HL` or `DE`.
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
                let (high, low) = if register == DE { (D, E) } else { (H, L) };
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
    }

    /// Store a result in a variable.
    ///
    /// # Arguments
    /// * `target` - The variable. The result is in `A`, or in `HL` if it has 16
    ///   bits.
    fn store_result(&mut self, target: usize) {
        let place = self.frame.variables[target];
        if self.function.variables[target].kind.get_size() == 1 {
            self.load(Operand::Frame(place), A);
        } else {
            self.load(Operand::Frame(place), L);
            self.load(Operand::Frame(place + 1), H);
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
            NumberType::U16 | NumberType::I16 => self.load_word(HL, value),
            NumberType::U8 => {
                self.load_byte(L, value);
                self.load(H, Operand::Number(0));
            }
            NumberType::I8 => {
                self.load_byte(A, value);
                self.load(L, A);
                self.add(Operation::Add, [A.into(), A.into()]);
                self.add(Operation::SubtractWithCarry, [A.into(), A.into()]);
                self.load(H, A);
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
                self.add(Operation::Negate, []);
            }
            UnaryOperation::Negate => {
                self.load_words(Value::Constant(0), value);
                self.subtract_words();
            }
            UnaryOperation::Invert if is_byte => {
                self.load_byte(A, value);
                self.add(Operation::Complement, []);
            }
            UnaryOperation::Invert => {
                self.load_word(HL, value);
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
            | BinaryOperation::NotEqual => return Err("comparisons"),
            BinaryOperation::LogicalAnd | BinaryOperation::LogicalOr => {
                return Err("this operation");
            }
        };
        if is_byte {
            self.load_byte(A, left);
            self.load_byte(B, right);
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
                    self.load(A, half);
                    self.add(instruction, [other.into()]);
                    self.load(half, A);
                }
            }
        }
        Ok(())
    }

    /// Subtract `DE` from `HL`.
    ///
    /// # Details
    /// There is only an instruction that also subtracts the carry. `OR A`
    /// makes it 0 and changes nothing else.
    fn subtract_words(&mut self) {
        self.add(Operation::Or, [A.into()]);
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
            } else {
                self.load_word(HL, value);
            }
            // With more, nothing but the sign is left either.
            let bits = 8 * kind.get_size();
            let count = NumberType::U16.convert_value(count).min(bits);
            for _ in 0..count {
                self.shift_once(kind, is_left);
            }
            return;
        }
        if is_byte {
            self.load_count(count);
            self.load_byte(A, value);
        } else {
            // In DE, it is not in the way.
            self.load_word(DE, value);
            self.load_count(count);
            self.add(Operation::Exchange, [DE.into(), HL.into()]);
        }
        // DJNZ counts down before it tests. So the loop begins with it, and B
        // has one more.
        let shift = self.name_label("shift");
        let test = self.name_label("test");
        self.add(Operation::Increment, [B.into()]);
        self.add(Operation::JumpNear, [Operand::Label(test.clone())]);
        self.lines.push(Line::Label(shift.clone()));
        self.shift_once(kind, is_left);
        self.lines.push(Line::Label(test));
        self.add(Operation::CountDown, [Operand::Label(shift)]);
    }

    /// Load the number of bits for a shift into `B`.
    ///
    /// # Arguments
    /// * `count` - The number. Of one with 16 bits, everything above 255 is
    ///   255, which leaves nothing of the value either.
    fn load_count(&mut self, count: Value) {
        let is_word = match count {
            Value::Variable(index) => {
                self.function.variables[index].kind.get_size() == 2
            }
            _ => true,
        };
        if !is_word {
            self.load_byte(B, count);
            return;
        }
        let small = self.name_label("small");
        self.load_word(HL, count);
        self.load(A, H);
        self.add(Operation::Or, [A.into()]);
        self.add(
            Operation::JumpNear,
            [Operand::Zero, Operand::Label(small.clone())],
        );
        self.load(L, Operand::Number(0xFF));
        self.lines.push(Line::Label(small));
        self.load(B, L);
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
    /// * `word` - What it is for.
    ///
    /// # Returns
    /// The name, such as `shift_1`.
    fn name_label(&mut self, word: &str) -> String {
        self.labels += 1;
        format!("{word}_{}", self.labels)
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/target/z80/test_generator.rs"]
mod tests;
