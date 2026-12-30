//! Random programs with texts, calculated in three ways.
//!
//! Each statement is written in ZC and carried out in Rust at the same time.
//! Then the program runs in the interpreter, and on the emulator with both
//! versions of `import <strings.zc>`. In the end, all texts must be the same.
//! Many of them are cut off, as the variables are small, and many are made from
//! themselves. Numbers in `$"..."` that do not fit become stars.
//!
//! The programs are the same each time. For more of them:
//!
//! ```text
//! ZEDEX_RANDOM_PROGRAMS=2000 cargo test -p zcc --test strings
//! ```

#[path = "random/numbers.rs"]
mod numbers;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::{env, fs};

use assembler::assembler::assemble;
use emulator::cpu::Cpu;
use emulator::flat_memory::FlatMemory;
use zcc::checker::Checker;
use zcc::directives::Definitions;
use zcc::intermediate::NumberType;
use zcc::interpreter::{Memory, run_call};
use zcc::libraries::list_directories;
use zcc::lowering::{Translation, translate_program};
use zcc::program::Program;
use zcc::target::write_program;

use numbers::RandomSource;

/// Where the code begins, as the programs say.
const START: u16 = 0x4000;
/// Where the stack begins, with the return address.
const STACK: u16 = 0x3000;
/// Where a program comes back to.
const RETURN_ADDRESS: u16 = 0x1000;
/// How many instructions a program can have.
const MAXIMUM_STEPS: usize = 5_000_000;
/// How many functions a program has.
const FUNCTION_COUNT: usize = 6;
/// How many statements each of them has. With more, the hidden places would
/// not fit into a frame.
const STATEMENT_COUNT: i64 = 3;

/// The variables outside of functions: how they are written, the variable, how
/// many bytes are in front of the text, and its size.
const PLACES: [(&str, &str, usize, usize); 8] = [
    ("g0", "g0", 0, 7),
    ("g1", "g1", 0, 12),
    ("g2", "g2", 0, 1),
    ("g3", "g3", 0, 2),
    ("rows[0]", "rows", 0, 5),
    ("rows[1]", "rows", 5, 5),
    ("entry.first", "entry", 1, 6),
    ("entry.last", "entry", 7, 9),
];

/// What stands around the text of a value while its place is not known. There,
/// it becomes stars if it does not fit.
const VALUE_MARKS: [char; 2] = ['\u{1}', '\u{2}'];

/// The global numbers, with some of the values that they can have.
const NUMBERS: [(&str, &str, [i64; 6]); 4] = [
    ("u8", "b0", [0, 9, 10, 99, 100, 255]),
    ("i8", "b1", [0, 7, -1, -10, 127, -128]),
    ("u16", "w0", [0, 10, 909, 1000, 10_000, 65_535]),
    ("i16", "w1", [5, -9, 100, -1000, 32_767, -32_768]),
];

/// What each program begins with.
const HEAD: &str = r#"
#pragma warning(C1010, off)
import <strings.zc>;
section TEST { start = 0x4000; size = 0x8000; default; }
str[7] g0 = "abc";
str[12] g1 = "defghijk";
str[1] g2; struct Entry { u8 n; str[6] first; str[9] last; }
str[2] g3 = "l";
str[2][5] rows = { "mn", "opqr" };
Entry entry = { 1, "st", "uvwxyz" };
const str TITLE = "Dr. ";
const str[2] TITLES = { "Sir ", "" };
str[10] wrap(const str text) { return "<" + text + '>'; }
str[8] mix(const str text) { return "(" + text + g0; }
str[6] again() { return wrap(g0); }
str[14] longer(const str text) { return wrap(text); }
void fill(str text) { text = wrap(g1); }
str[9] name(const Entry* p) { return p->last + p->first; }
const str pick(u8 i, const str a, const str b) { return i == 0 ? a : b; }
void change(str text, const str other) {
    text += other;
    text = (str[11])(other + '=' + text);
}
void make(out str text, const str other) { text = other; text += '.'; }
"#;

/// An answer is a text in ZC with its characters.
#[derive(Clone)]
struct Answer {
    zc: String,
    /// With marks around values.
    text: String,
    /// Whether it is a `char`.
    is_character: bool,
    /// How many of the characters are known when compiling.
    constants: usize,
}

