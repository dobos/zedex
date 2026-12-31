//! Tests of the module `completion`.

use super::*;
use crate::debug::ToolError;
use crate::debug::symbols::SymbolTable;
use crate::machine::Machine;
use crate::memory::Memory;

/// A command with subcommands whose files can have spaces in their names.
struct TestTool;

impl Tool for TestTool {
    fn get_name(&self) -> &str {
        "disk"
    }

    fn get_arguments(&self) -> &str {
        "[COMMAND]"
    }

    fn list_usages(&self) -> Vec<&str> {
        vec!["eject", "insert [--new] [--old] FILE"]
    }

    fn get_summary(&self) -> &str {
        "test"
    }

    fn is_taking_text(&self) -> bool {
        true
    }

    fn run(
        &mut self,
        _debugger: &mut Debugger,
        _arguments: &[&str],
        _is_pausing: &mut dyn FnMut() -> bool,
    ) -> Result<String, ToolError> {
        Ok(String::new())
    }
}

/// Complete a line for a machine with memory, some names and a tool.
///
/// # Arguments
/// * `line` - The line.
///
/// # Returns
/// Start and words, and whether files are possible.
fn complete(line: &str) -> (usize, String, bool) {
    let mut machine = Machine::new(1_000_000);
    let memory = Memory::create_ram("ram", 0x10000);
    machine.add_memory_at(0, memory).unwrap();
    let mut debugger = Debugger::new(machine);
    let names = "zasm-debug 1\nlabel 8000 main\nlabel 8003 main.next\n\
                 label 8010 make\nexternal 0D6B CLS\nconstant 7 WHITE\n\
                 constant 22528 ATTRIBUTES\nfile 1 src/zoo.asm\n\
                 code 8000 1 1 3\ntype 0 u8\n\
                 variable 0000 5 0 frame -1 round\n\
                 variable 0005 5 0 frame -1 row\n\
                 variable 0000 10000 0 address 9000 rounds\n";
    let table = SymbolTable::from_text(names).unwrap();
    debugger.symbols.add_table("test", table, None);
    let completion = complete_command(&debugger, &[Box::new(TestTool)], line);
    let words = completion.words.join(" ");
    (completion.start, words, completion.has_files)
}

/// Verify the words for all kinds of arguments.
#[test]
fn verify_words() {
    for (line, start, words) in [
        ("br", 0, "break"),
        ("di", 0, "disassemble disk"),
        ("  sy", 2, "symbols"),
        ("foo ", 4, ""),
        ("break ma", 6, "main make"),
        ("b main.", 2, "main.next"),
        ("break cl", 6, "CLS"),
        ("break W", 6, ""),
        ("break ", 6, "ATTRIBUTES CLS main make zoo.asm:"),
        ("break z", 6, "zoo.asm:"),
        ("list zoo.asm:3", 5, ""),
        ("break main ", 11, "if"),
        ("break main if ma", 14, "main make"),
        ("break main if r", 14, "ram: ram@"),
        ("delete a", 7, "all"),
        ("set h", 4, "h hl hl'"),
        ("set hl WH", 7, "WHITE"),
        ("dump r", 5, "ram: ram@"),
        ("dump $h", 5, "$h $hl $hl'"),
        ("step $i", 5, "$i $iff1 $iff2 $im $ix $iy"),
        ("calls ", 6, "--raw"),
        ("disassemble main --", 17, "--raw"),
        ("disassemble --raw ma", 18, "main make"),
        ("symbols --list W", 15, "WHITE"),
        ("disk ", 5, "eject insert"),
        ("disk insert --o", 12, "--old"),
        ("disk eject ", 11, ""),
        ("type ma", 5, ""),
        ("print ro", 6, "round rounds"),
    ] {
        let (actual_start, actual_words, has_files) = complete(line);
        assert_eq!(actual_words, words, "{line}");
        assert_eq!(actual_start, start, "{line}");
        assert!(!has_files || line.contains("insert"), "{line}");
    }
}

/// Verify where files are possible, also with spaces in their names.
#[test]
fn verify_files() {
    for (line, start) in [
        ("load a", 5),
        ("symbols ", 8),
        ("disk insert ", 12),
        ("disk insert my ga", 12),
        ("disk insert --new my ga", 18),
    ] {
        let (actual_start, _, has_files) = complete(line);
        assert!(has_files, "{line}");
        assert_eq!(actual_start, start, "{line}");
    }
    assert!(!complete("load a.bin ma").2);
    assert_eq!(complete("load a.bin ma").1, "main make");
    assert_eq!(complete("disk insert --new ").1, "--old");
}
