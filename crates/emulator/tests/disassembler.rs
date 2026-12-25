//! Checks the disassembler.

use std::fs;

use emulator::disassembler::Disassembly;

const TEST_FILE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../third_party/z80-tests/instruction-tests.txt"
);

/// Disassemble bytes placed at address `8000`.
///
/// # Arguments
/// * `bytes` - The machine code.
///
/// # Returns
/// The instruction.
fn disassemble_bytes(bytes: &[u8]) -> Disassembly {
    let read = |address: u16| {
        let offset = usize::from(address.wrapping_sub(0x8000));
        bytes.get(offset).copied().unwrap_or(0)
    };
    Disassembly::decode(&read, 0x8000)
}

/// Verify the text of instructions of every kind.
#[test]
fn verify_text() {
    let cases: &[(&[u8], &str)] = &[
        (&[0x00], "NOP"),
        (&[0x01, 0x34, 0x12], "LD BC,0x1234"),
        (&[0x02], "LD (BC),A"),
        (&[0x08], "EX AF,AF'"),
        (&[0x09], "ADD HL,BC"),
        (&[0x0F], "RRCA"),
        (&[0x10, 0xFE], "DJNZ 0x8000"),
        (&[0x17], "RLA"),
        (&[0x1A], "LD A,(DE)"),
        (&[0x20, 0x05], "JR NZ,0x8007"),
        (&[0x18, 0x80], "JR 0x7F82"),
        (&[0x22, 0x00, 0x5C], "LD (0x5C00),HL"),
        (&[0x27], "DAA"),
        (&[0x2A, 0x00, 0x5C], "LD HL,(0x5C00)"),
        (&[0x32, 0x00, 0x5C], "LD (0x5C00),A"),
        (&[0x33], "INC SP"),
        (&[0x35], "DEC (HL)"),
        (&[0x36, 0x0A], "LD (HL),0x0A"),
        (&[0x3F], "CCF"),
        (&[0x66], "LD H,(HL)"),
        (&[0x76], "HALT"),
        (&[0x7C], "LD A,H"),
        (&[0x86], "ADD A,(HL)"),
        (&[0x90], "SUB B"),
        (&[0x9F], "SBC A,A"),
        (&[0xAF], "XOR A"),
        (&[0xB9], "CP C"),
        (&[0xC0], "RET NZ"),
        (&[0xC2, 0x34, 0x12], "JP NZ,0x1234"),
        (&[0xC9], "RET"),
        (&[0xCD, 0x34, 0x12], "CALL 0x1234"),
        (&[0xD3, 0xFE], "OUT (0xFE),A"),
        (&[0xD9], "EXX"),
        (&[0xDB, 0xFE], "IN A,(0xFE)"),
        (&[0xE3], "EX (SP),HL"),
        (&[0xE9], "JP (HL)"),
        (&[0xEB], "EX DE,HL"),
        (&[0xEF], "RST 0x28"),
        (&[0xF5], "PUSH AF"),
        (&[0xF9], "LD SP,HL"),
        (&[0xFC, 0x34, 0x12], "CALL M,0x1234"),
        (&[0xFE, 0x20], "CP 0x20"),
        (&[0xCB, 0x06], "RLC (HL)"),
        (&[0xCB, 0x37], "SLL A"),
        (&[0xCB, 0x7E], "BIT 7,(HL)"),
        (&[0xCB, 0x80], "RES 0,B"),
        (&[0xED, 0x42], "SBC HL,BC"),
        (&[0xED, 0x43, 0x34, 0x12], "LD (0x1234),BC"),
        (&[0xED, 0x44], "NEG"),
        (&[0xED, 0x45], "RETN"),
        (&[0xED, 0x4D], "RETI"),
        (&[0xED, 0x56], "IM 1"),
        (&[0xED, 0x57], "LD A,I"),
        (&[0xED, 0x67], "RRD"),
        (&[0xED, 0x70], "IN F,(C)"),
        (&[0xED, 0x71], "OUT (C),0"),
        (&[0xED, 0x78], "IN A,(C)"),
        (&[0xED, 0x7B, 0x34, 0x12], "LD SP,(0x1234)"),
        (&[0xED, 0xA3], "OUTI"),
        (&[0xED, 0xB0], "LDIR"),
        (&[0xED, 0xB3], "OTIR"),
        (&[0xED, 0xBB], "OTDR"),
        (&[0xED, 0xA9], "CPD"),
        (&[0xED, 0x00], "DEFB 0xED,0x00"),
        (&[0xDD, 0x21, 0x34, 0x12], "LD IX,0x1234"),
        (&[0xDD, 0x29], "ADD IX,IX"),
        (&[0xDD, 0x36, 0xFB, 0x0A], "LD (IX-0x05),0x0A"),
        (&[0xDD, 0x66, 0x05], "LD H,(IX+0x05)"),
        (&[0xDD, 0x7C], "LD A,IXH"),
        (&[0xDD, 0xE9], "JP (IX)"),
        (&[0xDD, 0xEB], "EX DE,HL"),
        (&[0xFD, 0x34, 0x80], "INC (IY-0x80)"),
        (&[0xFD, 0xCB, 0x01, 0xCE], "SET 1,(IY+0x01)"),
        (&[0xFD, 0xCB, 0x01, 0xC8], "SET 1,(IY+0x01),B"),
        (&[0xFD, 0xCB, 0x01, 0x48], "BIT 1,(IY+0x01)"),
        (&[0xDD, 0xFD], "DEFB 0xDD"),
    ];
    for (bytes, expected) in cases {
        let instruction = disassemble_bytes(bytes);
        assert_eq!(instruction.text, *expected, "{bytes:02X?}");
        let length = if *expected == "DEFB 0xDD" {
            1
        } else {
            bytes.len()
        };
        assert_eq!(instruction.bytes.len(), length, "{expected}");
    }
}

/// Verify the length of every instruction with independent test cases.
#[test]
fn verify_length() {
    let text = fs::read_to_string(TEST_FILE).expect("test file");
    let mut count = 0;
    for line in text.lines() {
        let fields: Vec<&str> = line.split(';').collect();
        let get_pc = |field: &str| -> u16 {
            field.split(' ').next().unwrap().parse().unwrap()
        };
        let start = get_pc(fields[1]);
        let memory: std::collections::HashMap<u16, u8> = fields[2]
            .split_whitespace()
            .map(|entry| {
                let (address, value) = entry.split_once(':').unwrap();
                (address.parse().unwrap(), value.parse().unwrap())
            })
            .collect();
        let read = |address| memory.get(&address).copied().unwrap_or(0);
        let instruction = Disassembly::decode(&read, start);
        let is_branch = ["J", "CALL", "RET", "RST", "DJNZ"]
            .iter()
            .any(|name| instruction.text.starts_with(name));
        let is_repeated = instruction.text.len() == 4
            && instruction.text.ends_with('R')
            && instruction.bytes[0] == 0xED;
        if !is_branch && !is_repeated {
            assert_eq!(instruction.get_end(), get_pc(fields[3]), "{line}");
            count += 1;
        }
    }
    assert!(count > 14_000, "only {count} cases compared");
}
