//! The verifier: does each register hold what the generator believes?
//!
//! It changes nothing and always runs. The generator writes *claims* between
//! its instructions, and the verifier follows the *contents* of all registers
//! and of each byte in the frame. For `t3 = t1 ^ t2`, with 8 bits:
//!
//! ```text
//!                       A holds    B holds    IX-3 holds
//! LD A,(IX-3)           t1                    t1
//! LD B,(IX-4)           t1         t2         t1
//!   needs A = t1, B = t2                              both are true
//! XOR B                            t2         t1      A was changed
//!   A has t3 now        t3         t2         t1
//! LD (IX-3),A           t3         t2         t3      t1 is gone
//! ```
//!
//! 1. An instruction that only moves something moves the contents with it:
//!    `LD`, `EX`, `EXX`, `PUSH`, `POP`, and additions of known numbers.
//! 2. For any other, the table of effects of `zasm` says what it changes.
//!    Nothing is known about that afterwards.
//! 3. What a calculation gives, only the generator knows. It claims that a
//!    register has the new value of a variable. Then the old one is gone
//!    everywhere, so its copies do not count any more.
//! 4. Behind a label, only that is known which is the same on all ways to it.
//!    A loop comes back to its label, so all is repeated until nothing changes.
//!
//! Behind an `asm` block, no register is known but `SP`, `IX` and `IY`, which
//! it has to leave as they were.
//!
//! An interrupt function has to leave *every* register as it was, also in the
//! second set. So for it, each begins with a fact that says so, and all of
//! these have to be there again at the end.
//!
//! What a call or an insertion changes, the generator says, from `[destroys]`
//! or for all functions. Also gone is what was pushed for it.
//!
//! It also follows `SP`. So it knows if something is stored below the stack,
//! where an interrupt would destroy it, and if a function comes back with
//! another `SP`, `IX` or `IY` than it had.
//!
//! What it cannot find: a wrong calculation, such as `ADD` instead of `SUB`.
//! The random programs in `tests/integration/random` are for that. It believes
//! that no pointer leads to a variable, because those have a place in memory of
//! their own if the program takes their address.

use std::collections::{BTreeMap, BTreeSet};

use zasm::target::z80::effects::{
    self, A, B, C, CARRY, D, E, F, H, IXH, IXL, IYH, IYL, L, MEMORY, PARITY,
    SECOND, SIGN, ZERO, find_effects,
};

use super::instructions::{
    Claim, Code, Condition, Content, Instruction, Line, Operand, Operation,
    RegisterName,
};
use super::registers::{find_largest_owner, get_promised_parts};
use crate::intermediate::{Function, Value};
use crate::messages::Place;

/// Where `SP` is at the start, seen from what `IX` will be. Between them is
/// the old `IX`.
const START_OF_STACK: i64 = 2;

/// The registers that every function keeps, also an `asm` block.
const KEPT_INDEXES: u64 = IXH | IXL | IYH | IYL;

/// All that an interrupt function has to keep, beside `IX` and `IY`. The flags
/// count as one.
const KEPT_PARTS: [u64; 16] = [
    A,
    F,
    B,
    C,
    D,
    E,
    H,
    L,
    A << SECOND,
    F << SECOND,
    B << SECOND,
    C << SECOND,
    D << SECOND,
    E << SECOND,
    H << SECOND,
    L << SECOND,
];

/// A mistake is a claim that is not true. The compiler is wrong then, not the
/// program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodeMistake {
    /// The function.
    pub name: String,
    /// The step in the source.
    pub place: Option<Place>,
    /// What is wrong.
    pub text: String,
}

/// A location is one byte in the processor or in the frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Location {
    /// A part of the processor, as in the table of effects.
    Part(u64),
    /// So many bytes from `IX`.
    Frame(i64),
}

/// A fact is something that is known about one byte. The last number says
/// which byte of a value it is, 0 for the lower one.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Fact {
    /// It is this number.
    Number(i64),
    /// It belongs to the value that a variable has now.
    Variable(usize, usize),
    /// It belongs to the address of something with a name, and so many bytes
    /// behind it.
    Address(String, i64, usize),
    /// It belongs to an address in the frame.
    FrameAddress(i64, usize),
    /// It belongs to a value without a name, inside of a step.
    Work(usize),
    /// It is what this part of the processor had when the function began.
    Kept(u64),
    /// It belongs to the address where the caller goes on.
    ReturnAddress(usize),
}

/// A state is all that is known at one place of the code.
#[derive(Clone, Debug, PartialEq, Eq)]
struct State {
    facts: BTreeMap<Location, BTreeSet<Fact>>,
    /// Where `SP` is, from `IX`.
    stack: i64,
    /// How many bytes on the stack belong to the function that is called next.
    taken: i64,
    /// How many bytes the next `LDIR` copies at most, if only the running
    /// program knows how many there are.
    most: Option<i64>,
    /// What the lines of the current `asm` block can change.
    assembled: u64,
}

