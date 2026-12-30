//! Compares the parser with the grammar in the manual.
//!
//! The grammar is read from `docs/zc-grammar.md`. From it, random
//! expressions, statements and files are built, which the parser has to
//! accept. So the manual cannot promise something that the compiler does not
//! know. The other direction is not tested: the parser could accept more than
//! the manual says.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;

use zcc::directives::Definitions;
use zcc::lexer::{Token, TokenKind, read_tokens};
use zcc::messages::{MessageKind, Problem};
use zcc::parser::{parse_expression, parse_file, parse_statements};

const PROJECT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// How many random expressions, and how many statements, are built.
const SENTENCES: usize = 10_000;

/// How many rules can be inside each other before only the shortest way is
/// taken.
const LEVELS: usize = 32;

/// Words that only have a meaning behind `#pragma`.
const PRAGMA_WORDS: [&str; 12] = [
    "warning",
    "stroverflow",
    "truncate",
    "stars",
    "strbuffer",
    "stack",
    "library",
    "wide",
    "fallthrough",
    "unreturned",
    "unassigned",
    "on",
];

/// Words of the lexer that only have a meaning later.
const RESERVED_WORDS: [&str; 3] = ["u32", "i32", "f4"];

/// The rules for lines that begin with `#`.
const LINES: [&str; 3] = ["condition", "define", "pragma"];

/// A part is one side of a rule, or a piece of it.
#[derive(Debug)]
enum Part {
    /// `"if"`
    Word(String),
    /// `expression`, or a token such as `NAME`.
    Rule(String),
    /// `A | B`
    Choice(Vec<Part>),
    /// `A B`
    Sequence(Vec<Part>),
    /// `[ A ]`
    Optional(Box<Part>),
    /// `{ A }`
    Repeated(Box<Part>),
    /// `{# A }`, with lines that begin with `#` between them.
    Listed(Box<Part>),
}

/// What is needed while a text is built.
struct Builder<'a> {
    random: Random,
    text: String,
    /// The lists with lines that begin with `#` around the current place. The
    /// last one is what `ITEMS` stands for.
    lists: Vec<&'a Part>,
    /// How many names have a `#define` already.
    defined: usize,
}

/// A grammar has all rules by their names.
struct Grammar {
    rules: BTreeMap<String, Part>,
    /// How many rules are at least inside each other, for each rule.
    levels: BTreeMap<String, usize>,
}

/// Random numbers that are the same in each run.
struct Random(u64);

impl Random {
    /// Get the next number.
    ///
    /// # Arguments
    /// * `limit` - The number is less than this.
    ///
    /// # Returns
    /// The number.
    fn get_next(&mut self, limit: usize) -> usize {
        // The method is called xorshift.
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % limit as u64) as usize
    }
}

/// Parse alternatives, up to the end of a rule or a closing bracket.
///
/// # Arguments
/// * `words` - The text of the grammar in reverse, so that the next word is
///   the last one.
///
/// # Returns
/// The part.
fn parse_part(words: &mut Vec<&str>) -> Part {
    let mut choices = vec![vec![]];
    while let Some(word) = words.pop() {
        let part = match word {
            "|" => {
                choices.push(vec![]);
                continue;
            }
            ";" | ")" | "]" | "}" => break,
            "(" => parse_part(words),
            "[" => Part::Optional(Box::new(parse_part(words))),
            "{" => Part::Repeated(Box::new(parse_part(words))),
            "{#" => Part::Listed(Box::new(parse_part(words))),
            _ => match word.strip_prefix('"') {
                Some(word) => Part::Word(word.trim_end_matches('"').into()),
                None => Part::Rule(word.into()),
            },
        };
        choices.last_mut().unwrap().push(part);
    }
    let mut choices: Vec<Part> =
        choices.into_iter().map(Part::Sequence).collect();
    if choices.len() == 1 {
        return choices.remove(0);
    }
    Part::Choice(choices)
}

