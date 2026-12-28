//! Compares the table of effects with the emulator.
//!
//! Each instruction runs with many random states of the processor. What was
//! different afterwards at least once is changed. For what is read, one part
//! is replaced by another random value, and all else stays the same: if the
//! results differ, the instruction depends on this part.

use std::collections::BTreeMap;
use std::thread;

use assembler::effects::*;
use emulator::bus::Bus;
use emulator::cpu::Cpu;
use emulator::cpu::flags;
use emulator::disassembler::Disassembly;

/// Where the instruction is.
const ADDRESS: u16 = 0x8000;
/// How many random states each instruction gets.
const STATE_COUNT: u64 = 300;
/// How many groups of instructions are calculated at the same time.
const THREAD_COUNT: usize = 4;

/// All parts, with names for messages.
const PARTS: [(&str, u64); 34] = [
    ("A", A),
    ("B", B),
    ("C", C),
    ("D", D),
    ("E", E),
    ("H", H),
    ("L", L),
    ("CARRY", CARRY),
    ("ZERO", ZERO),
    ("SIGN", SIGN),
    ("PARITY", PARITY),
    ("OTHER", OTHER_FLAGS),
    ("IXH", IXH),
    ("IXL", IXL),
    ("IYH", IYH),
    ("IYL", IYL),
    ("SP", SP),
    ("I", INTERRUPT_PAGE),
    ("R", REFRESH),
    ("INTERRUPTS", INTERRUPTS),
    ("MEMORY", MEMORY),
    ("PORTS", PORTS),
    ("A'", A << SECOND),
    ("B'", B << SECOND),
    ("C'", C << SECOND),
    ("D'", D << SECOND),
    ("E'", E << SECOND),
    ("H'", H << SECOND),
    ("L'", L << SECOND),
    ("CARRY'", CARRY << SECOND),
    ("ZERO'", ZERO << SECOND),
    ("SIGN'", SIGN << SECOND),
    ("PARITY'", PARITY << SECOND),
    ("OTHER'", OTHER_FLAGS << SECOND),
];

/// The state of the interrupts consists of three things that change on their
/// own. They have bits that the table does not use.
const SWITCHES: [u64; 2] = [1 << 60, 1 << 61];
/// The third one.
const MODE: u64 = 1 << 62;

/// A state has a number for each part. For memory and ports, it decides what
/// is in all of them.
#[derive(Clone, Copy, PartialEq, Eq)]
struct State([u64; 64]);

impl State {
    /// Get the value of a part.
    ///
    /// # Arguments
    /// * `part` - The part.
    ///
    /// # Returns
    /// The value.
    fn get(&self, part: u64) -> u64 {
        self.0[part.trailing_zeros() as usize]
    }

    /// Set the value of a part.
    ///
    /// # Arguments
    /// * `part` - The part.
    /// * `value` - The value.
    fn set(&mut self, part: u64, value: u64) {
        self.0[part.trailing_zeros() as usize] = value;
    }
}

/// A world has memory and ports with random contents.
struct World {
    code: Vec<u8>,
    memory: u64,
    ports: u64,
    /// What was stored, and where.
    stored: BTreeMap<u16, u8>,
    /// What was sent, and where.
    sent: Vec<(u16, u8)>,
}

/// What an instruction has done.
#[derive(PartialEq, Eq)]
struct Outcome {
    state: State,
    /// Where the program goes on.
    next: u16,
    stored: BTreeMap<u16, u8>,
    sent: Vec<(u16, u8)>,
}

impl World {
    /// Read from memory.
    ///
    /// # Arguments
    /// * `address` - The address.
    ///
    /// # Returns
    /// The byte: the instruction, what was stored, or a random one.
    fn read(&self, address: u16) -> u8 {
        let index = usize::from(address.wrapping_sub(ADDRESS));
        let random = || combine_bits(self.memory ^ u64::from(address)) as u8;
        let stored = self.stored.get(&address).copied();
        let code = self.code.get(index).copied();
        code.or(stored).unwrap_or_else(random)
    }
}

impl Bus for World {
    fn fetch_opcode(&mut self, address: u16) -> u8 {
        self.read(address)
    }

