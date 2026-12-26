//! What can stand at the end of a command that is not finished.
//!
//! All of this comes from the arguments in the help text, such as
//! `[ADDRESS] [COUNT] [--raw]`: words in capitals stand for something else,
//! and all others are entered as they are.

use emulator::debugger::register_access::REGISTER_NAMES;
use emulator::debugger::{Debugger, Tool};
use emulator::keyboard::Key;
use terminal::completion::Completion;

use super::commands::COMMANDS;

/// Start of the words that are options.
const OPTION_START: &str = "--";
/// Start of the name of a register whose value is used.
const REGISTER_START: char = '$';
/// End of an argument that can be repeated.
const REPETITION_MARK: &str = "...";

/// A usage describes one way to write the arguments of a command.
struct Usage<'a> {
    /// Possible words for each argument.
    slots: Vec<Vec<&'a str>>,
    /// Options, which can be anywhere.
    options: Vec<&'a str>,
    /// True if the last argument can be repeated.
    is_repeating: bool,
}

impl<'a> Usage<'a> {
    /// Parse the arguments in a help text.
    ///
    /// # Arguments
    /// * `text` - The arguments. Brackets, for those that can be left out,
    ///   are ignored.
    ///
    /// # Returns
    /// The usage.
    fn parse(text: &'a str) -> Self {
        let mut usage = Self {
            slots: Vec::new(),
            options: Vec::new(),
            is_repeating: text.contains(REPETITION_MARK),
        };
        for word in text.split_whitespace() {
            let choices: Vec<&str> = word
                .split('|')
                .map(|choice| choice.trim_matches(['[', ']', '.']))
                .collect();
            match choices.as_slice() {
                [option] if option.starts_with(OPTION_START) => {
                    usage.options.push(option);
                }
                _ => usage.slots.push(choices),
            }
        }
        usage
    }

    /// Get the possible words for an argument.
    ///
    /// # Arguments
    /// * `index` - Number of the argument, from 0 and without options.
    ///
    /// # Returns
    /// The words as in the help text, or nothing behind the last argument.
    fn get_slot(&self, index: usize) -> Option<&[&'a str]> {
        let last = self.slots.len().checked_sub(1)?;
        let index = if self.is_repeating {
            index.min(last)
        } else {
            index
        };
        self.slots.get(index).map(Vec::as_slice)
    }
}

/// Complete a command, except for the names of files.
///
/// # Arguments
/// * `debugger` - The debugger, for the names that it knows.
/// * `tools` - Commands that the machine adds.
/// * `line` - What the user has typed so far.
///
/// # Returns
/// The possible words in alphabetical order.
pub fn complete_command(
    debugger: &Debugger,
    tools: &[Box<dyn Tool>],
    line: &str,
) -> Completion {
    let mut words = split_words(line);
    // The last word is unfinished; it is empty behind a space.
    let (start, _) = words.pop().unwrap_or((line.len(), ""));
    let Some((_, name)) = words.first() else {
        let names = COMMANDS.iter().map(|command| command.name);
        let names = names.chain(tools.iter().map(|tool| tool.get_name()));
        return Completion {
            start,
            words: select_words(names, &line[start..]),
            has_files: false,
        };
    };
    let command = COMMANDS
        .iter()
        .find(|command| command.name == *name || command.short == *name);
    let tool = tools.iter().find(|tool| tool.get_name() == *name);
    let (usages, is_text) = match (command, tool) {
        (Some(command), _) => (vec![command.arguments], false),
        (None, Some(tool)) => (tool.list_usages(), tool.is_taking_text()),
        (None, None) => (Vec::new(), false),
    };
    let mut completion = Completion {
        start,
        ..Completion::default()
    };
    for usage in usages {
        let usage = Usage::parse(usage);
        complete_usage(
            debugger,
            &usage,
            line,
            &words[1..],
            is_text,
            &mut completion,
        );
    }
    // All words together decide whether upper and lower case matter.
    let partial = &line[completion.start..];
    completion.words = select_words(completion.words, partial);
    completion.words.dedup();
    completion
}

/// Add the words that one usage of a command allows, however they begin.
///
/// # Arguments
/// * `debugger` - The debugger.
/// * `usage` - The usage.
/// * `line` - The whole line.
/// * `words` - Finished words behind the command, with their offsets.
/// * `is_text` - True if the last argument can contain spaces.
/// * `completion` - Receives the words. If a file name with spaces is
///   unfinished, its start changes.
fn complete_usage(
    debugger: &Debugger,
    usage: &Usage,
    line: &str,
    words: &[(usize, &str)],
    is_text: bool,
    completion: &mut Completion,
) {
    let mut index = 0;
    for (start, word) in words {
        if usage.options.contains(word) {
            continue;
        }
        let Some(slot) = usage.get_slot(index) else {
            return;
        };
        if is_text && slot.contains(&"FILE") {
            completion.start = *start;
            completion.has_files = true;
            return;
        }
        if slot.iter().all(|choice| is_literal(choice)) && !slot.contains(word)
        {
            return;
        }
        index += 1;
    }
    let partial = &line[completion.start..];
    let slot = usage.get_slot(index).unwrap_or_default();
    // Options follow a subcommand and do not replace it.
    let is_subcommand =
        !slot.is_empty() && slot.iter().all(|choice| is_literal(choice));
    let unused_options = usage.options.iter().filter(|option| {
        !is_subcommand && words.iter().all(|(_, word)| word != *option)
    });
    completion
        .words
        .extend(collect_words(unused_options.copied()));
    for choice in slot {
        if *choice == "FILE" {
            completion.has_files = true;
        }
        let words = list_values(debugger, choice, partial);
        completion.words.extend(words);
    }
}