/// A verifier follows the code of one function.
struct Verifier<'a> {
    function: &'a Function,
    code: &'a Code,
    /// What each line changes, from the table of `zasm`.
    changes: Vec<Result<u64, String>>,
    /// What is known at each label, as far as jumps to it were seen.
    labels: BTreeMap<&'a str, State>,
    /// The first mistake.
    mistake: Option<CodeMistake>,
    /// The step that is looked at.
    place: Option<Place>,
}

/// Verify the code of a function.
///
/// # Arguments
/// * `function` - The function.
/// * `code` - Its code.
///
/// # Errors
/// Fails with the first claim that is not true.
pub fn verify_code(
    function: &Function,
    code: &Code,
) -> Result<(), CodeMistake> {
    // What the programmer writes is not a matter of the generator.
    if function.is_naked {
        return Ok(());
    }
    let (_, mistake) = Verifier::follow_code(function, code, false);
    mistake.map_or(Ok(()), Err)
}

/// Describe what the registers hold behind each instruction.
///
/// # Arguments
/// * `function` - The function.
/// * `code` - Its code.
///
/// # Returns
/// The code with a comment behind each instruction, and claims that are not
/// true below.
pub fn describe_contents(function: &Function, code: &Code) -> String {
    if function.is_naked {
        return code.to_string();
    }
    let (states, mistake) = Verifier::follow_code(function, code, true);
    let mut text = format!("{}:\n", code.name);
    for (line, state) in code.lines.iter().zip(states) {
        match (line, state) {
            (Line::Claim(_), _) => {}
            (Line::Instruction(_), Some(state)) => {
                let contents = state.describe_registers(function);
                let line = line.to_string();
                let line = format!("{line:<24}; {contents}");
                text += line.trim_end_matches([' ', ';']);
                text.push('\n');
            }
            _ => text += &format!("{line}\n"),
        }
    }
    if let Some(mistake) = mistake {
        text += &format!("    ; mistake: {}\n", mistake.text);
    }
    text
}

impl<'a> Verifier<'a> {
    /// Follow the code until nothing new is known.
    ///
    /// # Arguments
    /// * `function` - The function.
    /// * `code` - Its code.
    /// * `is_shown` - Whether to return what is known.
    ///
    /// # Returns
    /// What is known behind each line, or nothing where nobody comes, and the
    /// first mistake.
    fn follow_code(
        function: &'a Function,
        code: &'a Code,
        is_shown: bool,
    ) -> (Vec<Option<State>>, Option<CodeMistake>) {
        let mut verifier = Self {
            function,
            code,
            changes: (0..code.lines.len())
                .map(|index| find_changes(&code.lines, index))
                .collect(),
            labels: BTreeMap::new(),
            mistake: None,
            place: None,
        };
        loop {
            let labels = verifier.labels.clone();
            verifier.mistake = None;
            let states = verifier.follow_lines(is_shown);
            // Each round only takes something away, so this ends.
            if verifier.labels == labels {
                return (states, verifier.mistake);
            }
        }
    }

    /// Follow all lines once, from the first to the last one.
    ///
    /// # Arguments
    /// * `is_shown` - Whether to return what is known.
    ///
    /// # Returns
    /// What is known behind each line.
    fn follow_lines(&mut self, is_shown: bool) -> Vec<Option<State>> {
        let mut states = vec![];
        let mut state = Some(State::build(self.function, self.code));
        for (index, line) in self.code.lines.iter().enumerate() {
            match line {
                Line::Note(_, place) => self.place = place.or(self.place),
                Line::Assembly(..) => {
                    if let Some(state) = &mut state {
                        self.remove_assembly_changes(state);
                    }
                }
                Line::Label(name) => {
                    if let Some(state) = &state {
                        self.enter_label(name, state);
                    }
                    state = self.labels.get(&**name).cloned();
                }
                Line::Insertion(name) => {
                    if let Some(state) = &mut state {
                        match self.changes[index].clone() {
                            Ok(changes) => state.remove_parts(changes),
                            Err(text) => self.report(format!("{name}: {text}")),
                        }
                    }
                }
                // The jump before it does not go on here.
                Line::Table(..) => {
                    if state.is_some() {
                        self.report("the code runs into a table".into());
                    }
                }
                Line::Claim(claim) => {
                    state = state.and_then(|state| self.check(claim, state));
                }
                Line::Instruction(instruction) => {
                    state = state.and_then(|state| {
                        self.execute(index, instruction, state)
                    });
                }
            }
            if is_shown {
                states.push(state.clone());
            }
        }
        if state.is_some() {
            self.report("the code goes on behind its end".into());
        }
        states
    }

    /// Report a mistake. Only the first one is kept, because others often
    /// follow from it.
    ///
    /// # Arguments
    /// * `text` - What is wrong.
    fn report(&mut self, text: String) {
        self.mistake.get_or_insert_with(|| CodeMistake {
            name: self.code.name.clone(),
            place: self.place,
            text,
        });
    }