impl Answer {
    /// Build a text.
    ///
    /// # Arguments
    /// * `zc` - How it is written.
    /// * `text` - Its characters.
    ///
    /// # Returns
    /// The answer.
    fn new(zc: impl Into<String>, text: impl Into<String>) -> Self {
        let (zc, text) = (zc.into(), text.into());
        let is_constant = zc.starts_with(['"', '\'']);
        Self {
            constants: if is_constant { text.len() } else { 0 },
            zc,
            text,
            is_character: false,
        }
    }
}

/// Cut off what does not fit.
///
/// # Arguments
/// * `text` - The characters.
/// * `size` - How many bytes there are, one of them for the 0.
///
/// # Returns
/// The characters that fit, without marks. A value that does not fit as a
/// whole becomes stars.
fn remove_rest(text: &str, size: usize) -> String {
    let mut found = String::new();
    let mut characters = text.chars();
    while let Some(character) = characters.next() {
        let left = size - 1 - found.len();
        if character == VALUE_MARKS[0] {
            let value = characters.by_ref();
            let value = value.take_while(|c| *c != VALUE_MARKS[1]);
            let value = value.collect::<String>();
            if value.len() > left {
                return found + &"*".repeat(left);
            }
            found += &value;
        } else if left == 0 {
            break;
        } else {
            found.push(character);
        }
    }
    found
}

/// A place is a variable that can be written.
#[derive(Clone)]
struct Place {
    zc: String,
    size: usize,
    text: String,
}

/// A writer writes a program and carries it out.
struct Writer {
    random: RandomSource,
    /// The variables that can be used, the global ones first.
    places: Vec<Place>,
    /// What the parameters `i` and `c` of the function have.
    index: usize,
    character: char,
    /// The values of the global numbers.
    numbers: Vec<i64>,
    zc: String,
}

impl Writer {
    /// Create a text.
    ///
    /// # Returns
    /// Up to six letters.
    fn create_text(&mut self) -> String {
        let count = self.random.select_number(0, 6);
        let letters = (0..count).map(|_| {
            char::from(self.random.select_number(b'A'.into(), 90) as u8)
        });
        letters.collect()
    }

    /// Select something whose address can travel without a copy.
    ///
    /// # Arguments
    /// * `without` - A place that must not be used, if there is one.
    ///
    /// # Returns
    /// A variable or a constant text.
    fn select_text(&mut self, without: Option<usize>) -> Answer {
        let place = self.random.select_number(0, self.places.len() as i64 - 1);
        if self.random.is_chosen(70) && without != Some(place as usize) {
            let place = &self.places[place as usize];
            let mut zc = place.zc.clone();
            if zc == format!("rows[{}]", self.index)
                && self.random.is_chosen(50)
            {
                zc = "rows[i]".to_string();
            }
            return Answer::new(zc, place.text.clone());
        }
        match self.random.select_number(0, 3) {
            0 => Answer::new("TITLE", "Dr. "),
            1 => Answer::new("TITLES[i]", ["Sir ", ""][self.index]),
            _ => {
                let text = self.create_text();
                Answer::new(format!("\"{text}\""), text)
            }
        }
    }

    /// Build a text with values.
    ///
    /// # Returns
    /// The text. At most 5 of its characters are known when compiling.
    fn build_joined(&mut self) -> Answer {
        let mut answer = Answer::new("$\"", "");
        for _ in 0..self.random.select_number(1, 3) {
            match self.random.select_number(0, 7) {
                0 if answer.constants < 5 => {
                    let brace = self.random.select(&['{', '}']);
                    answer.zc += &format!("{brace}{brace}");
                    answer.text.push(brace);
                    answer.constants += 1;
                }
                1 if answer.constants < 3 => {
                    let number = self.random.select_number(-9, 99);
                    answer.zc += &format!("{{{number}}}");
                    answer.text += &number.to_string();
                    answer.constants += number.to_string().len();
                }
                2 => {
                    answer.zc += "{c}";
                    answer.text.push(self.character);
                }
                3 => {
                    let text = self.select_text(None);
                    if !text.zc.starts_with('"') {
                        answer.zc += &format!("{{{}}}", text.zc);
                        answer.text += &text.text;
                    }
                }
                _ => {
                    let index = self.random.select_number(0, 4) as usize;
                    let (name, value) = match NUMBERS.get(index) {
                        Some((_, name, _)) => (*name, self.numbers[index]),
                        None => ("i", self.index as i64),
                    };
                    let [first, last] = VALUE_MARKS;
                    answer.zc += &format!("{{{name}}}");
                    answer.text += &format!("{first}{value}{last}");
                }
            }
        }
        answer.zc.push('"');
        answer
    }