/// Read the grammar from the manual.
///
/// # Returns
/// The grammar.
fn read_grammar() -> Grammar {
    let text = fs::read_to_string(format!("{PROJECT}/docs/zc-grammar.md"));
    let text = text.unwrap();
    let blocks = text.split("```ebnf\n").skip(1);
    let blocks = blocks.map(|block| block.split("```").next().unwrap());
    let text = blocks.collect::<Vec<_>>().join("\n");
    let mut words: Vec<&str> = text.split_whitespace().rev().collect();
    let mut rules = BTreeMap::new();
    while let Some(name) = words.pop() {
        assert_eq!(words.pop(), Some("="), "behind {name}");
        let old = rules.insert(name.to_string(), parse_part(&mut words));
        assert!(old.is_none(), "{name} twice");
    }
    let mut grammar = Grammar {
        rules,
        levels: BTreeMap::new(),
    };
    // Each round finds the rules that only need those already known.
    for _ in 0..grammar.rules.len() {
        for (name, part) in &grammar.rules {
            if let Some(level) = grammar.measure_part(part) {
                grammar.levels.entry(name.clone()).or_insert(level + 1);
            }
        }
    }
    grammar
}

impl Grammar {
    /// Find out how many rules are at least inside a part.
    ///
    /// # Arguments
    /// * `part` - The part.
    ///
    /// # Returns
    /// The number, or nothing if it is not known yet.
    fn measure_part(&self, part: &Part) -> Option<usize> {
        match part {
            Part::Word(_)
            | Part::Optional(_)
            | Part::Repeated(_)
            | Part::Listed(_) => Some(0),
            Part::Rule(name) if is_token(name) => Some(0),
            Part::Rule(name) => self.levels.get(name).copied(),
            Part::Choice(parts) => parts
                .iter()
                .filter_map(|part| self.measure_part(part))
                .min(),
            Part::Sequence(parts) => {
                let levels = parts.iter().map(|part| self.measure_part(part));
                levels.sum::<Option<usize>>()
            }
        }
    }

    /// Build a random text.
    ///
    /// # Arguments
    /// * `part` - What to build.
    /// * `levels` - How many more rules can be inside each other.
    /// * `builder` - Decides, and gets the words.
    fn build_text<'a>(
        &'a self,
        part: &'a Part,
        levels: usize,
        builder: &mut Builder<'a>,
    ) {
        match part {
            Part::Word(word) => builder.add_word(word),
            Part::Rule(name) if name == "ITEMS" => {
                let list = *builder.lists.last().expect("ITEMS has no list");
                self.build_list(list, levels, 2, builder);
            }
            Part::Rule(name) if is_token(name) => builder.add_token(name),
            Part::Rule(name) => {
                let levels = levels.saturating_sub(1);
                self.build_text(&self.rules[name], levels, builder);
            }
            Part::Choice(parts) if levels == 0 => {
                let shortest = parts
                    .iter()
                    .min_by_key(|part| self.measure_part(part).unwrap());
                self.build_text(shortest.unwrap(), 0, builder);
            }
            Part::Choice(parts) => {
                let part = &parts[builder.random.get_next(parts.len())];
                self.build_text(part, levels, builder);
            }
            Part::Sequence(parts) => {
                for part in parts {
                    self.build_text(part, levels, builder);
                }
            }
            Part::Optional(part) => {
                if levels > 0 && builder.random.get_next(4) == 0 {
                    self.build_text(part, levels, builder);
                }
            }
            Part::Repeated(part) => {
                while levels > 0 && builder.random.get_next(6) == 0 {
                    self.build_text(part, levels, builder);
                }
            }
            Part::Listed(part) => self.build_list(part, levels, 3, builder),
        }
    }

    /// Build a list that can have lines with `#` between its items.
    ///
    /// # Arguments
    /// * `item` - What is in the list.
    /// * `levels` - How many more rules can be inside each other.
    /// * `end` - One of so many times, the list goes on.
    /// * `builder` - Decides, and gets the words.
    fn build_list<'a>(
        &'a self,
        item: &'a Part,
        levels: usize,
        end: usize,
        builder: &mut Builder<'a>,
    ) {
        builder.lists.push(item);
        while levels > 0 && builder.random.get_next(end) == 0 {
            let choice = builder.random.get_next(2 * LINES.len());
            match LINES.get(choice) {
                Some(rule) => {
                    let rule = &self.rules[*rule];
                    self.build_text(rule, levels - 1, builder);
                }
                None => self.build_text(item, levels, builder),
            }
        }
        builder.lists.pop();
    }
}

