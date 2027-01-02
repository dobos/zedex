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
//! The code for `switch` and for copying structs is in files of their own.
//!
//! A call puts its arguments where `convention` says. All registers can be
//! different afterwards. That does not matter, because nothing is in them.
//!
//! A call through a pointer needs one register more, for the address of the
//! function. The Z80 has no `CALL (HL)`, so it calls a *jump* at the end of the
//! code, which goes on to this address. For `operation(1)`:
//!
//! ```text
//! LD A,1           the argument
//! LD L,(IX-2)      the address
//! LD H,(IX-1)
//! CALL .jump_HL    puts the place to come back to on the stack
//! ...
//! .jump_HL:
//! JP (HL)          the function goes back behind the CALL
//! ```
//!
//! `BC` helps with addresses in the frame and counts shifts. Keeping variables
//! in registers, and leaving out what is not needed, is the work of the
//! optimizer later.
//!
//! Between the instructions are claims: what a register must hold, and what it
//! has after a calculation. The `verifier` checks them.
//!
//! What cannot be translated yet is a gap, as in lowering.

use std::collections::BTreeSet;

use zasm::target::z80::effects::{self, SECOND};

use super::FORCED_INTERRUPT_ADDRESS;
use super::assembly::read_assembly;
use super::convention::{Slot, assign_slots, get_pair, get_parts};
use super::copies::compute_padded_size;
use super::frame::Frame;
use super::instructions::{
    Claim, Code, Condition, Content, Instruction, Line, Operand, Operation,
    Piece, RegisterName,
};
use super::interrupts::find_assembly_changes;
use crate::intermediate::{
    ADDRESS_TYPE, Assembly, AssemblyPart, Block, Calculation, Call,
    CallArgument, Called, Comparison, Convention, End, Function, NumberType,
    Route, Step, StepKind, Value,
};
use crate::lowering::Gap;
use crate::messages::Place;
use crate::tree::{BinaryOperation, UnaryOperation};
use RegisterName::{A, B, BC, C, D, DE, E, H, HL, IX, IY, L, SP};

/// What changes the sign of a number with 8 bits.
const SIGN_BIT: i64 = 0x80;

/// The first byte of `LD HL,nn` and of `JP nn`, for callbacks.
const LOAD_CODE: i64 = 0x21;
const JUMP_CODE: i64 = 0xC3;

/// What can have the address for a call through a pointer, the fastest first.
/// `IX` has to be saved, because it has the address of the frame. `IY` is not
/// possible: the interrupt routine of a ROM can rely on it.
const JUMPING: [RegisterName; 4] = [HL, DE, BC, IX];

/// A generator writes the instructions of one function.
pub(super) struct Generator<'a> {
    pub(super) function: &'a Function,
    frame: Frame,
    /// The code so far.
    pub(super) lines: Vec<Line>,
    /// The labels in `asm` blocks.
    assembly_labels: BTreeSet<String>,
    /// How many labels it has that no block has.
    labels: usize,
    /// How many results inside of steps have a number.
    works: usize,
    /// The registers that need a jump at the end of the code.
    jumps: Vec<RegisterName>,
}

/// A test is what a comparison leaves in the flags.
#[derive(Clone, Copy)]
struct Test {
    /// It is met if the comparison is true.
    condition: Condition,
    /// The number of the result, for claims.
    work: usize,
}

/// A loading is what the registers of one set get together. `IX` and `IY` are
/// not in it.
#[derive(Default)]
struct Loading {
    /// Addresses that are calculated, which needs `HL` and `BC`.
    calculated: Vec<(RegisterName, Value)>,
    /// Flags, each with its `bool`.
    flags: Vec<(Condition, Value)>,
    /// Values that only need their own register.
    simple: Vec<(RegisterName, Value)>,
}

impl Loading {
    /// Check whether `EXX` concerns it.
    ///
    /// # Returns
    /// True for everything but `A` and the flags.
    fn has_pair(&self) -> bool {
        let mut values = self.calculated.iter().chain(&self.simple);
        values.any(|(register, _)| *register != A)
    }

    /// Check whether `EX AF,AF'` concerns it.
    ///
    /// # Returns
    /// True if `A` or a flag gets something.
    fn has_accumulator(&self) -> bool {
        let mut values = self.calculated.iter().chain(&self.simple);
        !self.flags.is_empty() || values.any(|(register, _)| *register == A)
    }

    /// Verify that the values do not get in the way of each other.
    ///
    /// # Errors
    /// Fails with what is missing.
    fn verify(&self) -> Result<(), &'static str> {
        let values = &self.calculated;
        let has_pair_twice = values.iter().enumerate().any(|(index, a)| {
            let mut others = values[..index].iter();
            others.any(|b| get_pair(a.0) == get_pair(b.0))
        });
        let has_byte = values.iter().any(|(register, _)| *register == A);
        if has_pair_twice || (has_byte && !self.flags.is_empty()) {
            return Err("two values that need the same register");
        }
        if self.flags.len() > 1 {
            return Err("arguments in several flags");
        }
        Ok(())
    }
}