    /// Build a piece of a text.
    ///
    /// # Arguments
    /// * `depth` - How many pieces can be inside of each other.
    ///
    /// # Returns
    /// The piece.
    fn build_piece(&mut self, depth: i64) -> Answer {
        if self.random.is_chosen(25) {
            return self.build_joined();
        }
        let last = if depth > 0 { 9 } else { 5 };
        match self.random.select_number(0, last) {
            0 => {
                let letter = self.random.select(&['x', 'y', 'z']);
                let mut answer = Answer::new(format!("'{letter}'"), letter);
                answer.is_character = true;
                answer
            }
            1 => {
                let mut answer = Answer::new("c", self.character);
                answer.is_character = true;
                answer
            }
            6 => self.build_call(),
            7 => self.build_cast(depth - 1),
            8 => {
                let (first, second) =
                    (self.select_text(None), self.select_text(None));
                let zc = format!("pick(i, {}, {})", first.zc, second.zc);
                let texts = [first.text, second.text];
                Answer::new(zc, texts[self.index].clone())
            }
            9 => {
                let (first, second) =
                    (self.select_text(None), self.select_text(None));
                let zc = format!("(i == 0 ? {} : {})", first.zc, second.zc);
                let texts = [first.text, second.text];
                Answer::new(zc, texts[self.index].clone())
            }
            _ => self.select_text(None),
        }
    }

    /// Build the call of a function that writes a text.
    ///
    /// # Returns
    /// The call. Its text is as long as the result type allows, or shorter.
    fn build_call(&mut self) -> Answer {
        let argument = self.select_text(None);
        let (zc, text) = (argument.zc, argument.text);
        match self.random.select_number(0, 3) {
            0 => {
                let text = remove_rest(&format!("<{text}>"), 10);
                let name = self.random.select(&["wrap", "longer"]);
                Answer::new(format!("{name}({zc})"), text)
            }
            1 => {
                // It reads g0, so its text goes to a hidden place.
                let text = format!("({text}{}", self.places[0].text);
                Answer::new(format!("mix({zc})"), remove_rest(&text, 8))
            }
            2 => {
                // It has a hidden place, too.
                let text = format!("<{}>", self.places[0].text);
                Answer::new("again()", remove_rest(&text, 6))
            }
            _ => {
                let [first, last] = [6, 7].map(|i| self.places[i].text.clone());
                let text = remove_rest(&format!("{last}{first}"), 9);
                let zc = ["name(&entry)", "(str[12])name(&entry)"];
                Answer::new(self.random.select(&zc), text)
            }
        }
    }

    /// Build a copy of a text.
    ///
    /// # Arguments
    /// * `depth` - How many pieces can be inside of each other.
    ///
    /// # Returns
    /// The copy.
    fn build_cast(&mut self, depth: i64) -> Answer {
        let answer = self.build_text(depth);
        // The constant pieces have to fit.
        let size = self.random.select_number(8, 13) as usize;
        let text = remove_rest(&answer.text, size);
        Answer::new(format!("(str[{size}])({})", answer.zc), text)
    }

    /// Build a text from up to three pieces.
    ///
    /// # Arguments
    /// * `depth` - How many pieces can be inside of each other.
    ///
    /// # Returns
    /// The text. It can be too long for each place, but its constant pieces
    /// have at most 7 characters.
    fn build_text(&mut self, depth: i64) -> Answer {
        loop {
            if depth > 0 && self.random.is_chosen(15) {
                return self.build_call();
            }
            let count = self.random.select_number(1, 3);
            let pieces: Vec<_> =
                (0..count).map(|_| self.build_piece(depth)).collect();
            // Two characters are a number, and one alone is no text.
            if pieces.iter().take(2).all(|piece| piece.is_character) {
                continue;
            }
            let constants = pieces.iter().map(|piece| piece.constants).sum();
            if constants > 7 {
                continue;
            }
            let zc = pieces.iter().map(|piece| piece.zc.as_str());
            let zc = zc.collect::<Vec<_>>().join(" + ");
            let text = pieces.iter().map(|piece| piece.text.as_str());
            let mut answer = Answer::new(zc, text.collect::<String>());
            answer.constants = constants;
            return answer;
        }
    }

