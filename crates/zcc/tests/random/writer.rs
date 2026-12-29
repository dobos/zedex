//! Writes random programs, each in ZC and in C++.
//!
//! C++ calculates with an `int` of 32 bits, and leaves open what comes first
//! in `a++ + a`. So the C++ version has a macro for each operator. It
//! calculates each side into a variable of its own, the left one first, and
//! converts as ZC does.
//!
//! No program can run forever: each loop has a counter that nothing else
//! changes.

use crate::numbers::RandomSource;

/// The types of numbers.
const KINDS: [&str; 4] = ["u8", "i8", "u16", "i16"];
/// How many functions a program has that others call.
const HELPER_COUNT: usize = 6;
/// How many of them call nothing themselves.
const LEAF_COUNT: usize = 3;
/// The function that can have the same parameters as the one before it.
const TWIN: usize = 2;
/// How many functions a program has at most that are compared.
const FUNCTION_COUNT: usize = 20;
/// No more functions are added to a program with so many characters. Its code
/// needs two to three bytes for each, and has to fit into memory.
const MAXIMUM_LENGTH: usize = 14_000;
/// With how many different arguments each function is called.
const CALL_COUNT: usize = 10;
/// The global arrays with their types and sizes. Bytes can also be reached
/// with a calculated index.
const ARRAYS: [(&str, &str, usize); 2] = [("ga", "u8", 8), ("gw", "i16", 3)];

/// What each C++ program begins with.
const MACROS: &str = r"
#include <cstdint>
#include <cstdio>
#include <type_traits>
typedef uint8_t u8; typedef int8_t i8;
typedef uint16_t u16; typedef int16_t i16;
template<class A, class B> struct Common {
  static constexpr bool has_word =
    std::is_same_v<A, u16> || std::is_same_v<B, u16>;
  using wide = std::conditional_t<has_word, u16, i16>;
  using type = std::conditional_t<!WIDE && std::is_same_v<A, B>, A, wide>;
};
#define KIND(a, b) typename Common<decltype(a), decltype(b)>::type
#define BINARY(p, o, q) ({ auto x_ = (p); auto y_ = (q); \
  using k = KIND(x_, y_); (k)((long long)(k)x_ o (long long)(k)y_); })
#define COMPARE(p, o, q) ({ auto x_ = (p); auto y_ = (q); \
  using k = KIND(x_, y_); (bool)((k)x_ o (k)y_); })
#define LOGIC(p, o, q) ({ bool x_ = (p); bool y_ = (q); (bool)(x_ o y_); })
#define COUNT(y) ({ long long n_ = (u16)(y); n_ > 31 ? 31 : n_; })
#define SHIFT(p, o, q) ({ auto x_ = (p); auto y_ = (q); \
  using k = KIND(x_, x_); (k)((long long)(k)x_ o COUNT(y_)); })
#define UNARY(o, p) ({ auto x_ = (p); using k = KIND(x_, x_); \
  (k)(o (long long)(k)x_); })
#define ASSIGN(x, t, q) ({ t y_ = (t)(q); x = y_; (t)x; })
#define CHANGE(x, o, t, q) ({ t x_ = x; t y_ = (t)(q); \
  x = (t)((long long)x_ o (long long)y_); (t)x; })
#define CHANGE_SHIFT(x, o, t, q) ({ t x_ = x; auto y_ = (q); \
  x = (t)((long long)x_ o COUNT(y_)); (t)x; })
#define FIRST(o, x, t) ({ o x; (t)x; })
";

/// A piece of a program in both languages.
#[derive(Clone)]
struct Pair {
    zc: String,
    c: String,
}

impl Pair {
    /// Make a piece that is the same in both languages.
    ///
    /// # Arguments
    /// * `text` - The text.
    ///
    /// # Returns
    /// The piece.
    fn from_text(text: impl Into<String>) -> Self {
        let zc = text.into();
        Self { c: zc.clone(), zc }
    }
}

/// A variable is anything that can stand on the left of `=`.
#[derive(Clone)]
struct Variable {
    text: String,
    kind: &'static str,
}

/// An observed place is a part of a global variable that is compared after
/// each call.
pub struct ObservedPlace {
    /// How it is written in the source.
    pub text: String,
    /// The variable.
    pub name: &'static str,
    /// How many bytes behind its beginning.
    pub offset: usize,
    pub kind: &'static str,
}

/// A call has the name of a function and its arguments.
pub struct Call {
    pub name: String,
    pub arguments: Vec<i64>,
}

/// A program in both languages, and what is done with it.
pub struct RandomProgram {
    pub zc: String,
    /// It prints all results, and what is in the observed places.
    pub c: String,
    /// The text of each function in ZC.
    pub functions: Vec<String>,
    pub calls: Vec<Call>,
    pub places: Vec<ObservedPlace>,
}

