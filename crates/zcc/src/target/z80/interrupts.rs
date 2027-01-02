//! Interrupt functions: what the hardware interrupts has to go on as if
//! nothing had happened.
//!
//! An interrupt comes between any two instructions of the program. So the
//! function saves each register that can change, and restores it at its end:
//!
//! ```text
//! [interrupt]                       PUSH AF
//! void count_frame() {              PUSH HL
//!     frame = 5;                    LD A,5
//! }                                 LD HL,frame
//!                                   LD (HL),A
//!                                   POP HL
//!                                   POP AF
//!                                   EI          on again, behind RETI
//!                                   RETI
//! ```
//!
//! The function at 0x0066 is for the interrupt that `DI` does not stop. It ends
//! with `RETN` alone: other interrupts can have been off for a reason (D206).
//!
//! # Which registers
//!
//! Only those that change, as each pair needs two bytes and time. The table of
//! effects of `zasm` knows it for each instruction. For a call, all of these
//! are followed from function to function, also in a circle:
//!
//! - *A function of the compiler* changes what its instructions change, and its
//!   calls.
//! - *One that is `extern` or `naked`, or is called through a pointer,* changes
//!   what `[destroys]` says, and without it everything.
//! - *An `asm` block* changes what `[destroys]` says, and without it what its
//!   instructions change.
//!
//! `IX` and `IY` are not among them, because every function keeps them.
//!
//! # The second set
//!
//! `PUSH` only reaches the first set. So if anything of the second one can
//! change, both are saved as a whole, with an exchange between them. They stay
//! exchanged while the function runs, as it makes no difference which is which:
//!
//! ```text
//! PUSH AF, BC, DE, HL     EX AF,AF'     EXX     PUSH AF, BC, DE, HL
//! ```
//!
//! This needs 20 bytes, and above all a call of an `extern` function without
//! `[destroys]` leads to it.

use std::collections::{BTreeMap, BTreeSet};

use zasm::lexer::{Token, read_tokens};
use zasm::target::z80::effects::{SECOND, find_effects};

use super::generator::generate_code;
use super::instructions::{
    Claim, Code, Instruction, Line, Operand, Operation, Piece, RegisterName,
};
use super::promise::Promise;
use super::registers::get_promised_parts;
use super::verifier::{find_changes, list_parts};
use super::writer::Fault;
use crate::intermediate::Function;
use crate::lowering::Gap;
use RegisterName::{AF, BC, DE, HL};

/// What can be pushed, in this order.
const SAVED: [RegisterName; 4] = [AF, BC, DE, HL];

/// Instructions after which something else runs that is not in the block.
const CALLS: [&str; 2] = ["CALL", "RST"];
/// Instructions that can leave the block.
const JUMPS: [&str; 4] = ["JP", "JR", "DJNZ", "JUMP"];

/// Generate the instructions of a function.
///
/// # Arguments
/// * `function` - The function in simple steps.
///
/// # Returns
/// Its code. For an interrupt function, nothing is known about those that it
/// calls, so it saves more than in a whole program.
///
/// # Errors
/// Fails at the first step that cannot be translated yet.
pub fn generate_function(function: &Function) -> Result<Code, Gap> {
    let mut code = generate_code(function)?;
    if is_saving(function) {
        save_registers(&mut code);
    }
    Ok(code)
}

/// Generate the instructions of all functions of a program.
///
/// # Arguments
/// * `functions` - The functions in simple steps, or what is wrong with them.
///
/// # Returns
/// Each function with its code, or its first fault.
pub fn generate_functions(
    functions: &[Result<Function, Fault>],
) -> Vec<Result<(&Function, Code), Fault>> {
    let codes = functions.iter().map(|function| {
        let function = function.as_ref().map_err(Clone::clone)?;
        let code = generate_code(function).map_err(Fault::Gap)?;
        Ok((function, code))
    });
    let mut codes: Vec<_> = codes.collect();
    let known = codes.iter().flatten().filter(|(function, _)| {
        // What the source says about a function with assembly is only used for
        // its asm blocks. The compiler does not keep to it in between.
        !function.is_naked
    });
    let known = known.map(|(function, code)| (&*function.name, code));
    let known: BTreeMap<&str, &Code> = known.collect();
    let claims = codes.iter().map(|generated| match generated {
        Ok((function, code)) if is_saving(function) => {
            find_claims(code, &known)
        }
        _ => vec![],
    });
    let claims: Vec<_> = claims.collect();
    for (generated, claims) in codes.iter_mut().zip(claims) {
        let Ok((function, code)) = generated else {
            continue;
        };
        for (index, claim) in claims {
            code.lines[index] = Line::Claim(claim);
        }
        if is_saving(function) {
            save_registers(code);
        }
    }
    codes
}