    /// Write a statement that changes a text.
    fn write_change(&mut self) {
        let count = self.places.len() as i64;
        let index = self.random.select_number(0, count - 1) as usize;
        let Place { zc, size, text } = self.places[index].clone();
        let kind = self.random.select_number(0, 10);
        let answer = match kind {
            0 | 1 | 10 => self.select_text(Some(index)),
            2 if self.random.is_chosen(50) => {
                let mut answer = self.build_piece(0);
                answer.is_character = false;
                answer
            }
            _ => self.build_text(1),
        };
        let new = answer.text;
        // Constant pieces that cannot fit would be an error.
        if answer.constants >= size && (2..10).contains(&kind) {
            return;
        }
        let (statement, new) = match kind {
            0 => {
                let long = remove_rest(&format!("{text}{new}"), size);
                let long = remove_rest(&format!("{new}={long}"), 11);
                (format!("change({zc}, {});", answer.zc), long)
            }
            1 => (format!("make(out {zc}, {});", answer.zc), format!("{new}.")),
            2..=5 => {
                (format!("{zc} += {};", answer.zc), format!("{text}{new}"))
            }
            10 => {
                let text = format!("<{}>", self.places[1].text);
                (format!("fill({zc});"), remove_rest(&text, 10))
            }
            _ if answer.zc == "c" || answer.zc.starts_with('\'') => {
                (format!("{zc} = \"\" + {};", answer.zc), new)
            }
            _ => (format!("{zc} = {};", answer.zc), new),
        };
        self.places[index].text = remove_rest(&new, size);
        self.zc += &format!("    {statement}\n");
    }

    /// Write a statement that compares two texts.
    ///
    /// # Returns
    /// Whether they are equal.
    fn write_comparison(&mut self) -> bool {
        let first = match self.random.is_chosen(30) {
            true => self.build_cast(0),
            false => self.select_text(None),
        };
        let mut second = self.select_text(None);
        if self.random.is_chosen(50) {
            second = Answer::new(format!("\"{}\"", first.text), first.text);
        } else if first.zc.starts_with('"') {
            second = Answer::new("(const str)g1", self.places[1].text.clone());
            return self.add_comparison(&first.zc, first.text == second.text);
        } else {
            let is_equal = first.text == second.text;
            let zc = format!("{} == {}", first.zc, second.zc);
            self.zc += &format!("    bits = bits << 1 | (u8)({zc});\n");
            return is_equal;
        }
        let zc = format!("{} != {}", second.zc, first.zc);
        self.zc += &format!("    bits = bits << 1 | (u8)!({zc});\n");
        true
    }

    /// Add the comparison of a constant text with `g1`.
    ///
    /// # Arguments
    /// * `zc` - The text.
    /// * `is_equal` - Whether both are equal.
    ///
    /// # Returns
    /// The same.
    fn add_comparison(&mut self, zc: &str, is_equal: bool) -> bool {
        self.zc += &format!(
            "    if ({zc} == g1) {{ bits = bits << 1 | 1; }} else \
             {{ bits <<= 1; }}\n"
        );
        is_equal
    }
}

/// A random program with what it does.
struct RandomProgram {
    zc: String,
    /// The texts in the end: the variable, how many bytes are in front of it,
    /// and the characters.
    texts: Vec<(String, usize, String)>,
    /// The results of the comparisons in each function.
    bits: Vec<u8>,
}

