//! Compares the parser with the grammar in the manual.
//!
//! The grammar is read from `docs/zc-grammar.md`. From it, random expressions
//! and statements are built, which the parser has to accept. So the manual
//! cannot promise something that the compiler does not know. The other
//! direction is not tested: the parser could accept more than the manual says.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;

use zcc::lexer::{Token, TokenKind, read_tokens};
use zcc::messages::Problem;
use zcc::parser::{parse_expression, parse_statements};

const PROJECT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// The first words of the statements that the parser does not know yet.
const LATER_STATEMENTS: [&str; 8] = [
    "if", "while", "do", "for", "switch", "break", "continue", "goto",
];

/// How many random expressions, and how many statements, are built.
const SENTENCES: usize = 10_000;

/// How many rules can be inside each other before only the shortest way is
/// taken.
const LEVELS: usize = 32;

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
            Part::Word(_) | Part::Optional(_) | Part::Repeated(_) => Some(0),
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
    /// * `random` - Decides.
    /// * `text` - Where the words are added.
    fn build_text(
        &self,
        part: &Part,
        levels: usize,
        random: &mut Random,
        text: &mut String,
    ) {
        match part {
            Part::Word(word) => {
                text.push_str(word);
                text.push(' ');
            }
            Part::Rule(name) if is_token(name) => {
                let examples: &[&str] = match name.as_str() {
                    "NAME" => &["a", "ball", "f5"],
                    "NUMBER" => &["1", "0xFF"],
                    "FRACTION" => &["1.5", "2e3"],
                    "CHARACTER" => &["'A'"],
                    _ => &["\"text\""],
                };
                text.push_str(examples[random.get_next(examples.len())]);
                text.push(' ');
            }
            Part::Rule(name) => {
                let levels = levels.saturating_sub(1);
                self.build_text(&self.rules[name], levels, random, text);
            }
            Part::Choice(parts) if levels == 0 => {
                let shortest = parts
                    .iter()
                    .min_by_key(|part| self.measure_part(part).unwrap());
                self.build_text(shortest.unwrap(), 0, random, text);
            }
            Part::Choice(parts) => {
                let part = &parts[random.get_next(parts.len())];
                self.build_text(part, levels, random, text);
            }
            Part::Sequence(parts) => {
                for part in parts {
                    self.build_text(part, levels, random, text);
                }
            }
            Part::Optional(part) => {
                if levels > 0 && random.get_next(4) == 0 {
                    self.build_text(part, levels, random, text);
                }
            }
            Part::Repeated(part) => {
                while levels > 0 && random.get_next(6) == 0 {
                    self.build_text(part, levels, random, text);
                }
            }
        }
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

/// Remove from the grammar what the parser does not know yet.
///
/// # Arguments
/// * `grammar` - The grammar.
fn remove_later_rules(grammar: &mut Grammar) {
    let nothing = Part::Sequence(vec![]);
    grammar.rules.insert("attributes".to_string(), nothing);
    let Some(Part::Choice(choices)) = grammar.rules.get_mut("statement") else {
        panic!("statement is no choice");
    };
    let count = choices.len();
    choices.retain(|choice| {
        let text = format!("{choice:?}");
        // The rule for asm begins with attributes, so it is searched inside.
        !text.contains("Word(\"asm\")")
            && !LATER_STATEMENTS.iter().any(|word| {
                text.starts_with(&format!("Sequence([Word(\"{word}\")"))
            })
    });
    assert_eq!(choices.len(), count - LATER_STATEMENTS.len() - 1);
}

/// Verify that the parser accepts all expressions that the grammar allows.
#[test]
fn verify_expressions() {
    verify_sentences("value", |tokens| parse_expression(tokens).map(drop));
}

/// Verify that the parser accepts all statements that the grammar allows.
#[test]
fn verify_statements() {
    verify_sentences("statement", |tokens| parse_statements(tokens).map(drop));
}

/// Verify that the parser accepts random texts from a rule.
///
/// # Arguments
/// * `rule` - The rule.
/// * `parse_tokens` - Parses such a text.
fn verify_sentences(
    rule: &str,
    parse_tokens: impl Fn(&[Token]) -> Result<(), Problem>,
) {
    let mut grammar = read_grammar();
    remove_later_rules(&mut grammar);
    let mut random = Random(1);
    let mut longest = 0;
    let mut count = 0;
    for _ in 0..SENTENCES {
        let mut text = String::new();
        let start = &grammar.rules[rule];
        grammar.build_text(start, LEVELS, &mut random, &mut text);
        if has_ambiguous_brackets(&text) {
            continue;
        }
        count += 1;
        let (tokens, problems) = read_tokens(text.as_bytes());
        assert_eq!(problems, [], "{text}");
        let result = parse_tokens(&tokens);
        assert!(result.is_ok(), "{text}\n{}", result.unwrap_err());
        longest = longest.max(tokens.len());
    }
    assert!(longest > 50, "only {longest} tokens");
    assert!(count > SENTENCES / 2, "only {count} texts");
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
    let rules: BTreeSet<String> = grammar.rules.keys().cloned().collect();
    assert_eq!(names, rules);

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