    /// Take what is known to a label. Only what was known on all other ways
    /// to it is left.
    ///
    /// # Arguments
    /// * `name` - The label.
    /// * `state` - What is known here.
    fn enter_label(&mut self, name: &'a str, state: &State) {
        let Some(known) = self.labels.get_mut(name) else {
            self.labels.insert(name, state.clone());
            return;
        };
        for (location, facts) in &mut known.facts {
            let others = state.facts.get(location);
            facts.retain(|fact| others.is_some_and(|o| o.contains(fact)));
        }
        known.facts.retain(|_, facts| !facts.is_empty());
        if known.stack != state.stack {
            let text = format!("SP is different on two ways to .{name}");
            self.report(text);
        }
    }

    /// Check a claim.
    ///
    /// # Arguments
    /// * `claim` - The claim.
    /// * `state` - What is known here.
    ///
    /// # Returns
    /// What is known with it, or nothing if nobody comes here.
    fn check(&mut self, claim: &Claim, mut state: State) -> Option<State> {
        match claim {
            Claim::Needs(target, content) => {
                let expected = self.list_facts(target, content);
                let is_known = expected.iter().all(|(location, fact)| {
                    let known = state.facts.get(location);
                    known.is_some_and(|facts| facts.contains(fact))
                });
                if !is_known {
                    let content = match content {
                        Content::Value(value) => {
                            self.function.describe_value(*value)
                        }
                        Content::Work(_) => "the result before it".into(),
                    };
                    self.report(format!(
                        "{target} should hold {content}, but it holds {}",
                        state.describe_target(target, self.function)
                    ));
                }
            }
            Claim::Has(target, content) => {
                let new = self.list_facts(target, content);
                // The old value is gone, wherever it was.
                for facts in state.facts.values_mut() {
                    facts.retain(|fact| match (fact, content) {
                        (
                            Fact::Variable(old, _),
                            Content::Value(Value::Variable(variable)),
                        ) => old != variable,
                        (Fact::Work(old), Content::Work(work)) => old != work,
                        _ => true,
                    });
                }
                if matches!(target, Operand::Frame(_)) {
                    // An asm block has changed it, so it is no copy any more.
                    for (location, _) in &new {
                        state.facts.remove(location);
                    }
                }
                for (location, fact) in new {
                    state.facts.entry(location).or_default().insert(fact);
                }
            }
            Claim::Unreachable => return None,
            Claim::Calls(size, _) => state.taken = *size,
            Claim::Copies(most) => state.most = Some(*most),
            Claim::Assembles(changes) => state.assembled = *changes,
        }
        Some(state)
    }

    /// Remove what an `asm` block can change.
    ///
    /// # Arguments
    /// * `state` - What is known before it, and then behind it.
    ///
    /// # Details
    /// It can use all registers but `SP`, `IX` and `IY`, and everything that
    /// is in memory. Of the other variables in the frame, it only changes
    /// those that it names. Claims say which these are. A register that it does
    /// not change is still as it was when the function began.
    fn remove_assembly_changes(&self, state: &mut State) {
        let items = self.code.frame.items.iter().zip(&self.function.items);
        let items = items.filter_map(|(place, item)| {
            place.map(|place| place..place + item.size)
        });
        let items: Vec<_> = items.collect();
        let changes = state.assembled;
        for (location, facts) in &mut state.facts {
            match location {
                Location::Part(part) if part & changes != 0 => facts.clear(),
                Location::Part(part) if part & KEPT_INDEXES == 0 => {
                    facts.retain(|fact| matches!(fact, Fact::Kept(_)));
                }
                Location::Part(_) => {}
                Location::Frame(place) => {
                    if items.iter().any(|item| item.contains(place)) {
                        facts.clear();
                    }
                }
            }
        }
        state.facts.retain(|_, facts| !facts.is_empty());
    }

    /// List the facts that a claim consists of.
    ///
    /// # Arguments
    /// * `target` - A register, or a condition for its flag.
    /// * `content` - What it holds.
    ///
    /// # Returns
    /// One fact for each byte.
    fn list_facts(
        &self,
        target: &Operand,
        content: &Content,
    ) -> Vec<(Location, Fact)> {
        let mut locations = list_locations(target);
        if let (Operand::Frame(_), Content::Value(Value::Variable(variable))) =
            (target, content)
        {
            // A place in the frame does not say how large it is.
            let kind = self.function.variables[*variable].kind;
            locations.truncate(kind.get_size() as usize);
        }
        let locations = locations.into_iter().enumerate();
        let facts = locations.map(|(byte, location)| {
            let fact = match content {
                Content::Work(work) => Fact::Work(*work),
                Content::Value(Value::Constant(number)) => {
                    Fact::Number(number >> (8 * byte) & 0xFF)
                }
                Content::Value(Value::Variable(variable)) => {
                    Fact::Variable(*variable, byte)
                }
                Content::Value(Value::Address(index, distance)) => {
                    match self.code.frame.items[*index] {
                        Some(place) => {
                            Fact::FrameAddress(place + distance, byte)
                        }
                        None => {
                            let name = &self.function.items[*index].name;
                            Fact::Address(name.clone(), *distance, byte)
                        }
                    }
                }
            };
            (location, fact)
        });
        facts.collect()
    }

