//! Random programs with strings, calculated in three ways.
//!
//! Each statement is written in ZC and carried out in Rust at the same time.
//! Then the program runs in the interpreter, and on the emulator with both
//! versions of `import <strings.zc>`. In the end, all strings must be the same.
//! Many of them are cut off, as the variables are small, and many are made from
//! themselves. In every second program, numbers in `$"..."` that do not fit
//! become stars. Half of them borrow their second buffers from the library.
//!
//! One thing is left out: a function that reads the target of its string
//! without having it as an argument. The compiler does not look for that
//! (D288).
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
use zcc::intermediate::{CALLBACK_WRITER, Call, Called, NumberType, StepKind};
use zcc::interpreter::{Memory, run_call};
use zcc::libraries::list_directories;
use zcc::lowering::{Translation, translate_program};
use zcc::operators::prepare_functions;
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
/// many bytes are in front of the string, and its size.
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

/// What stands around the string of a value while its place is not known. With
/// `#pragma stroverflow(stars)`, it becomes stars if it does not fit there.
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
import <strbuffer.zc>;
section TEST { start = 0x4000; size = 0x8000; default; }
str[7] g0 = "abc";
str[12] g1 = "defghijk";
str[1] g2; struct Entry { u8 n; str[6] first; str[9] last; }
str[2] g3 = "l";
str[2][5] rows = { "mn", "opqr" };
Entry entry = { 1, "st", "uvwxyz" };
const str TITLE = "Dr. ";
const str EMPTY = "";
const str[2] TITLES = { "Sir ", "" };
str[10] wrap(const str text) { return "<" + text + '>'; }
str[8] mix(const str text) { return "(" + text + g0; }
str[6] again() { return wrap(g0); }
str[14] longer(const str text) { return wrap(text); }
str[10] pass(const str text) { return "" + wrap(text); }
void fill(str text) { text = wrap(g1); }
str[9] name(const Entry* p) { return p->last + p->first; }
const str pick(u8 i, const str a, const str b) { return i == 0 ? a : b; }
void change(str text, const str other) {
    text += other;
    text = (str[11])(other + '=' + text);
}
void make(out str text, const str other) { text = other; text += '.'; }
void gather(str text, Piece get_piece, u8 rest) {
    const char* piece;
    text = "";
    for (u8 turn = 0; turn < 2; turn++) {
        for (u8 k = 0; get_piece(k, out piece); k++) {
            text += (const str)piece;
        }
    }
}
str[4] twice(char c) { return "" + c + c; }
u8 counter;
str[4] increase() { counter++; return $"{counter}"; }
str[4] advance() { return increase(); }
str[4] format_bool(bool value) { return value ? "yes" : "no"; }
u8 touch() { g0 += '*'; return 7; }
"#;

/// An answer is a string in ZC with its characters.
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
    /// Build a string.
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
    /// The values of the global `counter`, of `entry.n` and of the local
    /// `step`.
    counters: [i64; 3],
    /// Whether values that do not fit become stars.
    has_stars: bool,
    zc: String,
}