    fn read_memory(&mut self, address: u16) -> u8 {
        self.read(address)
    }

    fn write_memory(&mut self, address: u16, value: u8) {
        self.stored.insert(address, value);
    }

    fn read_port(&mut self, port: u16) -> u8 {
        combine_bits(self.ports ^ u64::from(port)) as u8
    }

    fn write_port(&mut self, port: u16, value: u8) {
        self.sent.push((port, value));
    }

    fn wait(&mut self, _address: u16, _cycles: u32) {}
}

/// Mix the bits of a number, so that it looks random. This is the end of
/// `SplitMix64`, see the random programs of `zcc`.
///
/// # Arguments
/// * `number` - The number.
///
/// # Returns
/// The mixed one.
fn combine_bits(number: u64) -> u64 {
    let mut mixed = number.wrapping_add(0x9E37_79B9_7F4A_7C15);
    mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    mixed ^ (mixed >> 31)
}

/// Select a random value for a part.
///
/// # Arguments
/// * `part` - The part.
/// * `seed` - Another number gives another value.
///
/// # Returns
/// The value.
fn select_value(part: u64, seed: u64) -> u64 {
    let value = combine_bits(combine_bits(part) ^ seed);
    match part {
        MEMORY | PORTS => value,
        SP => value & 0xFFFF,
        // Two flags, H and N.
        _ if part == OTHER_FLAGS || part == OTHER_FLAGS << SECOND => value & 3,
        _ if (F | F << SECOND) & part != 0 => value & 1,
        MODE => value % 3,
        _ if SWITCHES.contains(&part) => value & 1,
        // The ends are more frequent, for a carry into the upper byte.
        _ => match value >> 8 & 7 {
            0 => 0,
            1 => 1,
            2 => 0xFF,
            _ => value & 0xFF,
        },
    }
}

/// Combine flags to a register.
///
/// # Arguments
/// * `state` - The state.
/// * `set` - 0, or `SECOND` for the second set.
///
/// # Returns
/// `F`.
fn combine_flags(state: &State, set: u32) -> u8 {
    let get_flag = |part: u64, bit: u8| {
        if state.get(part << set) != 0 { bit } else { 0 }
    };
    let other = state.get(OTHER_FLAGS << set);
    get_flag(CARRY, flags::CARRY)
        | get_flag(ZERO, flags::ZERO)
        | get_flag(SIGN, flags::SIGN)
        | get_flag(PARITY, flags::PARITY)
        | if other & 1 != 0 { flags::HALF_CARRY } else { 0 }
        | if other & 2 != 0 { flags::SUBTRACT } else { 0 }
}