    /// Follow an instruction.
    ///
    /// # Arguments
    /// * `index` - Its line.
    /// * `instruction` - The instruction.
    /// * `state` - What is known before it.
    ///
    /// # Returns
    /// What is known behind it, or nothing if the code never goes on there.
    fn execute(
        &mut self,
        index: usize,
        instruction: &'a Instruction,
        mut state: State,
    ) -> Option<State> {
        let old_stack = state.stack;
        let changes = self.changes[index].clone();
        let result = changes.and_then(|c| state.apply(instruction, c));
        if let Err(text) = result {
            self.report(format!("{instruction}: {text}"));
            return None;
        }
        if state.stack < old_stack {
            self.add_unassigned(&mut state, old_stack);
        }
        let targets = instruction.operands.iter().filter_map(|operand| {
            let Operand::Label(name) = operand else {
                return None;
            };
            Some(name)
        });
        // LD only needs the address. The jump behind a call through a pointer
        // belongs to the function that is called.
        if !matches!(instruction.operation, Operation::Load | Operation::Call) {
            for target in targets {
                self.enter_label(target, &state);
            }
        }
        if instruction.operation == Operation::Jump
            && let Some(Line::Table(_, targets)) =
                self.code.lines.get(index + 1)
        {
            for target in targets {
                self.enter_label(target, &state);
            }
        }
        let has_condition =
            matches!(instruction.operands.first(), Some(Operand::Condition(_)));
        match instruction.operation {
            operation if operation.is_return() => {
                let is_interrupt = operation != Operation::Return;
                let result = if is_interrupt == self.function.is_interrupt {
                    state.verify_return(self.function, self.code)
                } else {
                    Err("this is not the right way back".to_string())
                };
                if let Err(text) = result {
                    self.report(text);
                }
                None
            }
            Operation::Jump | Operation::JumpNear if !has_condition => None,
            _ => Some(state),
        }
    }

    /// Add the variables of the source in a part of the frame that was just
    /// reserved. A program is allowed to read one before it has a value.
    /// Then the value is what is there by chance.
    ///
    /// # Arguments
    /// * `state` - What is known.
    /// * `end` - Where the new part ends.
    fn add_unassigned(&self, state: &mut State, end: i64) {
        let frame = &self.code.frame;
        let variables = self.function.variables.iter().enumerate();
        for (index, variable) in variables {
            let is_argument = frame
                .arguments
                .iter()
                .any(|(argument, _)| *argument == index);
            let place = frame.variables[index];
            if variable.is_temporary
                || is_argument
                || !(state.stack..end).contains(&place)
            {
                continue;
            }
            for byte in 0..variable.kind.get_size() {
                let location = Location::Frame(place + byte);
                let fact = Fact::Variable(index, byte as usize);
                state.facts.insert(location, [fact].into());
            }
        }
    }
}

impl State {
    /// Build what is known when a function begins.
    ///
    /// # Arguments
    /// * `function` - The function.
    /// * `code` - Its code.
    ///
    /// # Returns
    /// Where its arguments are, and what the caller wants to have back.
    fn build(function: &Function, code: &Code) -> Self {
        let mut facts = BTreeMap::new();
        for part in list_kept_parts(function) {
            let kept = BTreeSet::from([Fact::Kept(part)]);
            facts.insert(Location::Part(part), kept);
        }
        let stack = find_stack_start(code);
        for byte in 0..2 {
            let location = Location::Frame(stack + byte as i64);
            facts.insert(location, [Fact::ReturnAddress(byte)].into());
        }
        for (variable, target) in &code.frame.arguments {
            // The unused half of a register is not known.
            let locations = list_locations(target).into_iter().enumerate();
            for (byte, location) in locations {
                let fact = Fact::Variable(*variable, byte);
                facts.insert(location, [fact].into());
            }
        }
        Self {
            facts,
            stack,
            taken: 0,
            most: None,
            assembled: get_promised_parts(),
        }
    }

    /// Get what is known about a byte.
    ///
    /// # Arguments
    /// * `location` - Where it is.
    ///
    /// # Returns
    /// The facts.
    fn get_facts(&self, location: Location) -> BTreeSet<Fact> {
        self.facts.get(&location).cloned().unwrap_or_default()
    }

    /// Get the number or the address in the frame that a register holds.
    ///
    /// # Arguments
    /// * `register` - A register with 16 bits.
    ///
    /// # Returns
    /// The number, and whether it is an address in the frame. Nothing if it
    /// is not known.
    fn get_word(&self, register: RegisterName) -> Option<(i64, bool)> {
        if register == RegisterName::SP {
            return Some((self.stack, true));
        }
        let locations = list_locations(&register.into());
        let [low, high] = locations[..] else {
            return None;
        };
        let (low, high) = (self.get_facts(low), self.get_facts(high));
        low.iter().find_map(|fact| match fact {
            Fact::FrameAddress(distance, 0) => high
                .contains(&Fact::FrameAddress(*distance, 1))
                .then_some((*distance, true)),
            Fact::Number(first) => high.iter().find_map(|fact| match fact {
                Fact::Number(second) => Some((first + 256 * second, false)),
                _ => None,
            }),
            _ => None,
        })
    }