/// Write a program.
///
/// # Arguments
/// * `seed` - Each seed has its own program.
///
/// # Returns
/// The program.
fn write_random(seed: u64) -> RandomProgram {
    let starts = ["abc", "defghijk", "", "l", "mn", "opqr", "st", "uvwxyz"];
    let places = PLACES.iter().zip(starts);
    let places = places.map(|((zc, _, _, size), text)| Place {
        zc: (*zc).to_string(),
        size: *size,
        text: text.to_string(),
    });
    let mut random = RandomSource::new(seed);
    let numbers = NUMBERS.map(|(_, _, values)| random.select(&values));
    let declarations = NUMBERS
        .iter()
        .zip(numbers)
        .map(|((kind, name, _), n)| format!("{kind} {name} = {n};\n"));
    let mut writer = Writer {
        random,
        numbers: numbers.into(),
        places: places.collect(),
        index: 0,
        character: ' ',
        zc: format!("{HEAD}{}", declarations.collect::<String>()),
    };
    let (mut texts, mut bits) = (vec![], vec![]);
    let mut main = String::from("void main() {\n");
    for index in 0..FUNCTION_COUNT {
        writer.index = writer.random.select_number(0, 1) as usize;
        writer.character = writer.random.select(&['1', '2', '3']);
        let start = writer.build_text(0);
        let sizes = [0, 1].map(|_| writer.random.select_number(8, 12));
        writer.zc += &format!(
            "str[24] kept{index};\nu8 bits{index};\n\
             void fun{index}(u8 i, char c) {{\n    u8 bits = 0;\n    \
             str[{}] l0 = {};\n    str[{}] l1 = \"local\";\n",
            sizes[0], start.zc, sizes[1]
        );
        main += &format!(
            "    fun{index}({}, '{}');\n",
            writer.index, writer.character
        );
        let texts_of_locals = [start.text, "local".to_string()];
        for (local, text) in texts_of_locals.into_iter().enumerate() {
            let size = sizes[local] as usize;
            writer.places.push(Place {
                zc: format!("l{local}"),
                size,
                text: remove_rest(&text, size),
            });
        }
        let mut found = 0;
        for _ in 0..STATEMENT_COUNT {
            if writer.random.is_chosen(25) {
                found = found << 1 | u8::from(writer.write_comparison());
            } else {
                writer.write_change();
            }
        }
        writer.zc += &format!(
            "    kept{index} = l0 + '/' + l1;\n    bits{index} = bits;\n}}\n"
        );
        let locals = writer.places.split_off(PLACES.len());
        let kept = format!("{}/{}", locals[0].text, locals[1].text);
        texts.push((format!("kept{index}"), 0, kept));
        bits.push(found);
    }
    let globals = PLACES.iter().zip(&writer.places);
    texts.extend(globals.map(|((_, name, offset, _), place)| {
        ((*name).to_string(), *offset, place.text.clone())
    }));
    RandomProgram {
        zc: format!("{}{main}}}\n", writer.zc),
        texts,
        bits,
    }
}

/// Translate a program into steps.
///
/// # Arguments
/// * `name` - The name for its file.
/// * `source` - The program.
/// * `platform` - Whose version of the library is taken.
///
/// # Returns
/// The steps of all functions.
fn translate_source(
    name: &str,
    source: &str,
    platform: Option<&str>,
) -> Translation {
    let directory = Path::new(env!("CARGO_TARGET_TMPDIR")).join("strings");
    fs::create_dir_all(&directory).unwrap();
    let path = directory.join(name);
    fs::write(&path, source).unwrap();
    let library = concat!(env!("CARGO_MANIFEST_DIR"), "/../../library");
    let libraries = [PathBuf::from(library)];
    let libraries = list_directories(&libraries, platform).unwrap();
    let program = Program::read(&path, &Definitions::new(), &libraries);
    let program = program.unwrap();
    assert!(!program.has_errors(), "{}", path.display());
    let checker = Checker::check(&program);
    for index in 0..program.sources.len() {
        let problems = checker.collect_problems(index);
        assert!(problems.is_empty(), "{}: {problems:?}", path.display());
    }
    translate_program(&checker)
}

/// Read a text from memory.
///
/// # Arguments
/// * `address` - Where it begins.
/// * `read_byte` - Reads a byte.
///
/// # Returns
/// The characters in front of the 0.
fn read_text(address: usize, read_byte: impl Fn(usize) -> u8) -> String {
    let bytes = (address..address + 0x200).map(read_byte);
    let bytes = bytes.take_while(|byte| *byte != 0);
    bytes.map(char::from).collect()
}

/// Run a program in the interpreter.
///
/// # Arguments
/// * `steps` - The program.
///
/// # Returns
/// A function that finds the address of a variable, and one that reads a byte.
fn execute_program(
    steps: &Translation,
) -> (impl Fn(&str) -> usize, impl Fn(usize) -> u8) {
    let mut memory = Memory::new(steps);
    run_call("main()", steps, &Definitions::new(), &mut memory).unwrap();
    let names: BTreeMap<_, _> = steps
        .data
        .iter()
        .flatten()
        .filter_map(|data| {
            let address = memory.find_address(&data.name).ok()?;
            Some((data.name.clone(), address as usize))
        })
        .collect();
    let read_byte = move |address: usize| {
        memory.load(NumberType::U8, address as i64).unwrap() as u8
    };
    (move |name: &str| names[name], read_byte)
}