/// Check whether a word in a help text is entered as it is.
///
/// # Arguments
/// * `word` - The word.
///
/// # Returns
/// False if it stands for something else, such as `ADDRESS`.
fn is_literal(word: &str) -> bool {
    word.contains(|character: char| character.is_ascii_lowercase())
}

/// List what can be entered for a word of a help text.
///
/// # Arguments
/// * `debugger` - The debugger.
/// * `choice` - The word in the help text.
/// * `partial` - What the user has typed of this word.
///
/// # Returns
/// The words, however they begin. Registers whose value is used are only
/// among them if the user has begun with `$`, and local labels such as
/// `main.next` if there is a dot; there are too many of them.
fn list_values(
    debugger: &Debugger,
    choice: &str,
    partial: &str,
) -> Vec<String> {
    let symbols = &debugger.symbols;
    let machine = debugger.get_machine();
    if is_literal(choice) {
        return collect_words([choice]);
    }
    let is_number =
        ["ADDRESS", "VALUE", "COUNT", "SIZE", "BYTE"].contains(&choice);
    if is_number && partial.starts_with(REGISTER_START) {
        let names =
            REGISTER_NAMES.map(|name| format!("{REGISTER_START}{name}"));
        return collect_words(names);
    }
    let is_wanted = |name: &&str| partial.contains('.') || !name.contains('.');
    match choice {
        "ADDRESS" => collect_words(
            symbols.list_address_names().into_iter().filter(is_wanted),
        ),
        "VALUE" | "NAME" => {
            let tables = symbols.list_names().into_iter();
            let names =
                tables.flat_map(|(_, names)| names).map(|(name, _)| name);
            collect_words(names.filter(is_wanted))
        }
        "FILE:LINE" => {
            let names = symbols.list_source_names().into_iter();
            collect_words(names.map(|name| format!("{name}:")))
        }
        "REGISTER" => collect_words(REGISTER_NAMES),
        "KEY" => {
            let has_key = |name: &String| {
                Key::from_name(name).is_some_and(|key| machine.has_key(key))
            };
            collect_words(Key::list_names().into_iter().filter(has_key))
        }
        "DEVICE.AREA" => {
            let devices = machine.get_devices().iter();
            let names = devices.flat_map(|device| {
                let areas = device.list_memory_areas().into_iter();
                areas.map(|area| format!("{}.{}", device.get_name(), area.name))
            });
            collect_words(names)
        }
        _ => Vec::new(),
    }
}

/// Collect words as texts of their own.
///
/// # Arguments
/// * `words` - The words.
///
/// # Returns
/// The texts.
fn collect_words(
    words: impl IntoIterator<Item = impl Into<String>>,
) -> Vec<String> {
    words.into_iter().map(Into::into).collect()
}

/// Select the words that begin with a text.
///
/// # Arguments
/// * `words` - The words.
/// * `partial` - The text.
///
/// # Returns
/// The words. If there are none, upper and lower case are taken as the same.
fn select_words(
    words: impl IntoIterator<Item = impl Into<String>>,
    partial: &str,
) -> Vec<String> {
    let mut words = collect_words(words);
    if words.iter().any(|word| word.starts_with(partial)) {
        words.retain(|word| word.starts_with(partial));
    } else {
        words.retain(|word| {
            word.get(..partial.len())
                .is_some_and(|start| start.eq_ignore_ascii_case(partial))
        });
    }
    words.sort();
    words
}

/// Split a line into words.
///
/// # Arguments
/// * `line` - The line.
///
/// # Returns
/// The words with their offsets. The last one is empty if the line is empty
/// or ends with a space.
fn split_words(line: &str) -> Vec<(usize, &str)> {
    let mut words = Vec::new();
    let mut start = 0;
    for word in line.split(char::is_whitespace) {
        if !word.is_empty() || start == line.len() {
            words.push((start, word));
        }
        // Go on behind the word and the space.
        let end = start + word.len();
        let space = line[end..].chars().next().map_or(0, char::len_utf8);
        start = end + space;
    }
    words
}

#[cfg(test)]
mod tests {
    use emulator::debugger::ToolError;
    use emulator::debugger::symbols::SymbolTable;
    use emulator::devices::MemoryBlock;
    use emulator::machine::Machine;

    use super::*;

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
        let memory = MemoryBlock::create_ram("ram", 0, 0x10000).unwrap();
        machine.add_device(memory);
        let mut debugger = Debugger::new(machine);
        let names = "zasm-debug 1\nlabel 8000 main\nlabel 8003 main.next\n\
                     label 8010 make\nexternal 0D6B CLS\nconstant 7 WHITE\n\
                     constant 22528 ATTRIBUTES\nfile 1 src/zoo.asm\n\
                     code 8000 1 1 3\n";
        let table = SymbolTable::from_text(names).unwrap();
        debugger.symbols.add_table("test", table);
        let completion =
            complete_command(&debugger, &[Box::new(TestTool)], line);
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
            ("break main ", 11, ""),
            ("delete a", 7, "all"),
            ("set h", 4, "h hl hl'"),
            ("set hl WH", 7, "WHITE"),
            ("dump r", 5, "ram.contents"),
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
}