    /// Find the byte in the frame that an instruction uses.
    ///
    /// # Arguments
    /// * `register` - The register with the address.
    /// * `distance` - How many bytes behind it.
    ///
    /// # Returns
    /// The byte, or nothing if the address is not one of the frame.
    ///
    /// # Errors
    /// Fails if it is below the stack.
    fn find_frame_byte(
        &self,
        register: RegisterName,
        distance: i64,
    ) -> Result<Option<Location>, String> {
        let Some((start, true)) = self.get_word(register) else {
            return Ok(None);
        };
        let place = start + distance;
        if place < self.stack {
            return Err(format!(
                "this is {} bytes below the stack",
                self.stack - place
            ));
        }
        Ok(Some(Location::Frame(place)))
    }

    /// Remove what is known about parts of the processor.
    ///
    /// # Arguments
    /// * `changes` - The parts.
    fn remove_parts(&mut self, changes: u64) {
        self.facts.retain(|location, _| match location {
            Location::Part(part) => part & changes == 0,
            Location::Frame(_) => true,
        });
    }

    /// Change what is known as an instruction does.
    ///
    /// # Arguments
    /// * `instruction` - The instruction.
    /// * `changes` - What it changes.
    ///
    /// # Errors
    /// Fails if it does something that is never right.
    fn apply(
        &mut self,
        instruction: &Instruction,
        changes: u64,
    ) -> Result<(), String> {
        // First all that is known afterwards, from what is known now.
        let mut new: Vec<(Location, BTreeSet<Fact>)> = vec![];
        let mut stack = self.stack;
        let mut is_stack_known = changes & effects::SP == 0;
        match (instruction.operation, &instruction.operands[..]) {
            (
                Operation::Load,
                [Operand::Register(RegisterName::SP), source],
            ) => {
                let source = match source {
                    Operand::Register(name) => self.get_word(*name),
                    _ => None,
                };
                if let Some((place, true)) = source {
                    stack = place;
                    is_stack_known = true;
                }
            }
            (Operation::Load, [target, source]) => {
                let targets = self.find_locations(target)?;
                let facts = self.list_loaded(source, targets.len())?;
                new.extend(targets.into_iter().zip(facts));
            }
            (Operation::Push, [source]) => {
                stack -= 2;
                is_stack_known = true;
                let sources = list_locations(source).into_iter();
                for (place, source) in (stack..).zip(sources) {
                    new.push((Location::Frame(place), self.get_facts(source)));
                }
            }
            (Operation::Pop, [target]) => {
                let targets = list_locations(target).into_iter();
                for (place, target) in (stack..).zip(targets) {
                    let source = Location::Frame(place);
                    new.push((target, self.get_facts(source)));
                }
                stack += 2;
                is_stack_known = true;
            }
            // The return address is taken from the stack.
            (operation, _) if operation.is_return() => is_stack_known = true,
            // All that changes moves to the other set.
            (Operation::ExchangeSets, _)
            | (Operation::Exchange, [_, Operand::Second(_)]) => {
                for (location, facts) in &self.facts {
                    if let Location::Part(part) = location
                        && part & changes != 0
                    {
                        let other = match part >> SECOND {
                            0 => part << SECOND,
                            part => part,
                        };
                        new.push((Location::Part(other), facts.clone()));
                    }
                }
            }
            (Operation::Exchange, [first, second]) => {
                let first = match first {
                    Operand::Pointed(RegisterName::SP) => {
                        list_locations(&Operand::Frame(stack))
                    }
                    _ => list_locations(first),
                };
                let first = first.into_iter();
                for (first, second) in first.zip(list_locations(second)) {
                    new.push((first, self.get_facts(second)));
                    new.push((second, self.get_facts(first)));
                }
            }
            (
                Operation::Add,
                [Operand::Register(target), Operand::Register(source)],
            ) => {
                let sum = self.get_word(*target).zip(self.get_word(*source));
                new.extend(sum.into_iter().flat_map(|(first, second)| {
                    describe_sum(*target, first, second)
                }));
            }
            (Operation::Call, _) => {
                // It can change its arguments on the stack.
                let end = stack + std::mem::take(&mut self.taken);
                self.facts.retain(|location, _| match location {
                    Location::Frame(place) => *place >= end,
                    Location::Part(_) => true,
                });
                is_stack_known = true;
            }
            (Operation::Increment, [Operand::Register(RegisterName::SP)]) => {
                stack += 1;
                is_stack_known = true;
            }
            (
                operation @ (Operation::Increment | Operation::Decrement),
                [Operand::Register(target)],
            ) => {
                let is_up = operation == Operation::Increment;
                let step = (if is_up { 1 } else { -1 }, false);
                let old = self.get_word(*target).into_iter();
                new.extend(
                    old.flat_map(|old| describe_sum(*target, old, step)),
                );
            }
            (Operation::CopyByte, _) => new = self.copy_bytes(1)?,
            (Operation::CopyBytes, _) if self.most.is_some() => {
                // Where HL and DE are afterwards, nobody knows.
                let most = self.most.take().unwrap_or_default();
                self.copy_bytes(most)?;
            }
            (Operation::CopyBytes, _) => {
                let Some((size, false)) = self.get_word(RegisterName::BC)
                else {
                    return Err("nobody knows how many bytes these are".into());
                };
                new = self.copy_bytes(size)?;
            }
            (
                Operation::And | Operation::Or | Operation::ExclusiveOr,
                [source],
            ) => {
                self.find_locations(source)?;
                let clear = BTreeSet::from([Fact::Number(0)]);
                new.push((Location::Part(CARRY), clear));
            }
            // B counts the rounds. It is still the same counter.
            (Operation::CountDown, _) => {
                let counter = Location::Part(effects::B);
                let mut facts = self.get_facts(counter);
                facts.retain(|fact| matches!(fact, Fact::Work(_)));
                new.push((counter, facts));
            }
            (_, operands) => {
                for operand in operands {
                    self.find_locations(operand)?;
                }
            }
        }
        if !is_stack_known {
            return Err("nobody knows where SP is now".into());
        }

        self.facts.retain(|location, _| match location {
            Location::Part(part) => part & changes == 0,
            // An interrupt can use everything below the stack.
            Location::Frame(place) => *place >= stack,
        });
        self.stack = stack;
        for (location, facts) in new {
            self.facts.insert(location, facts);
        }
        self.facts.retain(|_, facts| !facts.is_empty());
        debug_assert!(
            changes & MEMORY == 0
                || matches!(
                    instruction.operation,
                    Operation::Load
                        | Operation::Push
                        | Operation::Exchange
                        | Operation::Call
                        | Operation::CopyByte
                        | Operation::CopyBytes
                )
        );
        Ok(())
    }

