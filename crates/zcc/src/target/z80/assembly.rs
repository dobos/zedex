//! The text of an `asm` block: which names are in it.
//!
//! The compiler changes only names and leaves everything else as it is. What
//! a name means, the checker knows. This module finds them, with the lexer of
//! `zasm`:
//!
//! ```text
//! .next:  LD   A,(IX+count)   ; next count
//!                   ~~~~~~    in the frame: a variable of the function
//!         ADD  A,STEP
//!                ~~~~         plain: a number or an address
//!         DJNZ .next
//! ```
//!
//! Not among them are instructions, registers, labels, all that the block
//! defines itself, comments and texts.
//!
//! A variable in the frame is found with `IX`. So it has to stand in brackets
//! that begin with `IX`, directly behind a `+`. The distance takes the place of
//! both, since it has a sign of its own: `(IX-4)`. Only in this place can it
//! have the name of a register, as the Z80 has nothing like `(IX+B)`.

use std::collections::BTreeSet;
use std::ops::Range;

use zasm::is_reserved;
use zasm::lexer::{Token, read_placed_tokens};

/// The instructions that go back to the caller.
const RETURNS: [&str; 3] = ["RET", "RETI", "RETN"];
/// The instructions that go on somewhere else. `jump` is a statement of
/// `zasm`.
const JUMPS: [&str; 4] = ["JP", "JR", "DJNZ", "JUMP"];

/// An assembly name is a name in the text of an `asm` block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssemblyName {
    /// The name.
    pub name: String,
    /// Where it is in the text.
    pub range: Range<usize>,
    /// Where the `+` in front of it is, if it stands where a variable in the
    /// frame can be.
    pub sign: Option<usize>,
}

/// An assembly reading is what the compiler has to know about an `asm` block.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AssemblyReading {
    /// All names, in the order of the text.
    pub names: Vec<AssemblyName>,
    /// The instructions that go back to the caller, and where they are.
    pub returns: Vec<(String, usize)>,
    /// The jumps to something outside of the block, and where they are.
    pub exits: Vec<(String, usize)>,
    /// The labels that belong to the function, without their point.
    pub labels: BTreeSet<String>,
}

/// Read the text of an `asm` block.
///
/// # Arguments
/// * `text` - The text.
///
/// # Returns
/// What is in it. A line with a wrong character has nothing; `zasm` reports it.
pub fn read_assembly(text: &[u8]) -> AssemblyReading {
    let mut reading = AssemblyReading::default();
    let mut defined = BTreeSet::new();
    let mut jumps = vec![];
    let mut start = 0;
    for line in text.split(|byte| *byte == b'\n') {
        if let Ok(tokens) = read_placed_tokens(line) {
            reading.add_line(&tokens, start, &mut defined);
            jumps.extend(find_exit(&tokens, start));
        }
        start += line.len() + 1;
    }
    reading.names.retain(|found| !defined.contains(&found.name));
    let exits = jumps.into_iter().filter(|(target, ..)| {
        !target.as_ref().is_some_and(|name| defined.contains(name))
    });
    reading.exits = exits.map(|(_, word, place)| (word, place)).collect();
    reading
}

/// Find a jump that does not go to a local label.
///
/// # Arguments
/// * `tokens` - The tokens of a line.
/// * `start` - Where the line begins in the text.
///
/// # Returns
/// The name to which it goes, if it is one, the instruction, and where it is.
/// Nothing for `JR .next` and `JR $+3`.
fn find_exit(
    tokens: &[(Token, Range<usize>)],
    start: usize,
) -> Option<(Option<String>, String, usize)> {
    let rest = match tokens {
        [_, (Token::Sign(":"), _), rest @ ..] => rest,
        rest => rest,
    };
    let ((Token::Name(word), place), operands) = rest.split_first()? else {
        return None;
    };
    JUMPS.iter().find(|name| name.eq_ignore_ascii_case(word))?;
    let mut operands = operands.rsplit(|(token, _)| *token == Token::Sign(","));
    let target = match &operands.next()?.first()?.0 {
        Token::CurrentAddress => return None,
        Token::Name(name) if name.starts_with('.') => return None,
        Token::Name(name) => Some(name.clone()),
        _ => None,
    };
    Some((target, word.to_ascii_uppercase(), start + place.start))
}

/// Describe how a variable in the frame is written.
///
/// # Arguments
/// * `name` - Its name.
///
/// # Returns
/// The operand for `zasm`.
pub fn describe_frame_operand(name: &str) -> String {
    format!("(IX+{name})")
}

impl AssemblyReading {
    /// Add what is in a line.
    ///
    /// # Arguments
    /// * `tokens` - Its tokens.
    /// * `start` - Where the line begins in the text.
    /// * `defined` - The names that the block defines. Those of the line are
    ///   added.
    fn add_line(
        &mut self,
        tokens: &[(Token, Range<usize>)],
        start: usize,
        defined: &mut BTreeSet<String>,
    ) {
        let mut rest = tokens;
        if let [(Token::Name(name), _), (Token::Sign(":"), _), others @ ..] =
            rest
        {
            match name.strip_prefix('.') {
                Some(name) => self.labels.insert(name.to_string()),
                None => defined.insert(name.clone()),
            };
            rest = others;
        }
        let Some(((Token::Name(word), place), mut operands)) =
            rest.split_first()
        else {
            return;
        };
        if let Some((Token::Name(second), _)) = operands.first() {
            // NAME equ 5, or const NAME = 5
            if second.eq_ignore_ascii_case("equ") {
                defined.insert(word.clone());
                operands = &operands[1..];
            } else if word.eq_ignore_ascii_case("const") {
                defined.insert(second.clone());
            }
        }
        if RETURNS.iter().any(|name| name.eq_ignore_ascii_case(word)) {
            let found = (word.to_ascii_uppercase(), start + place.start);
            self.returns.push(found);
        }
        // Whether each open bracket begins with IX.
        let mut brackets = vec![];
        for (index, (token, place)) in operands.iter().enumerate() {
            match token {
                Token::Sign("(") => {
                    let next = operands.get(index + 1).map(|(next, _)| next);
                    brackets.push(matches!(next, Some(Token::Name(name))
                        if name.eq_ignore_ascii_case("IX")));
                }
                Token::Sign(")") => {
                    brackets.pop();
                }
                Token::Name(name) if !name.starts_with('.') => {
                    let before = index.checked_sub(1).map(|i| &operands[i]);
                    let sign = before
                        .filter(|(before, _)| *before == Token::Sign("+"))
                        .filter(|_| brackets == [true])
                        .map(|(_, place)| start + place.start);
                    if sign.is_none() && is_reserved(name) {
                        continue;
                    }
                    self.names.push(AssemblyName {
                        name: name.clone(),
                        range: start + place.start..start + place.end,
                        sign,
                    });
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/target/z80/test_assembly.rs"]
mod tests;