/// Check whether the compiler has to save registers for a function.
///
/// # Arguments
/// * `function` - The function.
///
/// # Returns
/// True if the hardware calls it, unless its assembly does all itself.
fn is_saving(function: &Function) -> bool {
    function.is_interrupt && !function.is_naked
}

/// Find out more about the calls of a function.
///
/// # Arguments
/// * `code` - Its code.
/// * `known` - The code of others, by their names.
///
/// # Returns
/// The lines with the claims about its calls, and better ones, which say what
/// these functions really change.
fn find_claims(
    code: &Code,
    known: &BTreeMap<&str, &Code>,
) -> Vec<(usize, Claim)> {
    let pairs = code.lines.windows(2).enumerate();
    let claims = pairs.filter_map(|(index, pair)| {
        let Line::Claim(Claim::Calls(size, _)) = &pair[0] else {
            return None;
        };
        let called = known.get(get_called(&pair[1])?)?;
        let changes = collect_changes(called, known);
        Some((index, Claim::Calls(*size, changes)))
    });
    claims.collect()
}

/// Get the function that a line calls by its name.
///
/// # Arguments
/// * `line` - The line.
///
/// # Returns
/// The name, or nothing if it is no such call.
fn get_called(line: &Line) -> Option<&str> {
    match line {
        Line::Instruction(instruction)
            if instruction.operation == Operation::Call =>
        {
            match instruction.operands.first() {
                Some(Operand::Address(name, _)) => Some(name),
                _ => None,
            }
        }
        _ => None,
    }
}

/// Collect all that can change while a function runs, also in those that it
/// calls.
///
/// # Arguments
/// * `code` - The code of the function.
/// * `known` - The code of others, by their names.
///
/// # Returns
/// The parts of the processor, without those that every function restores.
fn collect_changes(code: &Code, known: &BTreeMap<&str, &Code>) -> u64 {
    let mut changes = 0;
    let mut seen = BTreeSet::new();
    let mut open = vec![code];
    while let Some(code) = open.pop() {
        for (index, line) in code.lines.iter().enumerate() {
            let called = get_called(line)
                .and_then(|name| Some((name, known.get(name)?)));
            match called {
                Some((name, called)) => {
                    if seen.insert(name) {
                        open.push(called);
                    }
                }
                None => changes |= find_line_parts(code, index),
            }
        }
    }
    changes & get_promised_parts()
}

/// Find out what a line of the code changes.
///
/// # Arguments
/// * `code` - The code.
/// * `index` - The place of the line.
///
/// # Returns
/// The parts of the processor.
fn find_line_parts(code: &Code, index: usize) -> u64 {
    match &code.lines[index] {
        Line::Claim(Claim::Assembles(changes)) => *changes,
        // The verifier reports an instruction that does not exist.
        _ => find_changes(&code.lines, index)
            .unwrap_or_else(|_| get_promised_parts()),
    }
}