    /// Copy bytes from `HL` to `DE`. What is known about them does not go with
    /// them, because no variable is ever copied like this.
    ///
    /// # Arguments
    /// * `size` - How many, or how many at most.
    ///
    /// # Returns
    /// What `HL` and `DE` hold afterwards.
    ///
    /// # Errors
    /// Fails if some are below the stack.
    fn copy_bytes(
        &mut self,
        size: i64,
    ) -> Result<Vec<(Location, BTreeSet<Fact>)>, String> {
        use RegisterName::{DE, HL};
        self.find_frame_byte(HL, 0)?;
        if let Some(Location::Frame(start)) = self.find_frame_byte(DE, 0)? {
            let changed = start..start + size;
            self.facts.retain(|location, _| match location {
                Location::Frame(place) => !changed.contains(place),
                Location::Part(_) => true,
            });
        }
        let ends = [HL, DE].into_iter().filter_map(|register| {
            let start = self.get_word(register)?;
            Some(describe_sum(register, start, (size, false)))
        });
        Ok(ends.flatten().collect())
    }

    /// Find the bytes that an operand stands for, also in memory.
    ///
    /// # Arguments
    /// * `operand` - The operand.
    ///
    /// # Returns
    /// The bytes, the lower one first. None if they are not in the frame.
    ///
    /// # Errors
    /// Fails if they are below the stack, or if `IX` is lost.
    fn find_locations(
        &self,
        operand: &Operand,
    ) -> Result<Vec<Location>, String> {
        Ok(match operand {
            Operand::Frame(distance) => {
                let found =
                    self.find_frame_byte(RegisterName::IX, *distance)?;
                vec![found.ok_or("IX is not the address of the frame")?]
            }
            Operand::Pointed(name) => {
                self.find_frame_byte(*name, 0)?.into_iter().collect()
            }
            _ => list_locations(operand),
        })
    }

    /// List what a register or memory gets with `LD`.
    ///
    /// # Arguments
    /// * `source` - The second operand.
    /// * `size` - How many bytes it is.
    ///
    /// # Returns
    /// The facts for each byte.
    ///
    /// # Errors
    /// Fails if the source cannot be used.
    fn list_loaded(
        &self,
        source: &Operand,
        size: usize,
    ) -> Result<Vec<BTreeSet<Fact>>, String> {
        let bytes = 0..size;
        Ok(match source {
            Operand::Number(number) => bytes
                .map(|byte| Fact::Number(number >> (8 * byte) & 0xFF))
                .map(|fact| [fact].into())
                .collect(),
            Operand::Address(name, distance) => bytes
                .map(|byte| Fact::Address(name.clone(), *distance, byte))
                .map(|fact| [fact].into())
                .collect(),
            // No value of the function is the address of a table.
            Operand::Label(_) => vec![BTreeSet::new(); size],
            _ => {
                let sources = self.find_locations(source)?.into_iter();
                let mut facts: Vec<_> =
                    sources.map(|source| self.get_facts(source)).collect();
                // What is behind a pointer is not known.
                facts.resize(size, BTreeSet::new());
                facts
            }
        })
    }