/// Where a statement is, which decides what can be left.
#[derive(Clone, Default)]
struct Surroundings {
    is_in_loop: bool,
    is_in_switch: bool,
    /// The later cases of the innermost `switch`, as they are written behind
    /// `goto`.
    later_cases: Vec<Pair>,
}

/// A helper is a function that others call.
#[derive(Clone)]
struct Helper {
    name: String,
    result: &'static str,
    /// Where the result travels, such as `[returns(BC)]`, or an empty text.
    attribute: String,
    parameters: Vec<HelperParameter>,
    /// Another function that is called in the same way.
    twin: Option<String>,
}

/// A helper parameter has a type, and goes in or comes out.
#[derive(Clone)]
struct HelperParameter {
    kind: &'static str,
    is_output: bool,
    /// Where it travels, such as `[register(D)]`, or an empty text.
    attribute: String,
}

/// A writer has the function that is written now.
struct FunctionWriter<'a> {
    random: &'a mut RandomSource,
    /// Numbers for new names.
    names: usize,
    result: &'static str,
    /// What can be called.
    helpers: Vec<Helper>,
    /// All that can be used at this place.
    variables: Vec<Variable>,
    text: Pair,
}

/// Write a program.
///
/// # Arguments
/// * `seed` - Each seed has its own program.
///
/// # Returns
/// The program.
pub fn write_program(seed: u64) -> RandomProgram {
    let mut random = RandomSource::new(seed);
    let is_wide = seed % 2 == 1;
    let mut zc = String::from(
        "#pragma fallthrough on\n#pragma unreturned on\n\
         import <arithmetic.zc>;\n\
         section TEST { start = 0x4000; size = 0xB000; default; }\n",
    );
    if is_wide {
        zc += "#pragma wide on\n";
    }
    let mut c = format!("#define WIDE {is_wide}{MACROS}");
    let (places, reset) = write_globals(&mut random, &mut zc, &mut c);

    let mut helpers: Vec<Helper> = vec![];
    for index in 0..HELPER_COUNT {
        // Not too deep, because all of this can be in loops.
        let known = if index < LEAF_COUNT { 0 } else { LEAF_COUNT };
        let known = helpers[..known].to_vec();
        let mut helper = select_helper(&mut random, index);
        // Two that are called in the same way, so one pointer fits both.
        if index == TWIN && random.is_chosen(60) {
            helper = helpers[index - 1].clone();
            helper.name = format!("help{index}");
            helper.twin = Some(format!("help{}", index - 1));
        }
        let writer = FunctionWriter {
            result: helper.result,
            random: &mut random,
            names: 0,
            helpers: known,
            variables: vec![],
            text: Pair::from_text(""),
        };
        let text = writer.write_helper(&helper, &places);
        zc += &text.zc;
        c += &text.c;
        write_pointer(&helper, &mut zc, &mut c);
        helpers.push(helper);
    }

    let mut functions = vec![];
    let mut calls = vec![];
    let mut main = String::new();
    for index in 0..FUNCTION_COUNT {
        if zc.len() > MAXIMUM_LENGTH {
            break;
        }
        let name = format!("fun{index}");
        let count = random.select_number(1, 7);
        let parameters: Vec<_> = (0..count)
            .map(|index| Variable {
                text: format!("p{index}"),
                kind: random.select(&KINDS),
            })
            .collect();
        for _ in 0..CALL_COUNT {
            let kinds = parameters.iter().map(|parameter| parameter.kind);
            let arguments: Vec<_> =
                kinds.map(|kind| select_value(&mut random, kind)).collect();
            let texts: Vec<_> =
                arguments.iter().map(ToString::to_string).collect();
            let call = format!("{name}({})", texts.join(", "));
            main += &format!("reset(); show({call});\n");
            let name = name.clone();
            calls.push(Call { name, arguments });
        }
        let writer = FunctionWriter {
            result: random.select(&KINDS),
            random: &mut random,
            names: 0,
            helpers: helpers.clone(),
            variables: vec![],
            text: Pair::from_text(""),
        };
        let text = writer.write_function(&name, parameters, &places);
        zc += &text.zc;
        c += &text.c;
        functions.push(text.zc);
    }
    let shown: Vec<_> = places
        .iter()
        .map(|place| format!("(int){}", place.text))
        .collect();
    let format = " %d".repeat(shown.len());
    c += &format!(
        "void reset() {{ {reset} }}\n\
         void show(int result) {{ printf(\"%d{format}\\n\", result, {}); }}\n\
         int main() {{\n{main}}}\n",
        shown.join(", ")
    );
    for (index, place) in places.iter().enumerate() {
        let ObservedPlace { text, kind, .. } = place;
        zc += &format!("{kind} see{index}() {{ return {text}; }}\n");
    }
    RandomProgram {
        zc,
        c,
        functions,
        calls,
        places,
    }
}