/// Assemble a program.
///
/// # Arguments
/// * `steps` - The program.
///
/// # Returns
/// The memory with its code, and the addresses of all names. Nothing if the
/// hidden places do not fit into a frame.
fn assemble_program(
    steps: &Translation,
) -> Option<(FlatMemory, BTreeMap<String, u16>)> {
    let text = match write_program(steps, false) {
        Ok(text) => text,
        Err(faults) => {
            let fault = format!("{:?}", faults[0]);
            assert!(fault.contains("128"), "{fault}");
            return None;
        }
    };
    let read_file = |_: &Path| Ok(text.clone().into_bytes());
    let code = assemble(Path::new("strings.asm"), &read_file);
    let code = code.unwrap_or_else(|errors| panic!("{:?}", errors[0]));
    let mut memory = FlatMemory::new();
    memory.load_bytes(START, &code.image.as_ref().unwrap().bytes);
    let names = code.names.iter();
    let names = names.map(|(name, found)| (name.clone(), found.value as u16));
    Some((memory, names.collect()))
}

/// Run a function until it comes back.
///
/// # Arguments
/// * `cpu` - The processor, with the arguments in its registers.
/// * `memory` - The memory with the program.
/// * `address` - Where the function begins.
fn run_function(cpu: &mut Cpu, memory: &mut FlatMemory, address: u16) {
    memory.load_bytes(STACK, &RETURN_ADDRESS.to_le_bytes());
    cpu.registers.sp = STACK;
    cpu.registers.pc = address;
    let mut count = 0;
    while cpu.registers.pc != RETURN_ADDRESS {
        cpu.step(memory);
        count += 1;
        assert!(count < MAXIMUM_STEPS, "it does not come back");
    }
    assert_eq!(cpu.registers.sp, STACK + 2);
}

/// Run a program on the emulator.
///
/// # Arguments
/// * `steps` - The program.
///
/// # Returns
/// The same as `execute_program`. Nothing if the hidden places do not fit into
/// a frame.
fn run_program(
    steps: &Translation,
) -> Option<(impl Fn(&str) -> usize, impl Fn(usize) -> u8)> {
    let (mut memory, names) = assemble_program(steps)?;
    run_function(&mut Cpu::new(), &mut memory, names["main"]);
    let get_address = move |name: &str| names[name].into();
    Some((get_address, move |address: usize| memory.bytes[address]))
}

/// Compare a program with what it should do.
///
/// # Arguments
/// * `program` - The program.
/// * `name` - Who has run it.
/// * `get_address` - Finds the address of a variable.
/// * `read_byte` - Reads a byte.
fn verify_program(
    program: &RandomProgram,
    name: &str,
    get_address: impl Fn(&str) -> usize,
    read_byte: impl Fn(usize) -> u8,
) {
    for (variable, offset, expected) in &program.texts {
        let found = read_text(get_address(variable) + offset, &read_byte);
        let zc = &program.zc[HEAD.len()..];
        assert_eq!(found, *expected, "{name}: {variable}+{offset}\n{zc}");
    }
    for (index, expected) in program.bits.iter().enumerate() {
        let found = read_byte(get_address(&format!("bits{index}")));
        let zc = &program.zc[HEAD.len()..];
        assert_eq!(found, *expected, "{name}: bits{index}\n{zc}");
    }
}

/// Verify random programs with texts.
#[test]
fn verify_random_texts() {
    let get_setting = |name: &str, default: u64| {
        let text = env::var(name).ok();
        text.map_or(default, |text| text.parse().expect("a number"))
    };
    let first = get_setting("ZEDEX_RANDOM_SEED", 1);
    let count = get_setting("ZEDEX_RANDOM_PROGRAMS", 40);
    let mut compared = 0;
    for seed in first..first + count {
        let program = write_random(seed);
        for platform in [Some("z80"), None] {
            let name = format!("strings_{seed}.zc");
            let steps = translate_source(&name, &program.zc, platform);
            let who = format!("ZEDEX_RANDOM_SEED={seed}, {platform:?}");
            if platform.is_none() {
                let (get_address, read_byte) = execute_program(&steps);
                verify_program(&program, &who, get_address, read_byte);
            }
            if let Some((get_address, read_byte)) = run_program(&steps) {
                let who = format!("{who}, emulator");
                verify_program(&program, &who, get_address, read_byte);
                compared += 1;
            }
        }
    }
    println!("{compared} of {} runs compared", 2 * count);
    assert!(compared * 10 >= count * 2 * 9, "only {compared} fit");
}