    /// Verify that the caller gets back what it needs.
    ///
    /// # Arguments
    /// * `function` - The function.
    /// * `code` - Its code.
    ///
    /// # Errors
    /// Fails if a register was not restored.
    fn verify_return(
        &self,
        function: &Function,
        code: &Code,
    ) -> Result<(), String> {
        let start = find_stack_start(code);
        if self.stack != start {
            let distance = self.stack - start;
            return Err(format!(
                "SP is {distance:+} from where it was at the start"
            ));
        }
        for byte in 0..2 {
            let location = Location::Frame(start + byte as i64);
            if !self
                .get_facts(location)
                .contains(&Fact::ReturnAddress(byte))
            {
                return Err("the return address was overwritten".into());
            }
        }
        for part in list_kept_parts(function) {
            let facts = self.get_facts(Location::Part(part));
            if !facts.contains(&Fact::Kept(part)) {
                let register = find_largest_owner(part);
                return Err(format!("{register} is not restored"));
            }
        }
        Ok(())
    }

    /// Describe what the usual registers hold.
    ///
    /// # Arguments
    /// * `function` - The function, for the names.
    ///
    /// # Returns
    /// The text, such as `A = t1, DE = 5`. Registers about which nothing is
    /// known are left out.
    fn describe_registers(&self, function: &Function) -> String {
        use RegisterName as R;
        let mut texts = vec![];
        let registers = [
            (R::A, vec![]),
            (R::BC, vec![R::B, R::C]),
            (R::DE, vec![R::D, R::E]),
            (R::HL, vec![R::H, R::L]),
        ];
        for (is_second, (whole, halves)) in
            [false, true].into_iter().flat_map(|is_second| {
                registers.iter().map(move |names| (is_second, names))
            })
        {
            for names in [&vec![*whole], halves] {
                let count = texts.len();
                texts.extend(names.iter().filter_map(|name| {
                    let mut target = Operand::from(*name);
                    if is_second {
                        target = Operand::build_second(target);
                    }
                    let text = self.describe_target(&target, function);
                    (text != "?").then(|| format!("{target} = {text}"))
                }));
                if texts.len() > count {
                    break;
                }
            }
        }
        texts.join(", ")
    }

    /// Describe what a register holds.
    ///
    /// # Arguments
    /// * `target` - The register, or a condition for its flag.
    /// * `function` - The function, for the names.
    ///
    /// # Returns
    /// The text, or `?` if nothing is known about all of it.
    fn describe_target(&self, target: &Operand, function: &Function) -> String {
        let locations = list_locations(target);
        let bytes: Vec<_> =
            locations.iter().map(|at| self.get_facts(*at)).collect();
        let is_word = bytes.len() == 2;
        let has = |byte: usize, fact: Fact| bytes[byte].contains(&fact);
        let mut texts = vec![];
        for fact in &bytes[0] {
            texts.push(match fact {
                Fact::Variable(index, 0)
                    if !is_word || has(1, Fact::Variable(*index, 1)) =>
                {
                    let variable = &function.variables[*index];
                    let is_part = !is_word && variable.kind.get_size() == 2;
                    let start = if is_part { "low " } else { "" };
                    format!("{start}{}", variable.name)
                }
                Fact::Variable(index, 1) if !is_word => {
                    format!("high {}", function.variables[*index].name)
                }
                Fact::Number(number) if !is_word => number.to_string(),
                Fact::Number(low) => {
                    let highs = bytes[1].iter();
                    let mut numbers = highs.filter_map(|fact| match fact {
                        Fact::Number(high) => Some(low + 256 * high),
                        _ => None,
                    });
                    let Some(number) = numbers.next() else {
                        continue;
                    };
                    number.to_string()
                }
                Fact::Address(name, distance, 0)
                    if is_word
                        && has(
                            1,
                            Fact::Address(name.clone(), *distance, 1),
                        ) =>
                {
                    let address = Operand::Address(name.clone(), *distance);
                    format!("&{address}")
                }
                Fact::FrameAddress(place, 0)
                    if is_word && has(1, Fact::FrameAddress(*place, 1)) =>
                {
                    format!("IX{place:+}")
                }
                _ => continue,
            });
        }
        if texts.is_empty() {
            "?".into()
        } else {
            texts.join(" = ")
        }
    }
}

/// List the parts of the processor that have to be at the end as they were at
/// the start.
///
/// # Arguments
/// * `function` - The function.
///
/// # Returns
/// The halves of `IX` and `IY`. For an interrupt function, also all others.
fn list_kept_parts(function: &Function) -> Vec<u64> {
    let mut parts = vec![IXL, IXH, IYL, IYH];
    if function.is_interrupt {
        parts.extend(KEPT_PARTS);
    }
    parts
}

/// Find out where `SP` is at the start of a function.
///
/// # Arguments
/// * `code` - Its code.
///
/// # Returns
/// How far it is from what `IX` will be. Registers that are saved before the
/// frame are between them.
fn find_stack_start(code: &Code) -> i64 {
    START_OF_STACK + 2 * code.saved
}