/// Select what a helper gets and gives back.
///
/// # Arguments
/// * `random` - The random numbers.
/// * `index` - Its number.
///
/// # Returns
/// The helper, with up to 7 arguments and 2 further results.
fn select_helper(random: &mut RandomSource, index: usize) -> Helper {
    let mut parameters = vec![];
    for (is_output, count) in [(false, 7), (true, 2)] {
        for _ in 0..random.select_number(0, count) {
            let kind = random.select(&KINDS);
            let last = parameters.len() as i64;
            let place = random.select_number(0, last) as usize;
            let attribute = String::new();
            let parameter = HelperParameter {
                kind,
                is_output,
                attribute,
            };
            parameters.insert(place, parameter);
        }
    }
    let mut helper = Helper {
        name: format!("help{index}"),
        result: random.select(&KINDS),
        attribute: String::new(),
        parameters,
        twin: None,
    };
    // Every second one is called in the usual way.
    if index % 2 == 1 {
        select_registers(random, &mut helper);
    }
    helper
}

/// Write a type for the address of a helper, and a global variable with it.
///
/// # Arguments
/// * `helper` - The function. The type is `Type3` for `help3`, and the
///   variable `point3`.
/// * `zc` - The program in ZC so far.
/// * `c` - The same in C++.
fn write_pointer(helper: &Helper, zc: &mut String, c: &mut String) {
    let Helper { name, result, .. } = helper;
    let number = name.trim_start_matches("help");
    let (mut zc_kinds, mut c_kinds) = (vec![], vec![]);
    for parameter in &helper.parameters {
        let HelperParameter {
            kind, attribute, ..
        } = parameter;
        let (word, sign) = match parameter.is_output {
            true => ("out ", "&"),
            false => ("", ""),
        };
        zc_kinds.push(format!("{attribute}{word}{kind}"));
        c_kinds.push(format!("{kind}{sign}"));
    }
    let attribute = &helper.attribute;
    *zc += &format!(
        "{attribute}function {result} Type{number}({});\n\
         Type{number} point{number} = {name};\n",
        zc_kinds.join(", ")
    );
    *c += &format!(
        "typedef {result} (*Type{number})({});\n\
         Type{number} point{number} = {name};\n",
        c_kinds.join(", ")
    );
}

/// Select registers for some of the values that travel. ZC has the same rules
/// for all functions, so this only appears in ZC.
///
/// # Arguments
/// * `random` - The random numbers.
/// * `helper` - The function. Its attributes are written.
fn select_registers(random: &mut RandomSource, helper: &mut Helper) {
    let mut select = |kind: &str, taken: &mut String| {
        let names: &[&str] = match get_size(kind) {
            1 => &["A", "B", "C", "D", "E", "H", "L"],
            _ => &["BC", "DE", "HL"],
        };
        let name = random.select(names);
        let is_taken = name.chars().any(|letter| taken.contains(letter));
        if is_taken || random.select_number(0, 1) == 0 {
            return None;
        }
        *taken += name;
        Some(name)
    };
    let (mut inputs, mut outputs) = (String::new(), String::new());
    if let Some(name) = select(helper.result, &mut outputs) {
        helper.attribute = format!("[returns({name})] ");
    } else {
        outputs += match get_size(helper.result) {
            1 => "A",
            _ => "HL",
        };
    }
    for parameter in &mut helper.parameters {
        let taken = if parameter.is_output {
            &mut outputs
        } else {
            &mut inputs
        };
        if let Some(name) = select(parameter.kind, taken) {
            parameter.attribute = format!("[register({name})] ");
        }
    }
    let mut inputs = helper.parameters.iter_mut();
    let first = inputs.find(|p| !p.is_output && p.attribute.is_empty());
    if let Some(parameter) = first
        && random.select_number(0, 3) == 0
    {
        parameter.attribute = "[stack] ".into();
    }
}

/// Write the global variables.
///
/// # Arguments
/// * `random` - The random numbers.
/// * `zc` - The program in ZC so far.
/// * `c` - The same in C++.
///
/// # Returns
/// The places to be observed, and statements in C++ that give the start
/// values.
fn write_globals(
    random: &mut RandomSource,
    zc: &mut String,
    c: &mut String,
) -> (Vec<ObservedPlace>, String) {
    let mut places = vec![];
    let mut reset = String::new();
    for (name, kind) in ["g1", "g2", "g3", "g4"].into_iter().zip(KINDS) {
        let value = select_value(random, kind);
        *zc += &format!("{kind} {name} = {value};\n");
        *c += &format!("{kind} {name};\n");
        reset += &format!("{name} = {value}; ");
        places.push(ObservedPlace {
            text: name.into(),
            name,
            offset: 0,
            kind,
        });
    }
    for (name, kind, count) in ARRAYS {
        let mut values = vec![];
        for index in 0..count {
            let value = select_value(random, kind);
            let text = format!("{name}[{index}]");
            values.push(value.to_string());
            reset += &format!("{text} = {value}; ");
            places.push(ObservedPlace {
                text,
                name,
                offset: index * get_size(kind),
                kind,
            });
        }
        let values = values.join(", ");
        *zc += &format!("{kind}[{count}] {name} = {{ {values} }};\n");
        *c += &format!("{kind} {name}[{count}];\n");
    }
    let index = random.select_number(0, 7);
    *zc += &format!("u8* gp = &ga[{index}];\n");
    *c += &format!("u8* gp = &ga[{index}];\n");
    (places, reset)
}