/// Verify the largest size, where the counter has its largest value.
#[test]
fn verify_long_texts() {
    let long = "0123456789".repeat(30);
    let source = format!(
        "import <strings.zc>;
        section TEST {{ start = 0x4000; size = 0x8000; default; }}
        const str LONG = \"{long}\";
        str[255] all; str[255] twice; str[255] more; str[3] few; u8 bits;
        void copy(str text, const str other) {{ text = other; }}
        void main() {{
            copy(all, LONG);
            twice = \"ab\";
            for (u8 i = 0; i < 9; i++) {{ twice += twice; }}
            few = LONG;
            more = few + LONG;
            more += 'x';
            bits = (u8)(all == LONG) * 2 + (u8)(LONG == \"{long}\");
        }}"
    );
    let source = format!("#pragma warning(C1010, off)\n{source}")
        .replace("* 2 +", "<< 1 |");
    let program = RandomProgram {
        zc: format!("{HEAD}{source}"),
        texts: [
            ("all", remove_rest(&long, 255)),
            ("twice", "ab".repeat(127)),
            ("few", "01".to_string()),
            ("more", remove_rest(&format!("01{long}"), 255)),
        ]
        .map(|(name, text)| (name.to_string(), 0, text))
        .into(),
        bits: vec![],
    };
    for platform in [Some("z80"), None] {
        let steps = translate_source("strings_long.zc", &source, platform);
        let (get_address, read_byte) = execute_program(&steps);
        assert_eq!(read_byte(get_address("bits")), 1);
        verify_program(&program, "interpreter", get_address, read_byte);
        let (get_address, read_byte) = run_program(&steps).unwrap();
        assert_eq!(read_byte(get_address("bits")), 1);
        verify_program(&program, "emulator", get_address, read_byte);
    }
}

/// Verify the texts of numbers. In assembly, all of them are tried, and in ZC
/// some, as this takes longer.
#[test]
fn verify_numbers() {
    let source = "import <strings.zc>;
        section TEST { start = 0x4000; size = 0x8000; default; }
        void main() { str[9] a = format_u8(1); a = format_i8(1);
        a = format_u16(1); a = format_i16(1); }";
    for (platform, step) in [(Some("z80"), 1), (None, 97)] {
        let steps = translate_source("strings_numbers.zc", source, platform);
        let (mut memory, names) = assemble_program(&steps).unwrap();
        let mut cpu = Cpu::new();
        for value in (0..=u16::MAX).step_by(step) {
            for (name, number, size) in [
                ("format_u16", i64::from(value), 6),
                ("format_i16", i64::from(value.cast_signed()), 7),
                ("format_u8", i64::from(value as u8), 4),
                ("format_i8", i64::from(value as i8), 5),
            ] {
                // Those with 8 bits have been tried by then.
                let is_short = name.ends_with('8');
                if is_short && step == 1 && value > 0xFF {
                    continue;
                }
                let text = number.to_string();
                // Sometimes there is less space.
                let size = if value % 5 == 0 {
                    1 + value / 5 % 7
                } else {
                    size
                }
                .min(size);
                let place = 0x2000;
                memory.load_bytes(place, &[0xEE; 9]);
                cpu.registers.set_hl(place);
                cpu.registers.a = size as u8;
                cpu.registers.set_de(value);
                run_function(&mut cpu, &mut memory, names[name]);
                let place = usize::from(place);
                let found = read_text(place, |index| memory.bytes[index]);
                let expected = remove_rest(&text, size.into());
                assert_eq!(found, expected, "{platform:?}: {name}({number})");
                let behind = &memory.bytes[place + usize::from(size)..];
                assert!(behind.starts_with(&[0xEE; 2]), "{name}({number})");
            }
        }
    }
}