impl Writer {
    /// Create a string.
    ///
    /// # Returns
    /// Up to six letters.
    fn create_string(&mut self) -> String {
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
    /// A variable or a constant string.
    fn select_string(&mut self, without: Option<usize>) -> Answer {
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
                let text = self.create_string();
                Answer::new(format!("\"{text}\""), text)
            }
        }
    }

    /// Describe a value, with marks around it if needed.
    ///
    /// # Arguments
    /// * `value` - The value.
    ///
    /// # Returns
    /// Its string. It has marks if stars can take its place.
    fn describe_value(&self, value: impl ToString) -> String {
        let [first, last] = VALUE_MARKS;
        match self.has_stars {
            true => format!("{first}{}{last}", value.to_string()),
            false => value.to_string(),
        }
    }

    /// Build a value that something else in the string can change.
    ///
    /// # Returns
    /// How it is written, and its string.
    fn build_dependent(&mut self) -> (String, String) {
        let count = self.places.len() as i64;
        let place = self.random.select_number(0, count - 1) as usize;
        let place = &self.places[place];
        let first = place.text.chars().next();
        match (self.random.select_number(0, 7), first) {
            (0, Some(first)) => (format!("{}[0]", place.zc), first.into()),
            (1, Some(first)) => {
                (format!("twice({}[0])", place.zc), format!("{first}{first}"))
            }
            (2, _) => {
                self.counters[0] += 1;
                let name = self.random.select(&["increase()", "advance()"]);
                (name.to_string(), self.counters[0].to_string())
            }
            (3 | 4, _) => {
                let index = self.random.select_number(0, 2) as usize;
                let name = ["counter", "entry.n", "step"][index];
                let value = self.counters[index];
                let mut zc = name.to_string();
                let mut text = self.describe_value(value);
                match self.random.select_number(0, 3) {
                    0 => {}
                    1 => {
                        self.counters[index] += 1;
                        zc += "++";
                    }
                    // The first of two values must be the old one.
                    2 => {
                        self.counters[index] += 1;
                        zc += &format!("}}{{{name}++");
                        text += &self.describe_value(value);
                    }
                    _ => {
                        let first = &self.places[6].text;
                        let entry = format!("{}:{first}", self.counters[1]);
                        self.counters[index] += 1;
                        zc = format!("entry}}{{{name}++");
                        text = self.describe_value(entry) + &text;
                    }
                }
                (zc, text)
            }
            _ => {
                let number = self.counters[1];
                let text = format!("{number}:{}", self.places[6].text);
                ("entry".to_string(), self.describe_value(text))
            }
        }
    }

    /// Select a format for a number, or none.
    ///
    /// # Arguments
    /// * `number` - The number.
    /// * `bytes` - How many bytes its type has.
    ///
    /// # Returns
    /// How the format is written, and the characters of the number.
    fn select_format(&mut self, number: i64, bytes: usize) -> (String, String) {
        if self.random.is_chosen(50) {
            return (String::new(), number.to_string());
        }
        let format = self.random.select(&["D", "X"]);
        let most = match (format, bytes) {
            ("D", 2) => 5,
            ("D", _) => 3,
            _ => 2 * bytes as i64,
        };
        let digits = self.random.select_number(0, most) as usize;
        let text = write_number(number, bytes, format, digits);
        // Without a number, it is 0.
        match digits {
            0 => (format!(":{format}"), text),
            _ => (format!(":{format}{digits}"), text),
        }
    }

    /// Select a width for a string, or none.
    ///
    /// # Arguments
    /// * `text` - The characters of the string.
    /// * `space` - The largest width.
    /// * `is_constant` - Whether the compiler knows the characters. Then a
    ///   width that is too small would be an error.
    ///
    /// # Returns
    /// How the width is written, and the characters with it.
    fn select_width(
        &mut self,
        text: String,
        space: usize,
        is_constant: bool,
    ) -> (String, String) {
        let least = if is_constant { text.len().max(1) } else { 1 };
        if self.random.is_chosen(60) || least > space {
            return (String::new(), text);
        }
        let width = self.random.select_number(least as i64, space as i64);
        let count = width as usize;
        let text = remove_rest(&text, count + 1);
        match self.random.is_chosen(50) {
            true => (format!(",{width}"), format!("{text:>count$}")),
            false => (format!(",-{width}"), format!("{text:<count$}")),
        }
    }

    /// Add a string with a number in it, or one of two strings.
    ///
    /// # Arguments
    /// * `answer` - Gets it, as in `{$"{n}!",5}` and `{(i == 0 ? $"{n}" :
    ///   "x")}`. It becomes stars as a whole if it does not fit.
    fn add_inner_string(&mut self, answer: &mut Answer) {
        let index = self.random.select_number(0, 3) as usize;
        let (name, value) = (NUMBERS[index].1, self.numbers[index]);
        let letters = self.create_string();
        let space = 7 - answer.constants;
        if self.random.is_chosen(50) {
            let zc = format!("(i == 0 ? $\"{{{name}}}\" : \"{letters}\")");
            let text = [value.to_string(), letters][self.index].clone();
            let text = self.describe_value(text);
            let (width, mut text) = self.select_width(text, space, false);
            if !width.is_empty() {
                answer.constants += text.len();
                text = self.describe_value(text);
            }
            answer.zc += &format!("{{{zc}{width}}}");
            answer.text += &text;
            return;
        }
        // Without a width, its pieces belong to the whole string.
        let text = self.describe_value(value) + "!";
        let (width, mut text) = self.select_width(text, space, false);
        answer.constants += 1;
        if !width.is_empty() {
            answer.constants += text.len() - 1;
            text = self.describe_value(text);
        }
        answer.zc += &format!("{{$\"{{{name}}}!\"{width}}}");
        answer.text += &text;
    }

    /// Build a string with values.
    ///
    /// # Returns
    /// The string. At most 7 of its characters are known when compiling.
    fn build_interpolated(&mut self) -> Answer {
        let mut answer = Answer::new("$\"", "");
        for _ in 0..self.random.select_number(1, 3) {
            match self.random.select_number(0, 13) {
                0 if answer.constants < 5 => {
                    let brace = self.random.select(&['{', '}']);
                    answer.zc += &format!("{brace}{brace}");
                    answer.text.push(brace);
                    answer.constants += 1;
                }
                12 | 13 if answer.constants < 3 => {
                    self.add_inner_string(&mut answer);
                }
                1 if answer.constants < 3 => {
                    let number = self.random.select_number(-9, 99);
                    let (format, text) = self.select_format(number, 1);
                    let space = 7 - answer.constants;
                    let (width, text) = self.select_width(text, space, true);
                    answer.zc += &format!("{{{number}{width}{format}}}");
                    answer.constants += text.len();
                    answer.text += &self.describe_value(&text);
                }
                2 => {
                    answer.zc += "{c}";
                    answer.text.push(self.character);
                    answer.constants += 1;
                }
                3 => {
                    let text = self.select_string(None);
                    if !text.zc.starts_with('"') {
                        let space = 7_usize.saturating_sub(answer.constants);
                        let (width, string) =
                            self.select_width(text.text, space, false);
                        answer.zc += &format!("{{{}{width}}}", text.zc);
                        if !width.is_empty() {
                            answer.constants += string.len();
                        }
                        answer.text += &string;
                    }
                }
                4..=7 => {
                    let (zc, text) = self.build_dependent();
                    // A single character.
                    if zc.ends_with("[0]") {
                        answer.constants += 1;
                    }
                    // Two values in one, `a}{b`, have no common width.
                    let space = match zc.contains('}') || zc.ends_with("[0]") {
                        true => 0,
                        false => 7_usize.saturating_sub(answer.constants),
                    };
                    let has_mark = text.contains(VALUE_MARKS[0]);
                    let (width, mut text) =
                        self.select_width(text, space, false);
                    if !width.is_empty() {
                        answer.constants += text.len();
                        if has_mark {
                            text = self.describe_value(text);
                        }
                    }
                    answer.zc += &format!("{{{zc}{width}}}");
                    answer.text += &text;
                }
                _ => {
                    let index = self.random.select_number(0, 4) as usize;
                    let (name, value) = match NUMBERS.get(index) {
                        Some((_, name, _)) => (*name, self.numbers[index]),
                        None => ("i", self.index as i64),
                    };
                    let bytes = if name.starts_with('w') { 2 } else { 1 };
                    let (format, mut text) = self.select_format(value, bytes);
                    let space = 7_usize.saturating_sub(answer.constants);
                    let count = text.len();
                    let width;
                    (width, text) = self.select_width(text, space, false);
                    answer.zc += &format!("{{{name}{width}{format}}}");
                    if !width.is_empty() {
                        answer.constants += text.len();
                        if self.has_stars && count > text.len() {
                            text = "*".repeat(text.len());
                        }
                    }
                    answer.text += &self.describe_value(text);
                }
            }
        }
        answer.zc.push('"');
        answer
    }

    /// Build a string for a function that asks for its pieces.
    ///
    /// # Returns
    /// The string, and another argument that can change it.
    fn build_split(&mut self) -> (Answer, &'static str) {
        let mut answer = match self.random.is_chosen(70) {
            true => Answer::new("$\"", ""),
            false => self.build_interpolated(),
        };
        if answer.zc.len() == 2 {
            for _ in 0..self.random.select_number(1, 4) {
                self.add_split_piece(&mut answer);
            }
            answer.zc.push('"');
        }
        // Nobody knows how long this is, so there can be no buffer.
        if self.random.is_chosen(60) {
            answer.zc = answer.zc.replacen("$\"", "$\"{EMPTY}", 1);
        }
        // It never goes to a place where a value does not fit.
        answer.text.retain(|c| !VALUE_MARKS.contains(&c));
        let is_touched = self.random.is_chosen(25);
        if is_touched {
            self.add_star();
        }
        (answer, if is_touched { "touch()" } else { "0" })
    }

    /// Add a piece to a string for a function that asks for it.
    ///
    /// # Arguments
    /// * `answer` - The string so far.
    fn add_split_piece(&mut self, answer: &mut Answer) {
        let mut format = String::new();
        let (zc, text) = match self.random.select_number(0, 20) {
            0 => {
                let text = self.create_string();
                answer.zc += &text;
                answer.text += &text;
                return;
            }
            1 => {
                answer.zc += "{c}";
                answer.text.push(self.character);
                return;
            }
            2..=4 => {
                let string = self.select_string(None);
                (string.zc, string.text)
            }
            5 | 6 => {
                let index = self.random.select_number(0, 2) as usize;
                let value = self.counters[index];
                self.counters[index] += 1;
                let name = ["counter", "entry.n", "step"][index];
                answer.zc += &format!("{{{name}}}{{{name}++}}");
                answer.text += &format!("{value}{value}");
                return;
            }
            7 => {
                let index = self.random.select_number(0, 3) as usize;
                let (kind, name, _) = NUMBERS[index];
                let bytes = if kind.ends_with("16") { 2 } else { 1 };
                let text;
                (format, text) = self.select_format(self.numbers[index], bytes);
                (name.to_string(), self.describe_value(text))
            }
            8 => {
                self.add_star();
                ("touch()".to_string(), self.describe_value(7))
            }
            9 | 10 => {
                // A field of the struct, or a string alone.
                let index = self.random.select(&[1, 6]);
                let Place { zc, text, .. } = &mut self.places[index];
                if !text.is_empty() {
                    text.replace_range(..1, "Z");
                    answer.zc += &format!("{{{zc}[0] = 'Z'}}");
                    answer.text.push('Z');
                }
                return;
            }
            11 => {
                let last = self.places.len() as i64 - 1;
                let places = [0; 2].map(|_| {
                    let place = self.random.select_number(0, last) as usize;
                    self.places[place].clone()
                });
                let [first, second] = &places;
                let zc = format!("(i == 0 ? {} : {})", first.zc, second.zc);
                (zc, places[self.index].text.clone())
            }
            12 => {
                answer.constants = 0;
                self.add_inner_string(answer);
                return;
            }
            13 => {
                let text = self.describe_value(["yes", "no"][self.index]);
                ("i == 0".to_string(), text)
            }
            14 => {
                let call = self.build_call();
                (call.zc, call.text)
            }
            15 => {
                let cast = self.build_cast(0);
                (cast.zc, cast.text)
            }
            16 | 17 => {
                let first = &self.places[6].text;
                let text = format!("{}:{first}", self.counters[1]);
                ("entry".to_string(), self.describe_value(text))
            }
            // Something, and then what changes it.
            18 => {
                let text = self.places[0].text.clone();
                self.add_star();
                answer.zc += "{g0}{touch()}";
                answer.text += &format!("{text}7");
                return;
            }
            _ => {
                let first = &self.places[6].text;
                let number = self.counters[1];
                self.counters[1] += 1;
                answer.zc += "{entry}{entry.n++}";
                answer.text += &format!("{number}:{first}{number}");
                return;
            }
        };
        let is_constant = zc.starts_with('"');
        let (width, text) = self.select_width(text, 14, is_constant);
        answer.zc += &format!("{{{zc}{width}{format}}}");
        answer.text += &text;
    }

    /// Do what the function `touch` does.
    fn add_star(&mut self) {
        let place = &mut self.places[0];
        place.text = remove_rest(&format!("{}*", place.text), place.size);
    }

    /// Build a piece of a string.
    ///
    /// # Arguments
    /// * `depth` - How many pieces can be inside of each other.
    ///
    /// # Returns
    /// The piece.
    fn build_piece(&mut self, depth: i64) -> Answer {
        if self.random.is_chosen(25) {
            return self.build_interpolated();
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
                answer.constants = 1;
                answer
            }
            6 => self.build_call(),
            7 => self.build_cast(depth - 1),
            8 => {
                let (first, second) =
                    (self.select_string(None), self.select_string(None));
                let zc = format!("pick(i, {}, {})", first.zc, second.zc);
                let texts = [first.text, second.text];
                Answer::new(zc, texts[self.index].clone())
            }
            9 => {
                let (first, second) =
                    (self.select_string(None), self.select_string(None));
                let zc = format!("(i == 0 ? {} : {})", first.zc, second.zc);
                let texts = [first.text, second.text];
                Answer::new(zc, texts[self.index].clone())
            }
            _ => self.select_string(None),
        }
    }

    /// Build the call of a function that writes a string.
    ///
    /// # Returns
    /// The call. Its string is as long as the result type allows, or shorter.
    fn build_call(&mut self) -> Answer {
        let argument = self.select_string(None);
        let (zc, text) = (argument.zc, argument.text);
        match self.random.select_number(0, 3) {
            0 => {
                let text = remove_rest(&format!("<{text}>"), 10);
                let name = self.random.select(&["wrap", "longer", "pass"]);
                Answer::new(format!("{name}({zc})"), text)
            }
            1 => {
                // It reads g0.
                let text = format!("({text}{}", self.places[0].text);
                Answer::new(format!("mix({zc})"), remove_rest(&text, 8))
            }
            2 => {
                // This one, too.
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

    /// Build a copy of a string.
    ///
    /// # Arguments
    /// * `depth` - How many pieces can be inside of each other.
    ///
    /// # Returns
    /// The copy.
    fn build_cast(&mut self, depth: i64) -> Answer {
        let answer = self.build_string(depth);
        // The constant pieces have to fit.
        let size = self.random.select_number(8, 13) as usize;
        let text = remove_rest(&answer.text, size);
        Answer::new(format!("(str[{size}])({})", answer.zc), text)
    }

    /// Build a string from up to three pieces.
    ///
    /// # Arguments
    /// * `depth` - How many pieces can be inside of each other.
    ///
    /// # Returns
    /// The string. It can be too long for each place, but its constant pieces
    /// have at most 7 characters.
    fn build_string(&mut self, depth: i64) -> Answer {
        let counters = self.counters;
        loop {
            // What is not taken does not count.
            self.counters = counters;
            if depth > 0 && self.random.is_chosen(15) {
                return self.build_call();
            }
            let count = self.random.select_number(1, 3);
            let pieces: Vec<_> =
                (0..count).map(|_| self.build_piece(depth)).collect();
            // Two characters are a number, and one alone is no string.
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

    /// Write a statement that changes a string.
    fn write_change(&mut self) {
        let count = self.places.len() as i64;
        let index = self.random.select_number(0, count - 1) as usize;
        let Place { zc, size, text } = self.places[index].clone();
        let kind = self.random.select_number(0, 16);
        let counters = self.counters;
        if kind > 12 {
            let (answer, rest) = self.build_split();
            let new = remove_rest(&answer.text.repeat(2), size);
            self.places[index].text = new;
            self.zc += &format!("    gather({zc}, {}, {rest});\n", answer.zc);
            return;
        }
        let answer = match kind {
            0 | 1 | 10 => self.select_string(Some(index)),
            // The size has to be known, and what is calculated is finished
            // before the target changes.
            11 | 12 => match self.random.select_number(0, 2) {
                0 => self.select_string(Some(index)),
                1 => self.build_call(),
                _ => self.build_cast(1),
            },
            2 if self.random.is_chosen(50) => {
                let mut answer = self.build_piece(0);
                answer.is_character = false;
                answer
            }
            _ => self.build_string(1),
        };
        let new = answer.text;
        // The compiler does not see that these read their target.
        let is_hidden = match index {
            0 => answer.zc.contains("mix(") || answer.zc.contains("again("),
            1 => kind == 10,
            _ => false,
        };
        // Constant pieces that cannot fit would be an error.
        let is_error = answer.constants >= size && (2..10).contains(&kind);
        if is_hidden || is_error {
            self.counters = counters;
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
            11 | 12 => {
                (format!("gather({zc}, {}, 0);", answer.zc), new.repeat(2))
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

    /// Write a statement that compares two strings.
    ///
    /// # Returns
    /// Whether they are equal.
    fn write_comparison(&mut self) -> bool {
        let first = match self.random.is_chosen(30) {
            true => self.build_cast(0),
            false => self.select_string(None),
        };
        let mut second = self.select_string(None);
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

    /// Add the comparison of a constant string with `g1`.
    ///
    /// # Arguments
    /// * `zc` - The string.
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
    /// The strings in the end: the variable, how many bytes are in front of it,
    /// and the characters.
    strings: Vec<(String, usize, String)>,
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
    let has_stars = seed.is_multiple_of(2);
    let has_library = seed / 2 % 2 == 1;
    let parameter = random.select(&["in Entry", "Entry"]);
    let format = format!(
        "str[12] format_Entry({parameter} value) \
         {{ return $\"{{value.n}}:{{value.first}}\"; }}\n"
    );
    let mut pragma = match has_stars {
        true => "#pragma stroverflow(stars)",
        false => "",
    }
    .to_string();
    if has_library {
        pragma += "\n#pragma strbuffer(library)";
    }
    let numbers = NUMBERS.map(|(_, _, values)| random.select(&values));
    let declarations = NUMBERS
        .iter()
        .zip(numbers)
        .map(|((kind, name, _), n)| format!("{kind} {name} = {n};\n"));
    let mut writer = Writer {
        random,
        numbers: numbers.into(),
        counters: [0, 1, 0],
        has_stars,
        places: places.collect(),
        index: 0,
        character: ' ',
        zc: format!(
            "{pragma}{HEAD}{format}{}",
            declarations.collect::<String>()
        ),
    };
    let (mut strings, mut bits) = (vec![], vec![]);
    let mut main = String::from("void main() {\n");
    for index in 0..FUNCTION_COUNT {
        writer.index = writer.random.select_number(0, 1) as usize;
        writer.character = writer.random.select(&['1', '2', '3']);
        writer.counters[2] = 0;
        let start = writer.build_string(0);
        let sizes = [0, 1].map(|_| writer.random.select_number(8, 12));
        writer.zc += &format!(
            "str[24] kept{index};\nu8 bits{index};\n\
             void fun{index}(u8 i, char c) {{\n    u8 bits = 0; \
             u8 step = 0;\n    \
             str[{}] l0 = {};\n    str[{}] l1 = \"local\";\n",
            sizes[0], start.zc, sizes[1]
        );
        main += &format!(
            "    fun{index}({}, '{}');\n",
            writer.index, writer.character
        );
        let strings_of_locals = [start.text, "local".to_string()];
        for (local, text) in strings_of_locals.into_iter().enumerate() {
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
        strings.push((format!("kept{index}"), 0, kept));
        bits.push(found);
    }
    // In the end, all second buffers from the library are given back.
    writer.zc += &format!("u8 bits{FUNCTION_COUNT};\n");
    main += &format!(
        "    bits{FUNCTION_COUNT} = (u8)(strbuffer_top == strbuffer);\n"
    );
    bits.push(1);
    let globals = PLACES.iter().zip(&writer.places);
    strings.extend(globals.map(|((_, name, offset, _), place)| {
        ((*name).to_string(), *offset, place.text.clone())
    }));
    RandomProgram {
        zc: format!("{}{main}}}\n", writer.zc),
        strings,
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

/// Write a number in one of the formats of the library.
///
/// # Arguments
/// * `number` - The number.
/// * `bytes` - How many bytes its type has.
/// * `format` - The letter, `D` or `X`.
/// * `digits` - How many digits there are at least.
///
/// # Returns
/// Its characters.
fn write_number(
    number: i64,
    bytes: usize,
    format: &str,
    digits: usize,
) -> String {
    let sign = if number < 0 { "-" } else { "" };
    match format {
        "D" => format!("{sign}{:0digits$}", number.abs()),
        _ => format!("{:0digits$X}", number & ((1 << (8 * bytes)) - 1)),
    }
}

/// Read a string from memory.
///
/// # Arguments
/// * `address` - Where it begins.
/// * `read_byte` - Reads a byte.
///
/// # Returns
/// The characters in front of the 0.
fn read_string(address: usize, read_byte: impl Fn(usize) -> u8) -> String {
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
    for (variable, offset, expected) in &program.strings {
        let found = read_string(get_address(variable) + offset, &read_byte);
        let zc = &program.zc[HEAD.len()..];
        assert_eq!(found, *expected, "{name}: {variable}+{offset}\n{zc}");
    }
    for (index, expected) in program.bits.iter().enumerate() {
        let found = read_byte(get_address(&format!("bits{index}")));
        let zc = &program.zc[HEAD.len()..];
        assert_eq!(found, *expected, "{name}: bits{index}\n{zc}");
    }
}

/// Verify random programs with strings.
#[test]
fn verify_random_strings() {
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

/// Verify that the library lends exactly as many bytes as it has, and restarts
/// the machine at the address 0 if more are needed.
#[test]
fn verify_limits() {
    let last = [("56", RETURN_ADDRESS), ("57", 0)];
    for platform in [Some("z80"), None] {
        for (index, (size, expected)) in last.into_iter().enumerate() {
            let source = format!(
                "import <strbuffer.zc>;
                section TEST {{ start = 0x4000; size = 0x8000; default; }}
                char* first; char* second;
                void main() {{
                    first = reserve_str(255);
                    release_str(first);
                    first = reserve_str(200);
                    second = reserve_str({size});
                }}"
            );
            let name = format!("strings_limit_{index}.zc");
            let steps = translate_source(&name, &source, platform);
            let (mut memory, names) = assemble_program(&steps).unwrap();
            memory.load_bytes(STACK, &RETURN_ADDRESS.to_le_bytes());
            let mut cpu = Cpu::new();
            cpu.registers.sp = STACK;
            cpu.registers.pc = names["main"];
            while ![0, RETURN_ADDRESS].contains(&cpu.registers.pc) {
                cpu.step(&mut memory);
            }
            assert_eq!(cpu.registers.pc, expected, "{platform:?}, {size}");
            let read_word = |name: &str| {
                let start = usize::from(names[name]);
                let bytes = [memory.bytes[start], memory.bytes[start + 1]];
                u16::from_le_bytes(bytes)
            };
            assert_eq!(read_word("first"), names["strbuffer"]);
            if expected != 0 {
                assert_eq!(read_word("second"), names["strbuffer"] + 200);
            }
        }
    }
}

/// Verify that buffers without a name do not disturb each other, although
/// those of different statements are at the same place.
#[test]
fn verify_shared_buffers() {
    let source = "import <strings.zc>;
        section TEST { start = 0x4000; size = 0x8000; default; }
        str[60] log = \"\"; str[24] last = \"\";
        str[8] wrap(const str a) { return $\"<{a}>\"; }
        u8 add(const str a) { log += a; return 1; }
        void join(const str a, const str b, const str c) {
            log += a; log += b; log += c;
        }
        void main() {
            u8 n = 7;
            join($\"{n}\", wrap($\"{n + 1}\"), $\"{n + 2}!\");
            if (wrap($\"{n}\") == $\"<{n}>\" && add($\"a{n}\") == 1) {
                join(wrap(\"b\"), $\"{n}\", wrap($\"c{n}\"));
            }
            if (wrap(\"x\") == $\"{n}\") { add(\"wrong\"); }
            else if (wrap($\"{n}\") != \"<8>\") { add($\"d{n}\"); }
            while (wrap($\"{n}\") != $\"<{9}>\") {
                n++;
                join($\"{n}\", \",\", wrap($\"e{n}\"));
            }
            for (add($\"f{n}\"); $\"{n}\" != wrap(\"\") && n < 11;
                    add(wrap(\"g\"))) {
                n++;
            }
            switch (add($\"h{n}\")) { case 1: add($\"i{n}\"); break;
                default: add(\"wrong\"); break; }
            last = wrap($\"{n}\") + last;
            last = $\"{n}\" + wrap(last);
        }";
    let source = &format!("#pragma warning(C1010, off)\n{source}");
    let expected = [
        ("log", "7<8>9!a7<b>7<c7>d78,<e8>9,<e9>f9<g><g>h11i11"),
        ("last", "11<<11>>"),
    ];
    let program = RandomProgram {
        zc: format!("{HEAD}{source}"),
        strings: expected
            .map(|(name, text)| (name.to_string(), 0, text.to_string()))
            .into(),
        bits: vec![],
    };
    for platform in [Some("z80"), None] {
        let steps = translate_source("strings_shared.zc", source, platform);
        // The interpreter gives each buffer memory of its own.
        if platform.is_none() {
            let (get_address, read_byte) = execute_program(&steps);
            verify_program(&program, "interpreter", get_address, read_byte);
        }
        let (get_address, read_byte) = run_program(&steps).unwrap();
        verify_program(&program, "emulator", get_address, read_byte);
    }
}

/// Verify the routine that writes a callback. It is only allowed to change what
/// it says, `DE` and `HL`.
#[test]
fn verify_callback_routine() {
    let source = "import <strings.zc>;
        section TEST { start = 0x4000; size = 0x8000; default; }
        void show(Piece get_piece) {}
        void main(const str a) { show(a); show(a); }";
    let steps = translate_source("strings_callback.zc", source, Some("z80"));
    let functions = prepare_functions(&steps);
    let functions = functions.iter().map(|found| found.as_ref().unwrap());
    let blocks = functions.flat_map(|function| &function.blocks);
    let calls = blocks.flat_map(|block| &block.steps);
    let changes = calls.filter_map(|step| match &step.kind {
        StepKind::Call(Call {
            function,
            convention,
            ..
        }) if *function == Called::Function(CALLBACK_WRITER.to_string()) => {
            convention.changes.clone()
        }
        _ => None,
    });
    let changes: Vec<Vec<_>> = changes
        .map(|list| list.iter().map(|register| register.name).collect())
        .collect();
    assert_eq!(changes, [["DE", "HL"]; 2]);
    let (mut memory, names) = assemble_program(&steps).unwrap();
    let mut cpu = Cpu::new();
    cpu.registers.set_hl(0x9000);
    cpu.registers.set_de(0x1234);
    cpu.registers.set_bc(0x5678);
    cpu.registers.set_af(0x9AFF);
    let kept = (cpu.registers.ix, cpu.registers.iy);
    run_function(&mut cpu, &mut memory, names["store_str_callback"]);
    let [low, high] = names["produce_str"].to_le_bytes();
    let bytes = [0x9000, 0x9001, 0x9002, 0x9003, 0x9004, 0x9005, 0x9006]
        .map(|address| memory.bytes[address]);
    assert_eq!(bytes, [0x21, 0x34, 0x12, 0xC3, low, high, 0]);
    assert_eq!(cpu.registers.get_bc(), 0x5678);
    assert_eq!(cpu.registers.get_af(), 0x9AFF);
    assert_eq!((cpu.registers.ix, cpu.registers.iy), kept);
}

/// Verify the largest size, where the counter has its largest value.
#[test]
fn verify_long_strings() {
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
        strings: [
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

/// Verify all lengths of a string in all widths, on both sides.
#[test]
fn verify_widths() {
    let source = "import <strings.zc>;
        section TEST { start = 0x4000; size = 0x8000; default; }
        void main() { u8 n = 1; str a = $\"{n,5}{n,-5}\"; }";
    for platform in [Some("z80"), None] {
        let steps = translate_source("strings_widths.zc", source, platform);
        let (mut memory, names) = assemble_program(&steps).unwrap();
        let mut cpu = Cpu::new();
        for width in (1..=20).chain([253, 254]) {
            for count in (0..=width).filter(|n| *n < 21 || n + 2 > width) {
                let letters = (b'a'..=b'z').cycle();
                let text: Vec<u8> = letters.take(count).collect();
                let shown = String::from_utf8_lossy(&text).into_owned();
                for (name, expected) in [
                    ("align_right", format!("{shown:>width$}")),
                    ("align_left", format!("{shown:<width$}")),
                ] {
                    let place = 0x2000_u16;
                    memory.load_bytes(place - 1, &[0xEE; 258]);
                    memory.load_bytes(place, &text);
                    let end = place + count as u16;
                    memory.load_bytes(end, &[0]);
                    cpu.registers.set_hl(end);
                    cpu.registers.a = (width - count + 1) as u8;
                    // In ZC, the third value is in E.
                    cpu.registers.c = width as u8;
                    cpu.registers.e = width as u8;
                    run_function(&mut cpu, &mut memory, names[name]);
                    let place = usize::from(place);
                    let found = read_string(place, |i| memory.bytes[i]);
                    let who = format!("{platform:?}: {name}, {count}, {width}");
                    assert_eq!(found, expected, "{who}");
                    let end = place + width;
                    assert_eq!(usize::from(cpu.registers.get_hl()), end);
                    assert_eq!(cpu.registers.a, 1, "{who}");
                    assert_eq!(memory.bytes[place - 1], 0xEE, "{who}");
                    assert_eq!(memory.bytes[end + 1], 0xEE, "{who}");
                }
            }
        }
    }
}

/// Verify the strings of numbers. In assembly, all of them are tried, and in ZC
/// some, as this takes longer.
#[test]
fn verify_numbers() {
    let source = "import <strings.zc>;
        section TEST { start = 0x4000; size = 0x8000; default; }
        void main() {
            u8 b = 1; i8 c = 1; u16 d = 1; i16 e = 1; str[99] a;
            a = $\"{b}{c}{d}{e}{b:D}{c:D}{d:D}{e:D}{b:X}{c:X}{d:X}{e:X}\";
        }";
    for (platform, step) in [(Some("z80"), 1), (None, 97)] {
        let steps = translate_source("strings_numbers.zc", source, platform);
        let (mut memory, names) = assemble_program(&steps).unwrap();
        let mut cpu = Cpu::new();
        for value in (0..=u16::MAX).step_by(step) {
            let digits = usize::from(value / 5 % 6);
            for (name, number, size) in [
                ("u16", i64::from(value), 6),
                ("i16", i64::from(value.cast_signed()), 7),
                ("u8", i64::from(value as u8), 4),
                ("i8", i64::from(value as i8), 5),
                ("u16_D", i64::from(value), 6),
                ("i16_D", i64::from(value.cast_signed()), 7),
                ("u8_D", i64::from(value as u8), 4),
                ("i8_D", i64::from(value as i8), 5),
                ("u16_X", i64::from(value), 5),
                ("i16_X", i64::from(value.cast_signed()), 5),
                ("u8_X", i64::from(value as u8), 3),
                ("i8_X", i64::from(value as i8), 3),
            ] {
                // Those with 8 bits have been tried with all digits by then.
                let is_short = name.contains('8');
                if is_short && step == 1 && value >= 0x100 * 30 {
                    continue;
                }
                let format = name.split_once('_').map(|(_, format)| format);
                let (most_decimal, bytes) =
                    if is_short { (3, 1) } else { (5, 2) };
                let digits = match format {
                    Some("X") => digits.min(2 * bytes),
                    _ => digits.min(most_decimal),
                };
                let text = match format {
                    Some(format) => write_number(number, bytes, format, digits),
                    None => number.to_string(),
                };
                cpu.registers.c = digits as u8;
                let name = &format!("format_{name}");
                // Sometimes there is less space, and sometimes more.
                let size = match value % 5 {
                    0 => (1 + value / 5 % 7).min(size),
                    1 => 200,
                    _ => size,
                };
                let place = 0x2000;
                memory.load_bytes(place, &[0xEE; 9]);
                cpu.registers.set_hl(place);
                cpu.registers.a = size as u8;
                cpu.registers.set_de(value);
                run_function(&mut cpu, &mut memory, names[name]);
                let place = usize::from(place);
                let found = read_string(place, |index| memory.bytes[index]);
                let expected = remove_rest(&text, size.into());
                assert_eq!(found, expected, "{platform:?}: {name}({number})");
                // The next piece goes on where the 0 is.
                let count = expected.len();
                let end = place + count;
                assert_eq!(usize::from(cpu.registers.get_hl()), end);
                let left = usize::from(size) - count;
                assert_eq!(usize::from(cpu.registers.a), left, "{number}");
                assert_eq!(memory.bytes[end + 1], 0xEE, "{name}({number})");
            }
        }
    }
}