/// Run an instruction.
///
/// # Arguments
/// * `code` - Its bytes.
/// * `state` - The processor before it.
///
/// # Returns
/// What it has done. Flags without a documented meaning are left out.
fn run_instruction(code: &[u8], state: &State) -> Outcome {
    let byte = |part: u64| state.get(part) as u8;
    let word = |high: u64, low: u64| {
        u16::from_be_bytes([state.get(high) as u8, state.get(low) as u8])
    };
    let mut world = World {
        code: code.to_vec(),
        memory: state.get(MEMORY),
        ports: state.get(PORTS),
        stored: BTreeMap::new(),
        sent: vec![],
    };
    let mut cpu = Cpu::new();
    let registers = &mut cpu.registers;
    registers.set_af(u16::from_be_bytes([byte(A), combine_flags(state, 0)]));
    registers.set_bc(word(B, C));
    registers.set_de(word(D, E));
    registers.set_hl(word(H, L));
    registers.ix = word(IXH, IXL);
    registers.iy = word(IYH, IYL);
    registers.sp = state.get(SP) as u16;
    registers.i = byte(INTERRUPT_PAGE);
    registers.r = byte(REFRESH);
    registers.iff1 = state.get(SWITCHES[0]) != 0;
    registers.iff2 = state.get(SWITCHES[1]) != 0;
    registers.interrupt_mode = state.get(MODE) as u8;
    let second = combine_flags(state, SECOND);
    let second_a = byte(A << SECOND);
    registers.alternate_af = u16::from_be_bytes([second_a, second]);
    registers.alternate_bc = word(B << SECOND, C << SECOND);
    registers.alternate_de = word(D << SECOND, E << SECOND);
    registers.alternate_hl = word(H << SECOND, L << SECOND);
    registers.pc = ADDRESS;
    cpu.step(&mut world);

    let registers = &cpu.registers;
    let mut result = *state;
    let mut set_word = |high: u64, low: u64, value: u16| {
        let [first, second] = value.to_be_bytes();
        result.set(high, first.into());
        result.set(low, second.into());
    };
    set_word(B, C, registers.get_bc());
    set_word(D, E, registers.get_de());
    set_word(H, L, registers.get_hl());
    set_word(IXH, IXL, registers.ix);
    set_word(IYH, IYL, registers.iy);
    set_word(B << SECOND, C << SECOND, registers.alternate_bc);
    set_word(D << SECOND, E << SECOND, registers.alternate_de);
    set_word(H << SECOND, L << SECOND, registers.alternate_hl);
    for (set, pair) in
        [(0, registers.get_af()), (SECOND, registers.alternate_af)]
    {
        let [value, status] = pair.to_be_bytes();
        let is_set = |flag: u8| u64::from(status & flag != 0);
        result.set(A << set, value.into());
        result.set(CARRY << set, is_set(flags::CARRY));
        result.set(ZERO << set, is_set(flags::ZERO));
        result.set(SIGN << set, is_set(flags::SIGN));
        result.set(PARITY << set, is_set(flags::PARITY));
        let other = is_set(flags::HALF_CARRY) | is_set(flags::SUBTRACT) << 1;
        result.set(OTHER_FLAGS << set, other);
    }
    result.set(SP, registers.sp.into());
    result.set(INTERRUPT_PAGE, registers.i.into());
    // Every instruction counts R by one or two. That is not an effect.
    let count = registers.r.wrapping_sub(byte(REFRESH)) & 0x7F;
    if count > 2 {
        result.set(REFRESH, registers.r.into());
    }
    result.set(SWITCHES[0], registers.iff1.into());
    result.set(SWITCHES[1], registers.iff2.into());
    result.set(MODE, registers.interrupt_mode.into());
    // Storing what is there already changes nothing.
    let stored = std::mem::take(&mut world.stored);
    if stored
        .iter()
        .any(|(address, byte)| world.read(*address) != *byte)
    {
        result.set(MEMORY, !world.memory);
    }
    if !world.sent.is_empty() {
        result.set(PORTS, !world.ports);
    }
    Outcome {
        state: result,
        next: registers.pc,
        stored,
        sent: world.sent,
    }
}

/// Measure the effects of an instruction with the emulator.
///
/// # Arguments
/// * `code` - Its bytes.
///
/// # Returns
/// The effects.
fn measure_effects(code: &[u8]) -> Effects {
    let known = PARTS.iter().map(|(_, part)| *part);
    let known = known.filter(|part| *part != INTERRUPTS);
    let parts: Vec<u64> = known.chain(SWITCHES).chain([MODE]).collect();
    let is_switch = |part| part == MODE || SWITCHES.contains(&part);
    let name_part = |part| if is_switch(part) { INTERRUPTS } else { part };
    let (mut reads, mut changes) = (0, 0);
    for seed in 0..STATE_COUNT {
        let mut state = State([0; 64]);
        for part in &parts {
            state.set(*part, select_value(*part, seed));
        }
        let outcome = run_instruction(code, &state);
        for part in &parts {
            if outcome.state.get(*part) != state.get(*part) {
                changes |= name_part(*part);
            }
        }
        for part in &parts {
            let mut other_state = state;
            let value = select_value(*part, !seed);
            other_state.set(*part, value);
            let mut other = run_instruction(code, &other_state);
            // A part that simply stays as it was says nothing. For these
            // three, the number itself has no meaning.
            let has_stayed = outcome.state.get(*part) == state.get(*part)
                && other.state.get(*part) == value;
            if has_stayed || [MEMORY, PORTS, REFRESH].contains(part) {
                other.state.set(*part, outcome.state.get(*part));
            }
            if other != outcome {
                reads |= name_part(*part);
            }
        }
    }
    Effects { reads, changes }
}