impl Builder<'_> {
    /// Add a word that is written as it is.
    ///
    /// # Arguments
    /// * `word` - The word. One with `#` begins a new line.
    fn add_word(&mut self, word: &str) {
        if word.starts_with('#') {
            self.text.push('\n');
        }
        self.text.push_str(word);
        self.text.push(' ');
    }

    /// Add an example for a token of the lexer.
    ///
    /// # Arguments
    /// * `name` - The name of the token in the grammar.
    fn add_token(&mut self, name: &str) {
        // Each #define needs a name of its own.
        if name == "CONSTANT" && self.text.ends_with("#define ") {
            self.defined += 1;
            let name = format!("SIZE_{}", self.defined);
            return self.add_word(&name);
        }
        let examples: &[&str] = match name {
            "NAME" => &["a", "ball", "f5"],
            "NUMBER" => &["1", "0xFF"],
            "FRACTION" => &["1.5", "2e3"],
            "CHARACTER" => &["'A'"],
            "LIBRARY_PATH" => &["<rom/text.zc>"],
            "ASSEMBLY" => &["{ RET }"],
            "STRING" => &["\"text\"", "$\"text\""],
            "FORMAT" => &["X4", "D"],
            "STRING_START" => &["$\"{", "$\"a = {"],
            "STRING_MIDDLE" => &["}{", "} {{{"],
            "STRING_END" => &["}\"", "}}}!\""],
            "CONSTANT" => &["SIZE"],
            "WARNING" => &["C1001"],
            "LEVEL" => &["error", "on", "off", "default"],
            "LINE_END" => &["\n"],
            _ => panic!("{name} is unknown"),
        };
        let example = examples[self.random.get_next(examples.len())];
        self.add_word(example);
    }
}

/// Check whether a word of the grammar stands for a token of the lexer.
///
/// # Arguments
/// * `name` - The word.
///
/// # Returns
/// True for a word in capitals.
fn is_token(name: &str) -> bool {
    name.bytes()
        .all(|byte| byte.is_ascii_uppercase() || byte == b'_')
}

/// Collect the words in quotes and the names of all rules.
///
/// # Arguments
/// * `part` - Where to look.
/// * `words` - Gets the words in quotes.
/// * `names` - Gets the names of rules.
fn collect_words(
    part: &Part,
    words: &mut BTreeSet<String>,
    names: &mut BTreeSet<String>,
) {
    match part {
        Part::Word(word) => drop(words.insert(word.clone())),
        Part::Rule(name) => drop(names.insert(name.clone())),
        Part::Listed(part) => {
            names.extend(LINES.map(str::to_string));
            collect_words(part, words, names);
        }
        Part::Choice(parts) | Part::Sequence(parts) => {
            for part in parts {
                collect_words(part, words, names);
            }
        }
        Part::Optional(part) | Part::Repeated(part) => {
            collect_words(part, words, names);
        }
    }
}

/// Check whether a text has a name in brackets that could be a cast or a value.
///
/// # Arguments
/// * `text` - An expression with a space behind each token.
///
/// # Returns
/// True for `(f5)(x)` and `(f5)-x`. By its rules alone, the grammar takes
/// them for both. The manual says below the rules what they are, and the
/// tests of the parser have examples.
fn has_ambiguous_brackets(text: &str) -> bool {
    ["a", "ball", "f5"].iter().any(|name| {
        ["(", "-", "*", "&", "++", "--"]
            .iter()
            .any(|sign| text.contains(&format!("( {name} ) {sign} ")))
    })
}

/// Verify that the parser accepts all expressions that the grammar allows.
#[test]
fn verify_expressions() {
    verify_sentences("value", |tokens| {
        parse_expression(tokens)
            .map(|expression| expression.to_string())
            .map_err(|problem| vec![problem])
    });
}

/// Verify that the parser accepts all statements that the grammar allows.
#[test]
fn verify_statements() {
    verify_sentences("statement", |tokens| {
        parse_statements(tokens).map(|statements| statements[0].to_string())
    });
}

/// Verify that the parser accepts all declarations and files that the grammar
/// allows.
#[test]
fn verify_declarations() {
    for rule in ["declaration", "function", "variable", "file"] {
        verify_sentences(rule, |tokens| {
            parse_file(tokens, &Definitions::new()).map(|file| file.to_string())
        });
    }
}

