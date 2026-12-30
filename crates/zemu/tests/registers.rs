//! Tests of the list of registers from which a debugger shows them.

use std::collections::BTreeSet;

use zemu::debugger::registers::{
    Register, RegisterKind, find_register, read_register,
};
use zemu::target::{
    Cpu, REGISTER_GROUPS, REGISTER_LINES, REGISTERS, Registers, STACK_POINTERS,
    describe_interrupts, get_frame_pointer,
};

/// List the registers that do not consist of others.
///
/// # Returns
/// The registers.
fn list_single_registers() -> Vec<&'static Register> {
    let is_single =
        |register: &&Register| !matches!(register.kind, RegisterKind::Pair(_));
    REGISTERS.iter().filter(is_single).collect()
}

/// Verify that each name leads to the register that it means.
#[test]
fn verify_meaning() {
    let registers = Registers {
        a: 1,
        f: 2,
        b: 3,
        c: 4,
        d: 5,
        e: 6,
        h: 7,
        l: 8,
        alternate_af: 0x1009,
        alternate_bc: 0x100A,
        alternate_de: 0x100B,
        alternate_hl: 0x100C,
        ix: 0x100D,
        iy: 0x100E,
        sp: 0x100F,
        pc: 0x1010,
        i: 0x11,
        r: 0x12,
        memptr: 0x1013,
        iff1: true,
        iff2: false,
        interrupt_mode: 2,
    };
    let list = [
        ("af", 0x0102),
        ("bc", 0x0304),
        ("de", 0x0506),
        ("hl", 0x0708),
        ("ix", 0x100D),
        ("iy", 0x100E),
        ("sp", 0x100F),
        ("pc", 0x1010),
        ("af'", 0x1009),
        ("bc'", 0x100A),
        ("de'", 0x100B),
        ("hl'", 0x100C),
        ("a", 1),
        ("f", 2),
        ("b", 3),
        ("c", 4),
        ("d", 5),
        ("e", 6),
        ("h", 7),
        ("l", 8),
        ("i", 0x11),
        ("r", 0x12),
        ("im", 2),
        ("iff1", 1),
        ("iff2", 0),
        ("memptr", 0x1013),
    ];
    let shown = REGISTERS.map(|entry| (entry.name, entry.read(&registers)));
    assert_eq!(shown, list);
    assert_eq!(read_register(&registers, "HL'"), Some(0x100C));
    assert_eq!(read_register(&registers, "xy"), None);
    assert_eq!(get_frame_pointer(&registers), 0x100D);
    assert_eq!(describe_interrupts(&registers), "interrupts on, mode 2");
}

/// Verify that changing a register changes this one and no other.
#[test]
fn verify_changes() {
    for changed in list_single_registers() {
        let mut cpu = Cpu::default();
        let before = cpu.registers.clone();
        for value in [changed.get_maximum(), 0, 1] {
            assert!(changed.write(&mut cpu, value), "{}", changed.name);
            assert_eq!(changed.read(&cpu.registers), value, "{}", changed.name);
        }
        let others = list_single_registers();
        for other in others.iter().filter(|other| other.name != changed.name) {
            let value = other.read(&cpu.registers);
            let names = (changed.name, other.name);
            assert_eq!(value, other.read(&before), "{names:?}");
        }
    }
}

/// Verify the largest values that registers can hold.
#[test]
fn verify_limits() {
    let mut cpu = Cpu::default();
    for (name, maximum) in [
        ("a", 0xFF),
        ("f", 0xFF),
        ("r", 0xFF),
        ("im", 2),
        ("iff2", 1),
    ] {
        let register = find_register(name).unwrap();
        assert_eq!(register.get_maximum(), maximum, "{name}");
        assert!(register.write(&mut cpu, maximum));
        assert!(!register.write(&mut cpu, maximum + 1));
        assert_eq!(register.read(&cpu.registers), maximum);
    }
    for name in ["hl", "ix", "pc", "af'"] {
        assert_eq!(find_register(name).unwrap().get_maximum(), 0xFFFF);
    }
}

/// Verify that a processor that waits goes on at a new address.
#[test]
fn verify_restart() {
    let mut cpu = Cpu::default();
    cpu.is_halted = true;
    assert!(find_register("hl").unwrap().write(&mut cpu, 0x8000));
    assert!(cpu.is_halted);
    assert!(find_register("pc").unwrap().write(&mut cpu, 0x8000));
    assert!(!cpu.is_halted);
}

/// Verify that a pair consists of the two registers that it names.
#[test]
fn verify_pairs() {
    let mut count = 0;
    for register in &REGISTERS {
        let RegisterKind::Pair(names) = register.kind else {
            continue;
        };
        let mut cpu = Cpu::default();
        assert!(register.write(&mut cpu, 0x1234));
        let parts =
            names.iter().map(|name| read_register(&cpu.registers, name));
        let parts: Vec<Option<u16>> = parts.collect();
        assert_eq!(parts, [Some(0x12), Some(0x34)], "{}", register.name);
        count += 1;
    }
    assert_eq!(count, 4);
}

/// Verify that each flag has a bit of its own, the highest one first.
#[test]
fn verify_flags() {
    let register = find_register("f").unwrap();
    let RegisterKind::Flags(flags) = register.kind else {
        panic!("F has no flags");
    };
    let list: Vec<(&str, u8)> =
        flags.iter().map(|flag| (flag.name, flag.bit)).collect();
    assert_eq!(
        list,
        [
            ("S", 128),
            ("Z", 64),
            ("H", 16),
            ("P", 4),
            ("N", 2),
            ("C", 1)
        ]
    );
    assert!(flags[1].is_set(0x40) && !flags[1].is_set(0xBF));
}

/// Verify that the views only name registers that exist, and each only once.
#[test]
fn verify_views() {
    let names: BTreeSet<&str> = REGISTERS.iter().map(|it| it.name).collect();
    assert_eq!(names.len(), REGISTERS.len());
    let groups = REGISTER_GROUPS.iter().flat_map(|group| group.names);
    let lines = REGISTER_LINES.iter().copied().flatten();
    let views: [Vec<&str>; 3] = [
        groups.copied().collect(),
        lines.copied().collect(),
        STACK_POINTERS.to_vec(),
    ];
    for view in views {
        let shown: BTreeSet<&str> = view.iter().copied().collect();
        assert_eq!(shown.len(), view.len());
        assert!(shown.is_subset(&names), "{view:?}");
    }
}