/// Describe a set of parts.
///
/// # Arguments
/// * `parts` - The set.
///
/// # Returns
/// Their names.
fn describe_parts(parts: u64) -> String {
    let names = PARTS.iter().filter(|(_, part)| part & parts != 0);
    names.map(|(name, _)| *name).collect::<Vec<_>>().join(" ")
}

/// Build every instruction of the Z80 once.
///
/// # Returns
/// The text and the bytes of each one.
fn build_instructions() -> BTreeMap<String, Vec<u8>> {
    let mut starts: Vec<Vec<u8>> = Vec::new();
    for opcode in 0..=0xFF {
        starts.push(vec![opcode]);
        starts.push(vec![0xCB, opcode]);
        starts.push(vec![0xED, opcode]);
        for prefix in [0xDD, 0xFD] {
            starts.push(vec![prefix, opcode]);
            starts.push(vec![prefix, 0xCB, 0x85, opcode]);
        }
    }
    let mut instructions = BTreeMap::new();
    for mut bytes in starts {
        bytes.extend([0x12, 0x34, 0x56]);
        let read = |address: u16| {
            let index = usize::from(address.wrapping_sub(ADDRESS));
            bytes.get(index).copied().unwrap_or(0)
        };
        let instruction = Disassembly::decode(&read, ADDRESS);
        if !instruction.text.starts_with("DEFB") {
            instructions
                .entry(instruction.text)
                .or_insert(instruction.bytes);
        }
    }
    instructions
}

/// List the differences between the table and the emulator.
///
/// # Arguments
/// * `instruction` - The text and the bytes of an instruction.
///
/// # Returns
/// A line for each difference.
fn list_differences(instruction: &(String, Vec<u8>)) -> Vec<String> {
    let (text, code) = instruction;
    let expected = measure_effects(code);
    let found = find_effects(text).unwrap();
    [
        ("reads", found.reads, expected.reads),
        ("changes", found.changes, expected.changes),
    ]
    .into_iter()
    .filter(|(_, found, expected)| found != expected)
    .map(|(kind, found, expected)| {
        let (expected, found) =
            (describe_parts(expected), describe_parts(found));
        format!("{text} {kind} {expected}, not {found}")
    })
    .collect()
}

/// Verify the whole table with the emulator.
#[test]
fn verify_effects() {
    let instructions = build_instructions();
    assert!(instructions.len() > 1100, "{}", instructions.len());
    let instructions: Vec<_> = instructions.into_iter().collect();
    // In several threads, because this is much to calculate.
    let mut differences: Vec<String> = thread::scope(|scope| {
        let size = instructions.len().div_ceil(THREAD_COUNT);
        let threads: Vec<_> = instructions
            .chunks(size)
            .map(|chunk| {
                scope.spawn(|| {
                    chunk.iter().flat_map(list_differences).collect::<Vec<_>>()
                })
            })
            .collect();
        threads
            .into_iter()
            .flat_map(|t| t.join().unwrap())
            .collect()
    });
    let count = differences.len();
    differences.truncate(40);
    assert!(
        count == 0,
        "{count} differences:\n{}",
        differences.join("\n")
    );
}

/// Verify names that nobody has defined, small letters, and texts that are no
/// instruction.
#[test]
fn verify_texts() {
    let find = |text: &str| {
        find_effects(text).map(|effects| (effects.reads, effects.changes))
    };
    assert_eq!(find("jp nz,.loop"), Ok((ZERO, 0)));
    assert_eq!(find("LD HL,table+2"), Ok((0, H | L)));
    assert_eq!(find("ld (count),a"), Ok((A, MEMORY)));
    assert_eq!(find("SUB A,B"), find("SUB B"));
    for text in ["", "LD", "LD B", "LD BC,DE", "loop:", "ADD HL,IX", "5"] {
        assert!(find(text).is_err(), "{text}");
    }
}