/// Save registers at the beginning of an interrupt function, and restore them
/// at its end.
///
/// # Arguments
/// * `code` - Its code. Without an end, nothing has to be restored, so nothing
///   is saved.
fn save_registers(code: &mut Code) {
    let is_end = |line: &Line| {
        matches!(line, Line::Instruction(instruction)
        if matches!(
            instruction.operation,
            Operation::EnableInterrupts
                | Operation::ReturnFromForcedInterrupt
        ))
    };
    let Some(end) = code.lines.iter().position(is_end) else {
        return;
    };
    let lines = 0..code.lines.len();
    let changes = lines.map(|index| find_line_parts(code, index));
    let changes = changes.fold(0, |all, parts| all | parts);
    let is_second = changes >> SECOND != 0;
    let registers = SAVED.into_iter().filter(|register| {
        let parts = list_parts(&(*register).into());
        is_second || parts.iter().any(|part| part & changes != 0)
    });
    let registers: Vec<_> = registers.collect();
    if registers.is_empty() {
        return;
    }
    let build = |operation, operands: Vec<Operand>| {
        Line::Instruction(Instruction {
            operation,
            operands,
        })
    };
    let pushes = registers.iter();
    let pushes =
        pushes.map(|name| build(Operation::Push, vec![(*name).into()]));
    let pushes: Vec<_> = pushes.collect();
    let pops = registers.iter().rev();
    let pops = pops.map(|name| build(Operation::Pop, vec![(*name).into()]));
    let pops: Vec<_> = pops.collect();
    let second = Operand::build_second(AF);
    let exchanges = [
        build(Operation::Exchange, vec![AF.into(), second]),
        build(Operation::ExchangeSets, vec![]),
    ];
    let text = "for the program that was interrupted".to_string();
    let mut start = vec![Line::Note(text.clone(), None)];
    start.extend(pushes.clone());
    let mut restoring = vec![Line::Note(text, None)];
    restoring.extend(pops.clone());
    code.saved = registers.len() as i64;
    if is_second {
        start.extend(exchanges.clone());
        start.extend(pushes);
        restoring.extend(exchanges);
        restoring.extend(pops);
        code.saved *= 2;
    }
    code.lines.splice(end..end, restoring);
    code.lines.splice(0..0, start);
}

/// Find out what an `asm` block can change.
///
/// # Arguments
/// * `promise` - What the source says.
/// * `lines` - Its lines.
///
/// # Returns
/// The parts of the processor. All, if the block calls or uses something that
/// is not in it.
pub(super) fn find_assembly_changes(promise: &Promise, lines: &[Line]) -> u64 {
    if promise.is_given() {
        return promise.find_destroyed();
    }
    let changes = lines.iter().map(|line| {
        let Line::Assembly(pieces, _) = line else {
            return Some(0);
        };
        let pieces = pieces.iter().map(|piece| match piece {
            Piece::Text(text) => &**text,
            // zasm does not allow every name of ZC.
            Piece::Address(_) => "0",
        });
        find_line_changes(&pieces.collect::<String>())
    });
    let changes: Option<Vec<_>> = changes.collect();
    let changes = changes.map(|all| all.iter().fold(0, |sum, one| sum | one));
    changes.unwrap_or_else(get_promised_parts)
}

/// Find out what a line of assembly changes.
///
/// # Arguments
/// * `line` - The line.
///
/// # Returns
/// The parts of the processor. Nothing if it is not clear: it is a call, a
/// jump to somewhere else, or no instruction of the processor.
fn find_line_changes(line: &str) -> Option<u64> {
    let tokens = read_tokens(line.as_bytes()).ok()?;
    let (tokens, line) = match &tokens[..] {
        [Token::Name(_), Token::Sign(":"), rest @ ..] => {
            (rest, line.split_once(':')?.1)
        }
        tokens => (tokens, line),
    };
    let Some(Token::Name(word)) = tokens.first() else {
        return tokens.is_empty().then_some(0);
    };
    let has_word =
        |words: &[&str]| words.iter().any(|w| w.eq_ignore_ascii_case(word));
    let is_inside = match tokens.last() {
        Some(Token::Name(target)) => target.starts_with('.'),
        _ => false,
    };
    if has_word(&CALLS) || (has_word(&JUMPS) && !is_inside) {
        return None;
    }
    if word.eq_ignore_ascii_case("jump") {
        return Some(0);
    }
    find_effects(line).ok().map(|effects| effects.changes)
}

#[cfg(test)]
#[path = "../../../tests/unit/target/z80/test_interrupts.rs"]
mod tests;