/// Check whether an operator has to be a call of a function.
///
/// # Arguments
/// * `operation` - The operator.
/// * `left` - The first value.
/// * `right` - The second value.
///
/// # Returns
/// True if the Z80 cannot do it with a few instructions. It has none for `*`,
/// `/` and `%`, but a product with a constant consists of additions.
pub fn is_function_needed(
    operation: BinaryOperation,
    left: Value,
    right: Value,
) -> bool {
    let is_constant = |value| matches!(value, Value::Constant(_));
    match operation {
        BinaryOperation::Multiply => !is_constant(left) && !is_constant(right),
        BinaryOperation::Divide | BinaryOperation::Remainder => true,
        _ => false,
    }
}

/// Generate the instructions of a function.
///
/// # Arguments
/// * `function` - The function in simple steps.
///
/// # Returns
/// Its code. That of an interrupt function saves no registers yet, see
/// `interrupts`.
///
/// # Errors
/// Fails at the first step that cannot be translated yet.
pub(super) fn generate_code(function: &Function) -> Result<Code, Gap> {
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
    if function.is_naked {
        return generate_naked(function);
    }
    let frame = Frame::build(function).ok_or_else(|| {
        build_gap("more than 128 bytes of variables and values", place)
    })?;
    let mut generator = Generator {
        function,
        frame,
        lines: vec![],
        assembly_labels: list_assembly_labels(function),
        labels: 0,
        works: 0,
        jumps: vec![],
    };
    generator.open_frame();
    let ends = function.blocks.iter().map(|block| &block.end);
    let targets: Vec<usize> = ends.flat_map(End::list_targets).collect();
    for (index, block) in function.blocks.iter().enumerate() {
        if targets.contains(&index) {
            let label = generator.name_block(block);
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
    if function.is_interrupt {
        generator.end_interrupt();
    }
    generator.add_jumps();
    Ok(Code {
        name: function.name.clone(),
        lines: generator.lines,
        frame: generator.frame,
        saved: 0,
    })
}

/// Generate a function that has only `asm` blocks. Nothing is added to them,
/// so there is no frame.
///
/// # Arguments
/// * `function` - The function.
///
/// # Returns
/// Its code.
///
/// # Errors
/// Fails if there is anything else, which the checker reports already.
fn generate_naked(function: &Function) -> Result<Code, Gap> {
    let mut lines = vec![];
    for step in function.blocks.iter().flat_map(|block| &block.steps) {
        let StepKind::Assembly(assembly) = &step.kind else {
            return Err(Gap {
                name: function.name.clone(),
                text: "a naked function with other statements",
                place: step.place,
            });
        };
        // The checker allows no variables here.
        lines.extend(split_assembly(assembly, |_| None));
    }
    Ok(Code {
        name: function.name.clone(),
        lines,
        frame: Frame::default(),
        saved: 0,
    })
}

/// Split the text of an `asm` block into lines.
///
/// # Arguments
/// * `assembly` - The block.
/// * `find_distance` - Says how far something is from the start of the frame.
///
/// # Returns
/// The lines without those that are empty. What has no distance is left out.
fn split_assembly(
    assembly: &Assembly,
    find_distance: impl Fn(&AssemblyPart) -> Option<i64>,
) -> Vec<Line> {
    let mut lines = vec![vec![]];
    for part in &assembly.parts {
        let text = match part {
            AssemblyPart::Text(text) => text.clone(),
            AssemblyPart::Address(name) => {
                let line = lines.last_mut().expect("the first line");
                line.push(Piece::Address(name.clone()));
                continue;
            }
            AssemblyPart::Variable(_) | AssemblyPart::Item(_) => {
                let distance = find_distance(part);
                distance.map_or(String::new(), |found| format!("{found:+}"))
            }
        };
        for (index, text) in text.split('\n').enumerate() {
            if index > 0 {
                lines.push(vec![]);
            }
            let line = lines.last_mut().expect("the first line");
            match line.last_mut() {
                Some(Piece::Text(before)) => before.push_str(text),
                _ => line.push(Piece::Text(text.to_string())),
            }
        }
    }
    let lines = lines.into_iter().enumerate();
    let lines = lines.filter_map(|(index, mut line)| {
        if let Some(Piece::Text(text)) = line.last_mut() {
            text.truncate(text.trim_end().len());
        }
        let is_empty = |piece: &Piece| *piece == Piece::Text(String::new());
        let has_text = !line.iter().all(is_empty);
        has_text.then(|| Line::Assembly(line, assembly.line + index))
    });
    lines.collect()
}

impl Generator<'_> {
    /// Add an instruction.
    ///
    /// # Arguments
    /// * `operation` - What it does.
    /// * `operands` - With what.
    pub(super) fn add<const COUNT: usize>(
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
    pub(super) fn load(
        &mut self,
        target: impl Into<Operand>,
        source: impl Into<Operand>,
    ) {
        self.add(Operation::Load, [target.into(), source.into()]);
    }

    /// Claim that a register holds something that is needed now.
    ///
    /// # Arguments
    /// * `target` - The register, or a condition for its flag.
    /// * `content` - What it holds.
    pub(super) fn assert_content(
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
    pub(super) fn announce_work(
        &mut self,
        target: impl Into<Operand>,
    ) -> usize {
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
            End::Return(_) if self.function.is_interrupt => {
                let label = Operand::Label(self.name_exit());
                self.add(Operation::Jump, [label]);
            }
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
            End::Switch(value, cases, others) => {
                self.select_block(*value, cases, *others);
            }
        }
        Ok(())
    }

    /// Go on with another block.
    ///
    /// # Arguments
    /// * `condition` - When to jump, or nothing for always.
    /// * `target` - The block, by its place on the list of the function.
    pub(super) fn jump(&mut self, condition: Option<Condition>, target: usize) {
        let label = self.name_block(&self.function.blocks[target]);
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
        let routes = &self.function.convention.results[..values.len()];
        let slots = find_result_slots(kinds, routes)?;
        let results: Vec<_> =
            slots.into_iter().zip(values.iter().copied()).collect();
        self.load_slots(&results)?;
        self.close_frame();
        for (slot, value) in results {
            if let Slot::Register(register) = slot {
                self.assert_content(register, value);
            }
        }
        self.add(Operation::Return, []);
        Ok(())
    }

    /// Remove the frame. All variables are gone at once.
    fn close_frame(&mut self) {
        if !self.frame.is_empty() {
            self.load(SP, IX);
            self.add(Operation::Pop, [IX.into()]);
        }
    }

    /// Add the end of an interrupt function.
    ///
    /// # Details
    /// It needs many bytes, because registers are restored here. So there is
    /// only one, and each `return` jumps to it. If the last thing is such a
    /// jump, it is left out. A function that never comes back has no end.
    fn end_interrupt(&mut self) {
        let exit = Operand::Label(self.name_exit());
        let is_exit = |line: &Line| {
            matches!(line, Line::Instruction(instruction)
                if instruction.operands.first() == Some(&exit))
        };
        if !self.lines.iter().any(is_exit) {
            return;
        }
        if self.lines.last().is_some_and(is_exit) {
            self.lines.pop();
        }
        if self.lines.iter().any(is_exit) {
            self.lines.push(Line::Label(self.name_exit()));
        }
        self.close_frame();
        let address = self.function.location.get_address();
        if address == Some(FORCED_INTERRUPT_ADDRESS) {
            self.add(Operation::ReturnFromForcedInterrupt, []);
        } else {
            self.add(Operation::EnableInterrupts, []);
            self.add(Operation::ReturnFromInterrupt, []);
        }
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
            StepKind::Copy(size, target, source) => {
                self.copy_bytes(*size, *target, *source);
            }
            StepKind::CopyString(size, left, target, source) => {
                self.copy_string(*size, *left, *target, *source);
            }
            StepKind::Clear(size, address) => {
                self.reset_bytes(*size, *address);
            }
            StepKind::Callback(name, address, value) => {
                self.write_callback(name, *address, *value);
            }
            // `operators` has made calls of them.
            StepKind::String(operation, ..) => return Err(operation.get_name()),
            StepKind::Call(call) => self.generate_call(call)?,
            StepKind::Assembly(assembly) => self.add_assembly(assembly),
        }
        Ok(())
    }

    /// Add an `asm` block.
    ///
    /// # Arguments
    /// * `assembly` - The block.
    ///
    /// # Details
    /// Nothing is in a register here, so nothing has to be saved. The claims
    /// say that the variables are where the block looks for them, and that
    /// they have new values behind it. For `asm { INC (IX+count) }`:
    ///
    /// ```text
    ///   needs (IX-1) = count
    /// INC (IX-1)
    ///   (IX-1) has count now
    /// ```
    fn add_assembly(&mut self, assembly: &Assembly) {
        let variables = assembly.list_variables().into_iter();
        let places = variables.map(|variable| {
            let distance = self.frame.variables[variable];
            (Operand::Frame(distance), Value::Variable(variable))
        });
        let places: Vec<_> = places.collect();
        for (operand, value) in &places {
            self.assert_content(operand.clone(), *value);
        }
        let lines = split_assembly(assembly, |part| match part {
            AssemblyPart::Variable(variable) => {
                Some(self.frame.variables[*variable])
            }
            AssemblyPart::Item(item) => self.frame.items[*item],
            AssemblyPart::Text(_) | AssemblyPart::Address(_) => None,
        });
        let changes = find_assembly_changes(&assembly.promise, &lines);
        self.lines.push(Line::Claim(Claim::Assembles(changes)));
        self.lines.extend(lines);
        for (operand, value) in places {
            self.announce(operand, value);
        }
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
    /// away again. A struct that is passed by value is always there, see
    /// `copies`. `IX` and `IY` are saved if an argument or a result is in
    /// them. For `t1 = call f(a, b, c)` with `b` on the stack and `c` in `IX`:
    ///
    /// ```text
    /// PUSH IX
    /// LD L,(IX-4)      b, which is pushed
    /// LD H,(IX-3)
    /// PUSH HL
    /// LD A,(IX-1)      a, in its register
    /// ...              c, in IX
    /// CALL f
    /// POP BC           b is not needed any more
    /// POP IX           from here, the frame can be used again
    /// LD (IX-5),A      the result
    /// ```
    ///
    /// For a `naked inline` function, its assembly stands where the `CALL`
    /// would be. Everything else is the same.
    fn generate_call(&mut self, call: &Call) -> Result<(), &'static str> {
        if !call.trailing.is_empty() {
            return Err("[atreturnaddress]");
        }
        let convention = &call.convention;
        let results =
            find_result_slots(&call.result_types, &convention.results)?;
        let mut arguments = call.arguments.clone();
        let routes = arguments.iter().zip(&convention.arguments);
        let routes = routes.map(|(argument, route)| match argument {
            CallArgument::Value(_) => *route,
            CallArgument::Bytes(..) => Route::Stack,
        });
        let routes: Vec<_> = routes.collect();
        let sizes = call.argument_types.iter().map(|kind| kind.get_size());
        let mut sizes: Vec<_> = sizes.collect();
        let mut slots = assign_slots(&sizes, &routes)?;
        let call_line = |target| {
            Line::Instruction(Instruction {
                operation: Operation::Call,
                operands: vec![target],
            })
        };
        let line = match &call.function {
            Called::Inserted(name) => Line::Insertion(name.clone()),
            Called::Function(name) => {
                call_line(Operand::Address(name.clone(), 0))
            }
            Called::Pointer(address) => {
                // It travels like one more argument.
                let register = find_jump_register(&slots)?;
                arguments.push(CallArgument::Value(*address));
                sizes.push(ADDRESS_TYPE.get_size());
                slots.push(Slot::Register(register));
                if !self.jumps.contains(&register) {
                    self.jumps.push(register);
                }
                call_line(Operand::Label(self.name_jump(register)))
            }
        };
        let changes = find_changes(convention, &results);
        let is_used = |register| {
            let mut used = slots.iter().chain(&results);
            used.any(|slot| *slot == Slot::Register(register))
        };
        let is_result = |register: RegisterName| {
            results.contains(&Slot::Register(register))
        };
        let mut saved: Vec<_> =
            [IX, IY].into_iter().filter(|name| is_used(*name)).collect();
        // One with a result is needed longest, so it is saved first.
        saved.sort_by_key(|register| !is_result(*register));
        if saved.iter().all(|name| is_result(*name)) && saved.len() == 2 {
            return Err("results in IX and IY together");
        }

        for register in &saved {
            self.add(Operation::Push, [(*register).into()]);
        }
        let mut loaded = vec![];
        let mut stacked = vec![];
        for ((argument, slot), size) in arguments.iter().zip(slots).zip(sizes) {
            match argument {
                CallArgument::Value(value) if slot != Slot::Stack => {
                    loaded.push((slot, *value));
                }
                _ => stacked.push((*argument, size)),
            }
        }
        let mut size = 0;
        for (argument, value_size) in stacked.iter().rev() {
            size += self.push_argument(*argument, *value_size);
        }
        self.load_slots(&loaded)?;
        self.lines.push(Line::Claim(Claim::Calls(size, changes)));
        self.lines.push(line);
        let results = results.into_iter().zip(&call.results);
        let results: Vec<_> = results
            .filter_map(|(slot, target)| Some((slot, (*target)?)))
            .collect();
        self.store_results(&results, size / 2, &saved);
        Ok(())
    }

    /// Write the code of a callback into memory: `LD HL,value` and `JP
    /// function`.
    ///
    /// # Arguments
    /// * `name` - The function where it goes on.
    /// * `address` - Where the code will be.
    /// * `value` - What the function gets first.
    fn write_callback(&mut self, name: &str, address: Value, value: Value) {
        self.load_words(address, value);
        let target = Operand::Address(name.to_string(), 0);
        for (code, word, text) in [
            (
                LOAD_CODE,
                None,
                "writes LD HL,nn with the value".to_string(),
            ),
            (JUMP_CODE, Some(target), format!("writes JP {name}")),
        ] {
            self.lines.push(Line::Note(text, None));
            self.load(Operand::Pointed(HL), Operand::Number(code));
            if let Some(word) = word {
                self.load(DE, word);
            }
            for byte in [E, D] {
                self.add(Operation::Increment, [HL.into()]);
                self.load(Operand::Pointed(HL), byte);
            }
            if code == LOAD_CODE {
                self.add(Operation::Increment, [HL.into()]);
            }
        }
    }

    /// Put an argument on the stack.
    ///
    /// # Arguments
    /// * `argument` - The argument.
    /// * `size` - How many bytes it has if it is a value.
    ///
    /// # Returns
    /// How many bytes it needs there.
    fn push_argument(&mut self, argument: CallArgument, size: i64) -> i64 {
        match argument {
            CallArgument::Bytes(size, address) => {
                self.push_bytes(size, address);
                return compute_padded_size(size);
            }
            CallArgument::Value(value) if size == 1 => {
                self.load_byte(L, value);
                self.assert_content(L, value);
            }
            CallArgument::Value(value) => {
                self.load_word(HL, value);
                self.assert_content(HL, value);
            }
        }
        self.add(Operation::Push, [HL.into()]);
        2
    }

    /// Add the jumps for calls through pointers. Nothing else changes, so the
    /// function that is called finds all as its caller left it.
    fn add_jumps(&mut self) {
        for register in std::mem::take(&mut self.jumps) {
            let label = self.name_jump(register);
            self.lines.push(Line::Label(label));
            if matches!(register, HL | IX) {
                self.add(Operation::Jump, [Operand::Pointed(register)]);
            } else {
                // RET takes the address as if it came from a CALL.
                self.add(Operation::Push, [register.into()]);
                self.add(Operation::Return, []);
            }
        }
    }

    /// Store the results of a call, and take away what it had on the stack.
    ///
    /// # Arguments
    /// * `results` - The slots with their variables.
    /// * `stacked` - How many words of arguments are on the stack.
    /// * `saved` - The registers that are below them. Only the first one can
    ///   have a result.
    ///
    /// # Details
    /// Every register and flag can have a result. So first come only
    /// instructions that change nothing else. If `IX` has a result, it changes
    /// places with the saved one, and the result comes from the stack later.
    ///
    /// Those of the second set are last. `EXX` comes twice, so that the program
    /// gets its own second set back: BASIC needs `HL'`.
    fn store_results(
        &mut self,
        results: &[(Slot, usize)],
        stacked: i64,
        saved: &[RegisterName],
    ) {
        let mut registers = vec![];
        let mut flags = vec![];
        let mut second_registers = vec![];
        let mut second_flags = vec![];
        for (slot, target) in results {
            match slot {
                Slot::SecondRegister(register) => {
                    let second = Operand::build_second(*register);
                    self.announce(second, Value::Variable(*target));
                    second_registers.push((*register, *target));
                }
                Slot::SecondFlag(condition) => {
                    let condition = *condition;
                    let flag = Operand::Condition(condition);
                    let second = Operand::build_second(flag);
                    let work = self.announce_work(second);
                    second_flags.push((Test { condition, work }, *target));
                }
                Slot::Register(register) => {
                    self.announce(*register, Value::Variable(*target));
                    registers.push((*register, *target));
                }
                Slot::Flag(condition) => {
                    let work =
                        self.announce_work(Operand::Condition(*condition));
                    let condition = *condition;
                    flags.push((Test { condition, work }, *target));
                }
                Slot::Stack => unreachable!("no result is on the stack"),
            }
        }
        let is_free = |pair: &RegisterName| {
            registers
                .iter()
                .all(|(register, _)| get_pair(*register) != *pair)
        };
        let free = [BC, DE, HL].into_iter().filter(is_free);
        let free: Vec<_> = free.collect();
        self.remove_words(stacked, &free, !flags.is_empty());
        let mut waiting = None;
        for register in saved.iter().rev() {
            let mut found = registers.iter();
            let found = found.find(|(name, _)| name == register);
            if let Some((_, target)) = found {
                let top = Operand::Pointed(SP);
                self.add(Operation::Exchange, [top, (*register).into()]);
                waiting = Some(*target);
            } else {
                self.add(Operation::Pop, [(*register).into()]);
            }
        }
        for (register, target) in registers {
            if ![IX, IY].contains(&register) {
                self.store_register(register, target);
            }
        }
        if let Some(target) = waiting {
            self.add(Operation::Pop, [HL.into()]);
            self.store_register(HL, target);
        }
        for (test, target) in flags {
            self.answer_test(test);
            self.store_result(target);
        }
        let (bytes, others): (Vec<_>, Vec<_>) = second_registers
            .into_iter()
            .partition(|(register, _)| *register == A);
        if !others.is_empty() {
            self.add(Operation::ExchangeSets, []);
            for (register, target) in others {
                self.store_register(register, target);
            }
            self.add(Operation::ExchangeSets, []);
        }
        if !bytes.is_empty() || !second_flags.is_empty() {
            self.exchange_accumulators();
        }
        for (register, target) in bytes {
            self.store_register(register, target);
        }
        for (test, target) in second_flags {
            self.answer_test(test);
            self.store_result(target);
        }
    }

    /// Exchange `A` and the flags with those of the second set.
    fn exchange_accumulators(&mut self) {
        let second = Operand::build_second(RegisterName::AF);
        self.add(Operation::Exchange, [RegisterName::AF.into(), second]);
    }

    /// Load several values into their slots.
    ///
    /// # Arguments
    /// * `wanted` - The slots with their values. None has a part in common
    ///   with another, and none is the stack.
    ///
    /// # Errors
    /// Fails with what is missing.
    ///
    /// # Details
    /// Most values only need their own register, and change no flag. All others
    /// come before them:
    ///
    /// 1. An address in the frame is calculated with `HL` and `BC`. These wait
    ///    on the stack until all of them are there.
    /// 2. The second set, with the steps 3 and 4. `EXX` comes before and behind
    ///    it, so only registers with a value change. BASIC needs `HL'`.
    /// 3. A flag needs `A`.
    /// 4. `LD` for the simple ones.
    /// 5. `IX` and `IY` at the end, because then the frame is out of reach.
    ///
    /// For `BC' = a`, `A' = b` and `HL = c`:
    ///
    /// ```text
    /// EXX
    /// LD C,(IX-2)      a
    /// LD B,(IX-1)
    /// LD A,(IX-3)      b
    /// EX AF,AF'
    /// EXX
    /// LD L,(IX-6)      c
    /// LD H,(IX-5)
    /// ```
    fn load_slots(
        &mut self,
        wanted: &[(Slot, Value)],
    ) -> Result<(), &'static str> {
        let is_byte = |register| get_pair(register) != register;
        let is_index = |register| [IX, IY].contains(&register);
        let mut last = vec![];
        let mut first = Loading::default();
        let mut second = Loading::default();
        for (slot, value) in wanted {
            let (set, slot) = match slot.find_first() {
                Some(slot) => (&mut second, slot),
                None => (&mut first, *slot),
            };
            let (register, value) = match slot {
                Slot::Register(register) => (register, *value),
                Slot::Flag(condition) => {
                    set.flags.push((condition, *value));
                    continue;
                }
                _ => unreachable!("this was pushed already"),
            };
            let is_calculated = match value {
                Value::Address(index, _) => {
                    is_byte(register) || self.frame.items[index].is_some()
                }
                _ => false,
            };
            if is_index(register) {
                last.push((register, value));
            } else if is_calculated {
                set.calculated.push((register, value));
            } else {
                set.simple.push((register, value));
            }
        }
        first.verify()?;
        second.verify()?;

        if let ([(HL, value)], true) =
            (&first.calculated[..], wanted.len() == 1)
        {
            self.load_word(HL, *value);
            self.assert_content(HL, *value);
            return Ok(());
        }
        for (_, value) in &last {
            self.load_word(HL, *value);
            self.add(Operation::Push, [HL.into()]);
        }
        for (register, value) in
            first.calculated.iter().chain(&second.calculated)
        {
            self.load_word(HL, *value);
            if matches!(register, A | B | D | H) {
                // It is the upper half of its pair.
                self.load(H, L);
            }
            self.add(Operation::Push, [HL.into()]);
        }
        if second.has_pair() {
            self.add(Operation::ExchangeSets, []);
        }
        let second_flags = self.load_set(&second);
        if second.has_accumulator() {
            self.exchange_accumulators();
        }
        if second.has_pair() {
            self.add(Operation::ExchangeSets, []);
        }
        let first_flags = self.load_set(&first);
        for (register, _) in last.iter().rev() {
            self.add(Operation::Pop, [(*register).into()]);
        }
        for (slot, value) in wanted {
            match slot {
                Slot::Register(register) => {
                    self.assert_content(*register, *value);
                }
                Slot::SecondRegister(register) => {
                    let second = Operand::build_second(*register);
                    self.assert_content(second, *value);
                }
                _ => {}
            }
        }
        for test in first_flags {
            let condition = Operand::Condition(test.condition);
            self.assert_content(condition, Content::Work(test.work));
        }
        for test in second_flags {
            let condition = Operand::Condition(test.condition);
            let second = Operand::build_second(condition);
            self.assert_content(second, Content::Work(test.work));
        }
        Ok(())
    }

    /// Load the values of one set of registers, except `IX` and `IY`.
    ///
    /// # Arguments
    /// * `set` - The values. The calculated ones are on the stack, the last
    ///   one on top.
    ///
    /// # Returns
    /// The flags with their claims.
    fn load_set(&mut self, set: &Loading) -> Vec<Test> {
        for (register, _) in set.calculated.iter().rev() {
            self.add(Operation::Pop, [get_pair(*register).into()]);
        }
        let flags = set.flags.iter().map(|(condition, value)| {
            let work = self.load_flag(*condition, *value);
            let condition = *condition;
            Test { condition, work }
        });
        let flags = flags.collect();
        for (register, value) in &set.simple {
            if get_pair(*register) == *register {
                self.load_word(*register, *value);
            } else {
                self.load_byte(*register, *value);
            }
        }
        flags
    }

    /// Set a flag if a `bool` is true, otherwise clear it.
    ///
    /// # Arguments
    /// * `condition` - It is met if the flag is set.
    /// * `value` - The `bool`, which is 1 or 0. It goes through `A`.
    ///
    /// # Returns
    /// The number of the result, for claims.
    fn load_flag(&mut self, condition: Condition, value: Value) -> usize {
        self.load_byte(A, value);
        self.assert_content(A, value);
        let one = Operand::Number(1);
        match condition {
            // The lowest bit goes to the carry.
            Condition::Carry => self.add(Operation::ShiftRight, [A.into()]),
            Condition::Zero => self.add(Operation::Compare, [one]),
            // -1 has a sign, 0 has none.
            Condition::Sign => self.add(Operation::Negate, []),
            // 0 has an even number of bits, 1 has not.
            Condition::ParityEven => self.add(Operation::ExclusiveOr, [one]),
            Condition::NotZero | Condition::NoCarry => {
                unreachable!("a flag is asked whether it is set")
            }
        }
        self.announce_work(Operand::Condition(condition))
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
    pub(super) fn load_byte(&mut self, register: RegisterName, value: Value) {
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
    pub(super) fn load_word(&mut self, register: RegisterName, value: Value) {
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
    pub(super) fn load_words(&mut self, first: Value, second: Value) {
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
            BinaryOperation::Multiply => {
                return self.calculate_product(kind, left, right);
            }
            BinaryOperation::Divide | BinaryOperation::Remainder => {
                return Err("/ and % without a function");
            }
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

    /// Multiply a value by a constant.
    ///
    /// # Arguments
    /// * `kind` - The type that it is calculated with.
    /// * `left` - The first value.
    /// * `right` - The second value. One of them is a constant.
    ///
    /// # Errors
    /// Fails if none is one.
    ///
    /// # Details
    /// The constant is read from its highest bit on. For each further bit, the
    /// result is doubled, and the value is added if the bit is 1. For
    /// `a * 10`, which is `1010`:
    ///
    /// ```text
    /// LD A,(IX-1)      1       a
    /// LD B,A
    /// ADD A,A          10      a * 2
    /// ADD A,A          101     a * 4
    /// ADD A,B                  a * 5
    /// ADD A,A          1010    a * 10
    /// ```
    fn calculate_product(
        &mut self,
        kind: NumberType,
        left: Value,
        right: Value,
    ) -> Result<(), &'static str> {
        let (value, factor) = match (left, right) {
            (value, Value::Constant(factor))
            | (Value::Constant(factor), value) => (value, factor),
            _ => return Err("* without a function"),
        };
        let is_byte = kind.get_size() == 1;
        let unsigned = if is_byte {
            NumberType::U8
        } else {
            NumberType::U16
        };
        // Without the highest bit, which is the value itself.
        let factor = unsigned.convert_value(factor);
        let Some(highest) = factor.checked_ilog2() else {
            let register = if is_byte { A } else { HL };
            self.load(register, Operand::Number(0));
            return Ok(());
        };
        let is_twice = factor.count_ones() > 1;
        if is_byte {
            self.load_byte(A, value);
            self.assert_content(A, value);
            if is_twice {
                self.load(B, A);
            }
        } else {
            self.load_word(HL, value);
            self.assert_content(HL, value);
            if is_twice {
                self.load(D, H);
                self.load(E, L);
            }
        }
        let (result, other) = if is_byte { (A, B) } else { (HL, DE) };
        for bit in (0..highest).rev() {
            self.add(Operation::Add, [result.into(), result.into()]);
            if factor >> bit & 1 == 1 {
                self.assert_content(other, value);
                self.add(Operation::Add, [result.into(), other.into()]);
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
        self.answer_test(test);
    }

    /// Load `A` with 1 if a test is met, otherwise with 0.
    ///
    /// # Arguments
    /// * `test` - The test.
    fn answer_test(&mut self, test: Test) {
        // JR does not know all conditions.
        let operation = match test.condition {
            Condition::Sign | Condition::ParityEven => Operation::Jump,
            _ => Operation::JumpNear,
        };
        let condition = Operand::Condition(test.condition);
        let known = self.name_label("known");
        self.load(A, Operand::Number(1));
        self.assert_content(condition.clone(), Content::Work(test.work));
        self.add(operation, [condition, Operand::Label(known.clone())]);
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
    pub(super) fn name_label(&mut self, word: &str) -> String {
        self.labels += 1;
        self.find_free_label(format!("{word}_{}", self.labels))
    }

    /// Name the label of a block.
    ///
    /// # Arguments
    /// * `block` - The block, with a name such as `end.2`.
    ///
    /// # Returns
    /// The same with characters that a label can have, `end_2`. `case -3`
    /// becomes `case_minus_3`.
    pub(super) fn name_block(&self, block: &Block) -> String {
        let name = block.name.replace(['.', ' '], "_");
        self.find_free_label(name.replace('-', "minus_"))
    }

    /// Name the label of the end of an interrupt function.
    ///
    /// # Returns
    /// The name.
    fn name_exit(&self) -> String {
        self.find_free_label("exit".to_string())
    }

    /// Name the label of a jump for calls through pointers.
    ///
    /// # Arguments
    /// * `register` - The register with the address.
    ///
    /// # Returns
    /// The name, such as `jump_HL`.
    fn name_jump(&self, register: RegisterName) -> String {
        self.find_free_label(format!("jump_{register:?}"))
    }

    /// Find a label that no `asm` block of the function has.
    ///
    /// # Arguments
    /// * `label` - The label of the compiler. None of them ends with `_`.
    ///
    /// # Returns
    /// The same one, with `_` behind it if the block has it.
    fn find_free_label(&self, mut label: String) -> String {
        while self.assembly_labels.contains(&label) {
            label.push('_');
        }
        label
    }
}

/// Find the slots for results.
///
/// # Arguments
/// * `kinds` - The type of each result.
/// * `routes` - What the source says about each.
///
/// # Returns
/// The slots. None of them is the stack.
///
/// # Errors
/// Fails if there are not enough.
fn find_result_slots(
    kinds: &[NumberType],
    routes: &[Route],
) -> Result<Vec<Slot>, &'static str> {
    let sizes: Vec<_> = kinds.iter().map(|kind| kind.get_size()).collect();
    let slots = assign_slots(&sizes, routes)?;
    if slots.contains(&Slot::Stack) {
        return Err("more results than registers");
    }
    Ok(slots)
}

/// Find a register for the address of a function that is called through a
/// pointer.
///
/// # Arguments
/// * `slots` - Where the arguments travel.
///
/// # Returns
/// The first register that no argument needs.
///
/// # Errors
/// Fails if there is none.
fn find_jump_register(slots: &[Slot]) -> Result<RegisterName, &'static str> {
    let is_free = |register: &RegisterName| {
        slots.iter().all(|slot| match slot {
            Slot::Register(other) => {
                get_parts(*other) & get_parts(*register) == 0
            }
            // The jump needs nothing of the second set.
            _ => true,
        })
    };
    let free = JUMPING.into_iter().find(is_free);
    free.ok_or("a function pointer with arguments in BC, DE, HL and IX")
}

/// List the labels in the `asm` blocks of a function.
///
/// # Arguments
/// * `function` - The function.
///
/// # Returns
/// The labels that belong to the function, without their point.
fn list_assembly_labels(function: &Function) -> BTreeSet<String> {
    let steps = function.blocks.iter().flat_map(|block| &block.steps);
    let labels = steps.filter_map(|step| match &step.kind {
        StepKind::Assembly(assembly) => {
            let text = assembly.describe_text(function);
            Some(read_assembly(text.as_bytes()).labels)
        }
        _ => None,
    });
    labels.flatten().collect()
}

/// Find out what a called function changes.
///
/// # Arguments
/// * `convention` - What the source says about it.
/// * `results` - The slots of its results.
///
/// # Returns
/// The parts of the processor: what it destroys, and where the results are.
fn find_changes(convention: &Convention, results: &[Slot]) -> u64 {
    let results = results.iter().map(|slot| match slot {
        Slot::Register(register) => get_parts(*register),
        // An instruction never changes only one flag.
        Slot::Flag(_) => effects::F,
        Slot::SecondRegister(register) => get_parts(*register) << SECOND,
        Slot::SecondFlag(_) => effects::F << SECOND,
        Slot::Stack => 0,
    });
    let destroyed = convention.promise.find_destroyed();
    results.fold(destroyed, |all, parts| all | parts)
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

#[cfg(test)]
#[path = "../../../tests/unit/target/z80/test_generator.rs"]
pub(crate) mod tests;