/// Verify that the parser accepts random texts from a rule. What it writes
/// with all brackets has to mean the same, so it must not change if it is
/// parsed again.
///
/// # Arguments
/// * `rule` - The rule.
/// * `parse_tokens` - Parses such a text and writes it with all brackets.
fn verify_sentences(
    rule: &str,
    parse_tokens: impl Fn(&[Token]) -> Result<String, Vec<Problem>>,
) {
    let grammar = read_grammar();
    let mut builder = Builder {
        random: Random(1),
        text: String::new(),
        lists: vec![],
        defined: 0,
    };
    let mut longest = 0;
    let mut count = 0;
    let mut conditions = 0;
    for _ in 0..SENTENCES {
        let start = &grammar.rules[rule];
        grammar.build_text(start, LEVELS, &mut builder);
        let mut text = std::mem::take(&mut builder.text);
        if text.contains('#') {
            text.insert_str(0, "#define SIZE 4\n");
        }
        // The manual says that this is an error.
        let has_void = text.contains("( void )");
        if has_ambiguous_brackets(&text) || has_void {
            continue;
        }
        let (tokens, problems) = read_tokens(text.as_bytes());
        assert_eq!(problems, [], "{text}");
        let written = match parse_tokens(&tokens) {
            Ok(written) => written,
            // The syntax of 1 / 0 is correct.
            Err(problems) if problems.iter().all(is_calculation) => continue,
            Err(problems) => panic!("{text}\n{problems:?}"),
        };
        count += 1;
        conditions += text.matches("#if").count();
        let (again, _) = read_tokens(written.as_bytes());
        assert_eq!(parse_tokens(&again).as_ref(), Ok(&written), "{text}");
        longest = longest.max(tokens.len());
    }
    assert!(longest > 50, "only {longest} tokens");
    assert!(count > SENTENCES / 2, "only {count} texts");
    println!("{rule}: {count} texts, {conditions} conditions");
    let is_file = rule == "file";
    assert!(
        !is_file || conditions > 1000,
        "only {conditions} conditions"
    );
}

/// Check whether a problem is a calculation without a result.
///
/// # Arguments
/// * `problem` - The problem.
///
/// # Returns
/// True for a division by 0 and the like.
fn is_calculation(problem: &Problem) -> bool {
    problem.kind == MessageKind::WrongCalculation
}

/// Verify that every rule exists and is used, and that the grammar has all
/// words of the lexer, and no others.
#[test]
fn verify_words() {
    let grammar = read_grammar();
    let mut words = BTreeSet::new();
    let mut names = BTreeSet::from(["file".to_string()]);
    for part in grammar.rules.values() {
        collect_words(part, &mut words, &mut names);
    }
    names.retain(|name| !is_token(name));
    // Those of lines with # are no words of the lexer.
    let mut lines = words.clone();
    lines.retain(|word| word.starts_with('#'));
    assert_eq!(lines.len(), 7);
    for word in &lines {
        let (tokens, _) = read_tokens(word.as_bytes());
        let problems = parse_file(&tokens, &Definitions::new()).err();
        let mut problems = problems.unwrap_or_default().into_iter();
        let is_unknown =
            |found: Problem| found.kind == MessageKind::UnknownDirective;
        assert!(!problems.any(is_unknown), "{word}");
    }
    words.retain(|word| {
        !lines.contains(word) && !PRAGMA_WORDS.contains(&word.as_str())
    });
    let rules: BTreeSet<String> = grammar.rules.keys().cloned().collect();
    assert_eq!(names, rules);

    words.extend(RESERVED_WORDS.map(str::to_string));
    let source = format!("{PROJECT}/crates/zcc/src/words.rs");
    let source = fs::read_to_string(source).unwrap();
    let known: BTreeSet<String> = source
        .lines()
        .filter_map(|line| line.trim().strip_prefix("(\""))
        .filter_map(|line| line.split_once('"'))
        .map(|(word, _)| word.to_string())
        .collect();
    assert!(known.contains("typedef"));
    assert_eq!(words, known);
    for word in words {
        let (tokens, _) = read_tokens(word.as_bytes());
        assert!(!matches!(tokens[0].kind, TokenKind::Name(_)), "{word}");
    }
}