/// Find what a line of the code changes.
///
/// # Arguments
/// * `lines` - All lines.
/// * `index` - The place of the line.
///
/// # Returns
/// The parts, 0 for anything but an instruction.
///
/// # Errors
/// Fails if the Z80 has no such instruction, or if nobody knows what a called
/// function changes.
pub(super) fn find_changes(
    lines: &[Line],
    index: usize,
) -> Result<u64, String> {
    let instruction = match &lines[index] {
        Line::Instruction(instruction) => Some(instruction),
        Line::Insertion(_) => None,
        _ => return Ok(0),
    };
    let calling = instruction.filter(|i| i.operation != Operation::Call);
    let Some(instruction) = calling else {
        return match index.checked_sub(1).map(|index| &lines[index]) {
            Some(Line::Claim(Claim::Calls(_, changes))) => Ok(*changes),
            _ => Err("nobody knows what this function changes".into()),
        };
    };
    // The writer changes names that zasm does not allow. Here, a number does,
    // too.
    let mut plain = instruction.clone();
    for operand in &mut plain.operands {
        let is_address = match operand {
            Operand::Address(..) => true,
            Operand::Label(_) => plain.operation == Operation::Load,
            _ => false,
        };
        if is_address {
            *operand = Operand::Number(0);
        }
    }
    let effects = find_effects(&plain.to_string());
    effects.map(|e| e.changes).map_err(|problem| problem.text)
}

/// List the parts of the processor that belong to a register.
///
/// # Arguments
/// * `operand` - The register.
///
/// # Returns
/// The parts, the lower one first. The flags are one.
pub(super) fn list_parts(operand: &Operand) -> Vec<u64> {
    let locations = list_locations(operand).into_iter();
    let parts = locations.filter_map(|location| match location {
        Location::Part(part) => Some(part),
        Location::Frame(_) => None,
    });
    parts.collect()
}

/// List the bytes of a register.
///
/// # Arguments
/// * `operand` - The register. For a condition, it is the flag. An argument
///   on the stack has two bytes, too.
///
/// # Returns
/// The bytes, the lower one first. None for anything else.
fn list_locations(operand: &Operand) -> Vec<Location> {
    use RegisterName as R;
    let parts: &[u64] = match operand {
        Operand::Register(name) => match name {
            R::A => &[effects::A],
            R::B => &[effects::B],
            R::C => &[effects::C],
            R::D => &[effects::D],
            R::E => &[effects::E],
            R::H => &[effects::H],
            R::L => &[effects::L],
            // Nothing is ever known about all flags together.
            R::AF => &[effects::F, effects::A],
            R::BC => &[effects::C, effects::B],
            R::DE => &[effects::E, effects::D],
            R::HL => &[effects::L, effects::H],
            R::IX => &[IXL, IXH],
            R::IY => &[IYL, IYH],
            R::SP => &[],
        },
        Operand::Condition(Condition::Zero | Condition::NotZero) => &[ZERO],
        Operand::Condition(Condition::Carry | Condition::NoCarry) => &[CARRY],
        Operand::Condition(Condition::Sign) => &[SIGN],
        Operand::Condition(Condition::ParityEven) => &[PARITY],
        Operand::Frame(place) => {
            return vec![Location::Frame(*place), Location::Frame(place + 1)];
        }
        Operand::Second(operand) => {
            let first = list_locations(operand).into_iter();
            let second = first.map(|location| match location {
                Location::Part(part) => Location::Part(part << SECOND),
                Location::Frame(_) => unreachable!("the frame has one set"),
            });
            return second.collect();
        }
        _ => &[],
    };
    parts.iter().map(|part| Location::Part(*part)).collect()
}

/// Describe the sum of two known values.
///
/// # Arguments
/// * `target` - The register that gets it.
/// * `first` - A number, and whether it is an address in the frame.
/// * `second` - The other one.
///
/// # Returns
/// The new facts. None if two addresses are added.
fn describe_sum(
    target: RegisterName,
    first: (i64, bool),
    second: (i64, bool),
) -> Vec<(Location, BTreeSet<Fact>)> {
    if first.1 && second.1 {
        return vec![];
    }
    // As a number with a sign, because the frame goes to both sides.
    let as_signed = |(number, is_address): (i64, bool)| {
        if is_address {
            number
        } else {
            number as i16 as i64
        }
    };
    let sum = as_signed(first) + as_signed(second);
    let is_address = first.1 || second.1;
    let locations = list_locations(&target.into()).into_iter().enumerate();
    let facts = locations.map(|(byte, location)| {
        let fact = if is_address {
            Fact::FrameAddress(sum, byte)
        } else {
            Fact::Number(sum >> (8 * byte) & 0xFF)
        };
        (location, [fact].into())
    });
    facts.collect()
}

#[cfg(test)]
#[path = "../../../tests/unit/target/z80/test_verifier.rs"]
mod tests;
