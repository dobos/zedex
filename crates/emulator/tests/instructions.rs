//! Checks every opcode against independently produced test cases.
//!
//! See `third_party/README.md` for the format of the test file.

use std::fs;

use emulator::bus::Bus;
use emulator::cpu::{Cpu, Registers};

const TEST_FILE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../third_party/z80-tests/instruction-tests.txt"
);

/// Marks a T-state whose bus address is not compared.
const REFRESH: u32 = u32::MAX;

/// A recording bus notes the address on the bus in every T-state.
#[derive(Default)]
struct RecordingBus {
    memory: std::collections::HashMap<u16, u8>,
    addresses: Vec<u32>,
    input: Vec<(u16, u8)>,
    output: Vec<(u16, u8)>,
}

impl RecordingBus {
    /// Record an address for a number of T-states.
    ///
    /// # Arguments
    /// * `address` - Address on the bus.
    /// * `cycles` - Number of T-states.
    fn record_address(&mut self, address: u16, cycles: usize) {
        let end = self.addresses.len() + cycles;
        self.addresses.resize(end, address.into());
    }
}

impl Bus for RecordingBus {
    fn fetch_opcode(&mut self, address: u16) -> u8 {
        self.record_address(address, 2);
        self.addresses.extend([REFRESH, REFRESH]);
        self.memory.get(&address).copied().unwrap_or(0)
    }

    fn read_memory(&mut self, address: u16) -> u8 {
        self.record_address(address, 3);
        self.memory.get(&address).copied().unwrap_or(0)
    }

    fn write_memory(&mut self, address: u16, value: u8) {
        self.record_address(address, 3);
        self.memory.insert(address, value);
    }

    fn read_port(&mut self, port: u16) -> u8 {
        self.record_address(port, 4);
        assert!(!self.input.is_empty(), "unexpected port read");
        let (expected_port, value) = self.input.remove(0);
        assert_eq!(port, expected_port, "port read");
        value
    }

    fn write_port(&mut self, port: u16, value: u8) {
        self.record_address(port, 4);
        self.output.push((port, value));
    }

    fn wait(&mut self, address: u16, cycles: u32) {
        self.record_address(address, cycles as usize);
    }
}

/// Parse decimal numbers separated by spaces.
///
/// # Arguments
/// * `text` - Text to parse.
///
/// # Returns
/// The numbers.
fn parse_numbers(text: &str) -> Vec<u16> {
    text.split_whitespace()
        .map(|word| word.parse().expect("number"))
        .collect()
}

/// Parse entries of the form `address:value`.
///
/// # Arguments
/// * `text` - Text to parse.
///
/// # Returns
/// The pairs of address and value.
fn parse_memory(text: &str) -> Vec<(u16, u8)> {
    text.split_whitespace()
        .map(|word| {
            let mut parts = word.split(':');
            let address = parts.next().expect("address");
            let value = parts.next().expect("value");
            (address.parse().unwrap(), value.parse().unwrap())
        })
        .collect()
}

/// Build registers from the fields of a test case.
///
/// # Arguments
/// * `values` - Fields in the order used by the test file.
///
/// # Returns
/// The registers.
fn build_registers(values: &[u16]) -> Registers {
    let byte = |index: usize| values[index] as u8;
    Registers {
        pc: values[0],
        sp: values[1],
        a: byte(2),
        b: byte(3),
        c: byte(4),
        d: byte(5),
        e: byte(6),
        f: byte(7),
        h: byte(8),
        l: byte(9),
        i: byte(10),
        r: byte(11),
        memptr: values[12],
        ix: values[13],
        iy: values[14],
        alternate_af: values[15],
        alternate_bc: values[16],
        alternate_de: values[17],
        alternate_hl: values[18],
        interrupt_mode: byte(19),
        iff1: values[21] != 0,
        iff2: values[22] != 0,
    }
}

/// Run one test case.
///
/// # Arguments
/// * `line` - Line of the test file.
///
/// # Returns
/// A description of the first difference, or nothing if there is none.
fn find_difference(line: &str) -> Option<String> {
    let fields: Vec<&str> = line.split(';').collect();
    let initial = parse_numbers(fields[1]);
    let mut bus = RecordingBus::default();
    bus.memory.extend(parse_memory(fields[2]));
    let mut expected_output = Vec::new();
    for entry in fields[6].split_whitespace() {
        let pair = parse_memory(entry)[0];
        if entry.ends_with('r') {
            bus.input.push(pair);
        } else {
            expected_output.push(pair);
        }
    }
    let mut cpu = Cpu::new();
    cpu.registers = build_registers(&initial);
    cpu.set_previous_flags(initial[20] as u8);
    cpu.step(&mut bus);

    let expected = build_registers(&parse_numbers(fields[3]));
    if cpu.registers != expected {
        return Some(format!("{:?}\nexpected {expected:?}", cpu.registers));
    }
    for (address, value) in parse_memory(fields[4]) {
        let actual = bus.memory.get(&address).copied().unwrap_or(0);
        if actual != value {
            return Some(format!("memory {address}: {actual}, not {value}"));
        }
    }
    if bus.output != expected_output || !bus.input.is_empty() {
        return Some("port accesses differ".to_string());
    }
    let addresses = parse_numbers(fields[5]);
    let is_same = bus.addresses.len() == addresses.len()
        && bus
            .addresses
            .iter()
            .zip(&addresses)
            .all(|(&actual, &value)| {
                actual == REFRESH || actual == value.into()
            });
    if !is_same {
        let actual = bus.addresses;
        return Some(format!("bus {actual:?}\nexpected {addresses:?}"));
    }
    None
}

/// Verify registers, memory, ports and timing of every opcode.
#[test]
fn verify_all_opcodes() {
    let text = fs::read_to_string(TEST_FILE).expect("test file");
    let mut failures = Vec::new();
    for line in text.lines() {
        if let Some(difference) = find_difference(line) {
            let name = line.split(';').next().unwrap();
            failures.push(format!("{name}: {difference}"));
        }
    }
    assert!(text.lines().count() > 10_000, "test file is incomplete");
    assert!(
        failures.is_empty(),
        "{} cases failed, first ones:\n{}",
        failures.len(),
        failures[..failures.len().min(8)].join("\n")
    );
}