/// Get the size of a type.
///
/// # Arguments
/// * `kind` - The type.
///
/// # Returns
/// The number of bytes.
pub fn get_size(kind: &str) -> usize {
    if kind.ends_with("16") { 2 } else { 1 }
}

/// Select a value. Those at the ends of a type are more frequent, because
/// most mistakes are there.
///
/// # Arguments
/// * `random` - The random numbers.
/// * `kind` - The type.
///
/// # Returns
/// The value.
fn select_value(random: &mut RandomSource, kind: &str) -> i64 {
    let (first, last) = match kind {
        "u8" => (0, 0xFF),
        "i8" => (-0x80, 0x7F),
        "u16" => (0, 0xFFFF),
        _ => (-0x8000, 0x7FFF),
    };
    if random.is_chosen(40) {
        return random.select_number(first, last);
    }
    let special = [first, first + 1, last, last - 1, 0, 1, -1, 127, 128, 256];
    let value = random.select(&special);
    if (first..=last).contains(&value) {
        value
    } else {
        last / 2 + 1
    }
}

impl FunctionWriter<'_> {
    /// Write a function that others call.
    ///
    /// # Arguments
    /// * `helper` - What it gets and gives back.
    /// * `places` - The global variables.
    ///
    /// # Returns
    /// The function.
    fn write_helper(
        mut self,
        helper: &Helper,
        places: &[ObservedPlace],
    ) -> Pair {
        let (mut zc, mut c) = (vec![], vec![]);
        let (mut inputs, mut outputs) = (vec![], vec![]);
        for (index, parameter) in helper.parameters.iter().enumerate() {
            let kind = parameter.kind;
            let text = format!("p{index}");
            let attribute = &parameter.attribute;
            if parameter.is_output {
                zc.push(format!("{attribute}out {kind} {text}"));
                c.push(format!("{kind}& {text}"));
                outputs.push(Variable { text, kind });
            } else {
                zc.push(format!("{attribute}{kind} {text}"));
                c.push(format!("{kind} {text}"));
                inputs.push(Variable { text, kind });
            }
        }
        let Helper {
            name,
            result,
            attribute,
            ..
        } = helper;
        self.add(
            &format!("{attribute}{result} {name}({}) {{\n", zc.join(", ")),
            &format!("{result} {name}({}) {{\n", c.join(", ")),
        );
        self.variables = inputs;
        self.add_globals(places);
        // Each way out needs a value for all of them.
        for variable in outputs {
            let value = self.build_value(2, false);
            let Variable { text, kind } = &variable;
            self.add(
                &format!("{text} = ({kind})({});\n", value.zc),
                &format!("{text} = ({kind})({});\n", value.c),
            );
            self.variables.push(variable);
        }
        self.write_body(1)
    }

    /// Add some global variables to those that can be used. Not all of them,
    /// so that the parameters are used often enough.
    ///
    /// # Arguments
    /// * `places` - All of them.
    fn add_globals(&mut self, places: &[ObservedPlace]) {
        for _ in 0..3 {
            let place = &places[self.random.select_number(0, 14) as usize];
            self.variables.push(Variable {
                text: place.text.clone(),
                kind: place.kind,
            });
        }
        self.variables.push(Variable {
            text: "(*gp)".into(),
            kind: "u8",
        });
    }

    /// Write what a function does.
    ///
    /// # Arguments
    /// * `depth` - How deep blocks can lie in it.
    ///
    /// # Returns
    /// The whole function.
    fn write_body(mut self, depth: i64) -> Pair {
        let result = self.result;
        self.write_statements(depth, &Surroundings::default());
        let value = self.build_value(2, false);
        self.add(
            &format!("return ({result})({});\n}}\n", value.zc),
            &format!("return ({result})({});\n}}\n", value.c),
        );
        self.text
    }

    /// Build a call of a helper.
    ///
    /// # Arguments
    /// * `depth` - How deep calculations can lie in its arguments.
    ///
    /// # Returns
    /// The call. In C++, further results go to variables of their own first,
    /// and are stored when the function is done.
    fn build_call(&mut self, depth: i64) -> Pair {
        let helper = self.random.select(&self.helpers);
        let name = &helper.name;
        // Some calls go through a pointer. It is calculated before
        // the arguments.
        let called = match (self.random.select_number(0, 3), &helper.twin) {
            (0, _) => Pair::from_text(name.replace("help", "point")),
            (1, Some(twin)) => {
                let condition = self.build_condition(depth);
                Pair {
                    zc: format!("(({}) ? {name} : {twin})", condition.zc),
                    c: format!("(({}) ? {name} : {twin})", condition.c),
                }
            }
            _ => Pair::from_text(name.as_str()),
        };
        let (mut zc, mut names) = (vec![], vec![]);
        let (mut start, mut end) = (String::new(), String::new());
        for (index, parameter) in helper.parameters.iter().enumerate() {
            let kind = parameter.kind;
            let name = format!("a{index}_");
            if parameter.is_output {
                start += &format!("{kind} {name}; ");
                let variables = self.variables.iter();
                let possible: Vec<_> =
                    variables.filter(|v| v.kind == kind).cloned().collect();
                if possible.is_empty() || self.random.is_chosen(20) {
                    zc.push("out".to_string());
                } else {
                    let target = self.random.select(&possible).text;
                    end += &format!("{target} = {name}; ");
                    zc.push(format!("out {target}"));
                }
            } else {
                let value = self.build_value(depth, true);
                start += &format!("{kind} {name} = ({kind})({}); ", value.c);
                zc.push(format!("({kind})({})", value.zc));
            }
            names.push(name);
        }
        let names = names.join(", ");
        Pair {
            zc: format!("{}({})", called.zc, zc.join(", ")),
            c: format!(
                "({{ auto f_ = {}; {start}auto r_ = f_({names}); {end}r_; }})",
                called.c
            ),
        }
    }

    /// Write a whole function.
    ///
    /// # Arguments
    /// * `name` - Its name.
    /// * `parameters` - Its parameters.
    /// * `places` - The global variables.
    ///
    /// # Returns
    /// The function.
    fn write_function(
        mut self,
        name: &str,
        parameters: Vec<Variable>,
        places: &[ObservedPlace],
    ) -> Pair {
        let list: Vec<_> = parameters
            .iter()
            .map(|parameter| format!("{} {}", parameter.kind, parameter.text))
            .collect();
        let result = self.result;
        self.add_both(&format!("{result} {name}({}) {{\n", list.join(", ")));
        self.variables = parameters;
        self.add_globals(places);
        let depth = self.random.select_number(1, 3);
        self.write_body(depth)
    }

    /// Add a text to the function.
    ///
    /// # Arguments
    /// * `zc` - The text in ZC.
    /// * `c` - The same in C++.
    fn add(&mut self, zc: &str, c: &str) {
        self.text.zc += zc;
        self.text.c += c;
    }

    /// Add a text that is the same in both languages.
    ///
    /// # Arguments
    /// * `text` - The text.
    fn add_both(&mut self, text: &str) {
        self.add(text, text);
    }

    /// Create a name.
    ///
    /// # Arguments
    /// * `letter` - Its first letter.
    ///
    /// # Returns
    /// A name that the function does not have yet.
    fn create_name(&mut self, letter: char) -> String {
        self.names += 1;
        format!("{letter}{}", self.names)
    }

    /// Write statements between `{` and `}`.
    ///
    /// # Arguments
    /// * `depth` - How deep blocks can lie in it.
    /// * `surroundings` - Where it is.
    fn write_block(&mut self, depth: i64, surroundings: &Surroundings) {
        self.add_both("{\n");
        let count = self.variables.len();
        self.write_statements(depth, surroundings);
        self.variables.truncate(count);
        self.add_both("}\n");
    }

    /// Write some statements.
    ///
    /// # Arguments
    /// * `depth` - How deep blocks can lie in them.
    /// * `surroundings` - Where they are.
    fn write_statements(&mut self, depth: i64, surroundings: &Surroundings) {
        for _ in 0..self.random.select_number(1, 4) {
            let inner = depth - 1;
            match self.random.select_number(0, 99) {
                0..20 => self.write_variable(),
                20..28 => self.write_pointer(),
                28..34 => self.write_array(),
                34..50 if depth > 0 => self.write_if(inner, surroundings),
                50..66 if depth > 0 => self.write_loop(inner),
                66..76 if depth > 0 => {
                    self.write_switch(inner, surroundings);
                }
                76..84 => self.write_exit(surroundings),
                _ => {
                    let depth = self.random.select_number(1, 3);
                    let change = self.build_change(depth);
                    self.add(
                        &format!("{};\n", strip_brackets(&change.zc)),
                        &format!("{};\n", change.c),
                    );
                }
            }
        }
    }

    /// Write a new variable.
    fn write_variable(&mut self) {
        let kind = self.random.select(&KINDS);
        let depth = self.random.select_number(0, 3);
        let value = self.build_value(depth, false);
        let text = self.create_name('l');
        self.add(
            &format!("{kind} {text} = ({kind})({});\n", value.zc),
            &format!("{kind} {text} = ({kind})({});\n", value.c),
        );
        self.variables.push(Variable { text, kind });
    }

    /// Write a pointer to a variable, which then has two names.
    fn write_pointer(&mut self) {
        let Variable { text, kind } = self.random.select(&self.variables);
        let name = self.create_name('q');
        self.add_both(&format!("{kind}* {name} = &{text};\n"));
        let text = format!("(*{name})");
        self.variables.push(Variable { text, kind });
    }

    /// Write an array of bytes in the frame. The large one is not completely
    /// in reach of `IX`.
    fn write_array(&mut self) {
        let size = self.random.select(&[8, 40, 200]);
        let (name, index) = (self.create_name('m'), self.create_name('n'));
        let [first, second, third] =
            [(); 3].map(|()| self.build_value(1, false));
        self.add(
            &format!(
                "u8[{size}] {name}; {name}[1] = (u8)({}); \
                 u8 {index} = (u8)({}); {name}[{index} & 1] = (u8)({});\n",
                first.zc, second.zc, third.zc
            ),
            &format!(
                "u8 {name}[{size}]; {name}[1] = (u8)({}); \
                 u8 {index} = (u8)({}); {name}[{index} & 1] = (u8)({});\n",
                first.c, second.c, third.c
            ),
        );
        self.variables.push(Variable {
            text: format!("{name}[1]"),
            kind: "u8",
        });
    }

    /// Write `if` with some `else if`.
    ///
    /// # Arguments
    /// * `depth` - How deep blocks can lie in its blocks.
    /// * `surroundings` - Where it is.
    fn write_if(&mut self, depth: i64, surroundings: &Surroundings) {
        for index in 0..self.random.select_number(1, 3) {
            let condition = self.build_condition(2);
            let start = if index > 0 { "else if" } else { "if" };
            self.add(
                &format!("{start} ({}) ", condition.zc),
                &format!("{start} ({}) ", condition.c),
            );
            self.write_block(depth, surroundings);
        }
        if self.random.is_chosen(50) {
            self.add_both("else ");
            self.write_block(depth, surroundings);
        }
    }

    /// Write a loop with up to five rounds.
    ///
    /// # Arguments
    /// * `depth` - How deep blocks can lie in its block.
    fn write_loop(&mut self, depth: i64) {
        let name = self.create_name('k');
        let count = self.random.select_number(0, 5);
        let condition = self.build_condition(1);
        let surroundings = Surroundings {
            is_in_loop: true,
            ..Surroundings::default()
        };
        let (start, end) = match self.random.select_number(0, 3) {
            0 => {
                let change = self.build_change(1);
                let head = format!("for (u8 {name} = 0; {name} < {count} && ");
                let start = Pair {
                    zc: format!(
                        "{head}({}); {name}++, {}) ",
                        condition.zc,
                        strip_brackets(&change.zc)
                    ),
                    c: format!(
                        "{head}({}); {name}++, {}) ",
                        condition.c, change.c
                    ),
                };
                (start, Pair::from_text(""))
            }
            1 => {
                let start = format!(
                    "{{ u8 {name} = 0; while (true) {{ \
                     if (++{name} > {count}) {{ break; }}\n"
                );
                (Pair::from_text(start), Pair::from_text("} }\n"))
            }
            2 => {
                let head = format!("{{ u8 {name} = 0; while ((");
                let tail = format!(") && {name}++ < {count}) ");
                let start = Pair {
                    zc: format!("{head}{}{tail}", condition.zc),
                    c: format!("{head}{}{tail}", condition.c),
                };
                (start, Pair::from_text("}\n"))
            }
            _ => {
                let start = format!("{{ u8 {name} = 0; do ");
                let head = format!("while ({name}++ < {count} && (");
                let end = Pair {
                    zc: format!("{head}{})); }}\n", condition.zc),
                    c: format!("{head}{})); }}\n", condition.c),
                };
                (Pair::from_text(start), end)
            }
        };
        self.add(&start.zc, &start.c);
        self.write_block(depth, &surroundings);
        self.add(&end.zc, &end.c);
    }

    /// Write `switch`. In C++, `goto case` jumps to a label.
    ///
    /// # Arguments
    /// * `depth` - How deep blocks can lie in its blocks.
    /// * `surroundings` - Where it is.
    fn write_switch(&mut self, depth: i64, surroundings: &Surroundings) {
        let label = self.create_name('L');
        let value = self.build_value(2, false);
        // The value has only the bits of a mask, so that it often is one of
        // the cases. The pattern moves them to any place. Together, there are
        // cases side by side and far from each other.
        let kind = self.random.select(&KINDS);
        let (masks, limit) = match kind {
            "u8" | "i8" => ([7, 15, 0x33], 0xFF),
            _ => ([7, 0x133, 0x8181], 0xFFFF),
        };
        let mask = self.random.select(&masks);
        let pattern = self.random.select_number(0, limit);
        let convert = |number: i64| match kind {
            "i8" => i64::from(number as i8),
            "i16" => i64::from(number as i16),
            _ => number,
        };
        let start = convert(pattern);
        self.add(
            &format!(
                "switch (({kind})(({kind})({} & (u16){mask}) ^ \
                 ({kind})({start}))) {{\n",
                value.zc
            ),
            &format!(
                "switch (({kind})BINARY(({kind})BINARY({}, &, (u16){mask}), \
                 ^, ({kind})({start}))) {{\n",
                value.c
            ),
        );
        let chance = self.random.select(&[30, 90]);
        let mut cases: Vec<_> = (0..=mask)
            .filter(|number| number & !mask == 0)
            .filter(|_| self.random.is_chosen(chance))
            .map(|number| Pair {
                zc: format!("case {}", convert(number ^ pattern)),
                c: format!("{label}_{number}"),
            })
            .collect();
        let is_large = cases.len() > 6;
        let place = self.random.select_number(0, cases.len() as i64);
        cases.insert(
            place as usize,
            Pair {
                zc: "default".into(),
                c: format!("{label}_default"),
            },
        );
        for (index, case) in cases.iter().enumerate() {
            let label = &case.c;
            self.add(
                &format!("{}:\n", case.zc),
                &format!("{}: {label}: __attribute__((unused));\n", case.zc),
            );
            let later_cases = cases[index + 1..].to_vec();
            let is_last = later_cases.is_empty();
            let inner = Surroundings {
                is_in_loop: surroundings.is_in_loop,
                is_in_switch: true,
                later_cases,
            };
            // Otherwise the program would get too long.
            if !is_large || self.random.is_chosen(40) {
                self.write_block(depth, &inner);
            }
            if is_last || self.random.is_chosen(70) {
                self.add_both("break;\n");
            }
        }
        self.add_both("}\n");
    }

    /// Write a statement that leaves this place under a condition.
    ///
    /// # Arguments
    /// * `surroundings` - Where it is.
    fn write_exit(&mut self, surroundings: &Surroundings) {
        let result = self.result;
        let value = self.build_value(1, false);
        let mut exits = vec![Pair {
            zc: format!("return ({result})({});", value.zc),
            c: format!("return ({result})({});", value.c),
        }];
        if surroundings.is_in_loop {
            exits.push(Pair::from_text("continue;"));
        }
        if surroundings.is_in_loop || surroundings.is_in_switch {
            exits.push(Pair::from_text("break;"));
        }
        let cases = surroundings.later_cases.iter();
        exits.extend(cases.map(|case| Pair {
            zc: format!("goto {};", case.zc),
            c: format!("goto {};", case.c),
        }));
        let exit = self.random.select(&exits);
        let condition = self.build_condition(1);
        self.add(
            &format!("if ({}) {{ {} }}\n", condition.zc, exit.zc),
            &format!("if ({}) {{ {} }}\n", condition.c, exit.c),
        );
    }

    /// Build a calculation.
    ///
    /// # Arguments
    /// * `depth` - How deep others can lie in it.
    /// * `can_be_constant` - Whether it can be only a number. One of two sides
    ///   must not, because then there would be nothing to calculate.
    ///
    /// # Returns
    /// The calculation.
    fn build_value(&mut self, depth: i64, can_be_constant: bool) -> Pair {
        if can_be_constant && self.random.is_chosen(12) {
            let kind = self.random.select(&KINDS);
            let number = self.random.select_number(0, 100);
            return Pair::from_text(format!("(({kind}){number})"));
        }
        if depth <= 0 || self.random.is_chosen(20) {
            return Pair::from_text(self.random.select(&self.variables).text);
        }
        let inner = depth - 1;
        if !self.helpers.is_empty() && self.random.is_chosen(10) {
            return self.build_call(inner);
        }
        let choice = self.random.select_number(0, 99);
        if choice >= 72 {
            return self.build_change(depth);
        }
        if choice >= 66 {
            let condition = self.build_condition(inner);
            let kind = self.random.select(&KINDS);
            let first = self.build_value(inner, false);
            let second = self.build_value(inner, false);
            let combine = |condition, first, second| {
                format!("(({condition}) ? ({kind}){first} : ({kind}){second})")
            };
            return Pair {
                zc: combine(condition.zc, first.zc, second.zc),
                c: combine(condition.c, first.c, second.c),
            };
        }
        let value = self.build_value(inner, false);
        match choice {
            0..40 => {
                let operators = ["+", "-", "&", "|", "^", "*", "/", "%"];
                let operator = self.random.select(&operators);
                let is_division = ["/", "%"].contains(&operator);
                let mut second = self.build_value(inner, !is_division);
                if is_division {
                    // Never 0.
                    second = Pair {
                        zc: format!("({} | (u8)1)", second.zc),
                        c: format!("BINARY({}, |, (u8)1)", second.c),
                    };
                }
                Pair {
                    zc: format!("({} {operator} {})", value.zc, second.zc),
                    c: format!("BINARY({}, {operator}, {})", value.c, second.c),
                }
            }
            40..48 => {
                let operator = self.random.select(&["<<", ">>"]);
                let count = self.build_count(inner);
                Pair {
                    zc: format!("({} {operator} {})", value.zc, count.zc),
                    c: format!("SHIFT({}, {operator}, {})", value.c, count.c),
                }
            }
            48..54 => {
                let operator = self.random.select(&["-", "~"]);
                Pair {
                    zc: format!("({operator}({}))", value.zc),
                    c: format!("UNARY({operator}, {})", value.c),
                }
            }
            54..60 => {
                let kind = self.random.select(&KINDS);
                Pair {
                    zc: format!("(({kind})({}))", value.zc),
                    c: format!("(({kind})({}))", value.c),
                }
            }
            _ => Pair {
                zc: format!("ga[(u8)({}) & (u8)7]", value.zc),
                c: format!("ga[(u8)({}) & (u8)7]", value.c),
            },
        }
    }

    /// Build the right side of a shift.
    ///
    /// # Arguments
    /// * `depth` - How deep calculations can lie in it.
    ///
    /// # Returns
    /// A number, or a calculation.
    fn build_count(&mut self, depth: i64) -> Pair {
        if self.random.is_chosen(50) {
            return self.build_value(depth, false);
        }
        let number = self.random.select_number(0, 15);
        Pair {
            zc: number.to_string(),
            c: format!("(u8){number}"),
        }
    }

    /// Build a calculation that changes a variable, in brackets.
    ///
    /// # Arguments
    /// * `depth` - How deep others can lie in it.
    ///
    /// # Returns
    /// The calculation.
    fn build_change(&mut self, depth: i64) -> Pair {
        let Variable { text, kind } = self.random.select(&self.variables);
        let choice = self.random.select_number(0, 99);
        if choice < 35 {
            let operator = self.random.select(&["++", "--"]);
            return Pair::from_text(format!("({text}{operator})"));
        }
        if choice < 50 {
            let operator = self.random.select(&["++", "--"]);
            return Pair {
                zc: format!("({operator}{text})"),
                c: format!("FIRST({operator}, {text}, {kind})"),
            };
        }
        if choice < 58 {
            let operator = self.random.select(&["<<", ">>"]);
            let count = self.build_count(depth - 1);
            let c = &count.c;
            return Pair {
                zc: format!("({text} {operator}= {})", count.zc),
                c: format!("CHANGE_SHIFT({text}, {operator}, {kind}, {c})"),
            };
        }
        let Pair { zc, c } = self.build_value(depth - 1, false);
        if choice < 80 {
            return Pair {
                zc: format!("({text} = ({kind})({zc}))"),
                c: format!("ASSIGN({text}, {kind}, {c})"),
            };
        }
        let operators = ["+", "-", "&", "|", "^", "*"];
        let operator = self.random.select(&operators);
        Pair {
            zc: format!("({text} {operator}= ({kind})({zc}))"),
            c: format!("CHANGE({text}, {operator}, {kind}, {c})"),
        }
    }

    /// Build a condition.
    ///
    /// # Arguments
    /// * `depth` - How deep others can lie in it.
    ///
    /// # Returns
    /// The condition.
    fn build_condition(&mut self, depth: i64) -> Pair {
        let inner = depth - 1;
        let choice = self.random.select_number(0, 99);
        if depth > 0 && choice < 45 {
            let first = self.build_condition(inner);
            if choice < 10 {
                return Pair {
                    zc: format!("!({})", first.zc),
                    c: format!("!({})", first.c),
                };
            }
            let second = self.build_condition(inner);
            if choice < 30 {
                let operator = self.random.select(&["&&", "||"]);
                let combine = |first, second| {
                    format!("(({first}) {operator} ({second}))")
                };
                return Pair {
                    zc: combine(first.zc, second.zc),
                    c: combine(first.c, second.c),
                };
            }
            let operator = self.random.select(&["&", "|", "^"]);
            return Pair {
                zc: format!("(({}) {operator} ({}))", first.zc, second.zc),
                c: format!("LOGIC({}, {operator}, {})", first.c, second.c),
            };
        }
        let first = self.build_value(inner, false);
        if choice < 55 {
            return Pair {
                zc: format!("(bool)({})", first.zc),
                c: format!("(bool)({})", first.c),
            };
        }
        let second = self.build_value(inner, true);
        let operators = ["<", ">", "==", "!=", "<=", ">="];
        let operator = self.random.select(&operators);
        Pair {
            zc: format!("({} {operator} {})", first.zc, second.zc),
            c: format!("COMPARE({}, {operator}, {})", first.c, second.c),
        }
    }
}

/// Strip the brackets around a calculation, which a statement does not have.
///
/// # Arguments
/// * `text` - The calculation.
///
/// # Returns
/// What is between the brackets.
fn strip_brackets(text: &str) -> &str {
    let inner = text
        .strip_prefix('(')
        .and_then(|text| text.strip_suffix(')'));
    inner.unwrap_or(text)
}
