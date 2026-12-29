//! Tests of the checked statements.

use std::path::Path;

use crate::checker::Checker;
use crate::checker::checked::{CheckedKind, CheckedStatement};
use crate::checker::names::SymbolKind;
use crate::checker::tests::build_program;
use crate::checker::typed::{Typed, TypedKind};
use crate::directives::Definitions;
use crate::libraries::list_directories;
use crate::program::Program;
use crate::tree::{Statement, StatementKind};

/// Draw the last function or variable of a program.
///
/// # Arguments
/// * `source` - The program. It has no mistakes that matter.
///
/// # Returns
/// The lines below its name.
fn draw(source: &str) -> String {
    let program = build_program(&[source]);
    let text = Checker::check(&program).draw_types();
    let last = text.trim_end().rsplit("\n\n").next().unwrap();
    let (_, lines) = last.split_once('\n').unwrap_or_default();
    lines.to_string()
}

/// Count statements without blocks, which the checker adds.
///
/// # Arguments
/// * `statements` - The statements of the parser.
///
/// # Returns
/// How many there are, at any depth.
fn count_written(statements: &[Statement]) -> usize {
    use StatementKind as Kind;
    let one =
        |statement: &Statement| count_written(std::slice::from_ref(statement));
    let counts = statements.iter().map(|statement| match &statement.kind {
        Kind::Block(statements) => count_written(statements),
        Kind::If(branches, last) => {
            let bodies = branches.iter().map(|branch| one(&branch.body));
            1 + bodies.sum::<usize>() + last.as_ref().map_or(0, |l| one(l))
        }
        Kind::While(_, body) | Kind::DoWhile(body, _) => 1 + one(body),
        Kind::For(parts) => {
            let others = count_written(&parts.start);
            1 + others + count_written(&parts.steps) + one(&parts.body)
        }
        Kind::Switch(_, cases) => {
            let cases = cases.iter();
            1 + cases.map(|c| count_written(&c.statements)).sum::<usize>()
        }
        _ => 1,
    });
    counts.sum()
}

/// Count checked statements without blocks.
///
/// # Arguments
/// * `statements` - The statements.
///
/// # Returns
/// How many there are, at any depth.
fn count_checked(statements: &[CheckedStatement]) -> usize {
    use CheckedKind as Kind;
    let one = |statement: &CheckedStatement| {
        count_checked(std::slice::from_ref(statement))
    };
    let counts = statements.iter().map(|statement| match &statement.kind {
        Kind::Block(statements) => count_checked(statements),
        Kind::If(branches, last) => {
            let bodies = branches.iter().map(|branch| one(&branch.body));
            1 + bodies.sum::<usize>() + last.as_ref().map_or(0, |l| one(l))
        }
        Kind::Loop(parts) => 1 + one(&parts.body) + count_checked(&parts.steps),
        Kind::Switch(_, cases) => {
            let cases = cases.iter();
            1 + cases.map(|c| count_checked(&c.statements)).sum::<usize>()
        }
        _ => 1,
    });
    counts.sum()
}

/// Verify that all kinds of loops become one.
#[test]
fn verify_loops() {
    let expected = "\
├─ line 1: variables
│  └─ i: u8
│     └─ 0: u8
└─ line 1: loop
   ├─ condition
   │  └─ <: bool
   │     ├─ i: u8
   │     └─ 9: u8
   ├─ body
   │  └─ line 1: block
   └─ steps
      └─ line 1: action
         └─ x++: u8
            └─ i: u8";
    let found = draw("void f() { for (u8 i = 0; i < 9; i++) {} }");
    let inner = expected.replace('\n', "\n   ");
    assert_eq!(found, format!("└─ line 1: block\n   {inner}"));
    let found = draw("void f() { do {} while (true); }");
    let expected = "\
└─ line 1: loop
   ├─ body
   │  └─ line 1: block
   └─ condition
      └─ true: bool";
    assert_eq!(found, expected);
}

/// Verify the values of cases, and what `goto` leads to.
#[test]
fn verify_cases() {
    let found = draw(
        "const u8 SIZE = 4; void f(u8 a) { switch (a) { case SIZE + 1, 'A': \
         goto case SIZE; case SIZE: goto default; default: break; } }",
    );
    let expected = "\
└─ line 1: switch
   ├─ a: u8
   ├─ case 5, 65
   │  └─ line 1: goto case 4
   ├─ case 4
   │  └─ line 1: goto default
   └─ default
      └─ line 1: break";
    assert_eq!(found, expected);
}

/// Verify variables: constant numbers need none, others keep their values.
#[test]
fn verify_variables() {
    let found = draw(
        "void f() { const u8 SIZE = 4; u8 a = SIZE, b; static u8 c = 2 * 3; }",
    );
    let expected = "\
├─ line 1: variables
├─ line 1: variables
│  ├─ a: u8
│  │  └─ 4: u8
│  └─ b: u8
└─ line 1: variables
   └─ static c: u8
      └─ 6: u8";
    assert_eq!(found, expected);
    assert_eq!(draw("u8 a = 2 * 3;"), "└─ 6: u8");
}

/// Verify an `asm` block with its registers.
#[test]
fn verify_assembly() {
    let source = "void f() { [changes(A, HL)] asm {\n  XOR A\n\n  RET\n} }";
    let expected = "└─ line 1: asm, changes A, HL\n   ├─ XOR A\n   └─ RET";
    assert_eq!(draw(source), expected);
}

/// Verify that only the statement with a mistake is left out.
#[test]
fn verify_mistakes() {
    let found = draw("void f() { u8 a = 1; a = missing; { a = b; a = 2; } }");
    let expected = "\
├─ line 1: variables
│  └─ a: u8
│     └─ 1: u8
└─ line 1: block
   └─ line 1: action
      └─ =: u8
         ├─ a: u8
         └─ 2: u8";
    assert_eq!(found, expected);
}

/// Verify that variables with the same name in two blocks are two.
#[test]
fn verify_same_names() {
    let program = build_program(&["u8 g; void f(u8 p) { \
         { u8 i = 1; i = p; } { u16 i = 2; i = 3; } g = 4; }"]);
    let checker = Checker::check(&program);
    assert_eq!(checker.collect_problems(0), []);
    let statements = &checker.statements[&checker.names["f"]];
    let find_targets = |statement: &CheckedStatement| {
        let CheckedKind::Block(statements) = &statement.kind else {
            panic!("a block is needed");
        };
        let CheckedKind::Variables(variables) = &statements[0].kind else {
            panic!("a declaration is needed");
        };
        (variables[0].local, find_target(&statements[1]))
    };
    assert_eq!(find_targets(&statements[0]), (1, Some(1)));
    assert_eq!(find_targets(&statements[1]), (2, Some(2)));
    assert_eq!(find_target(&statements[2]), None);
}

/// Find the variable that an assignment changes.
///
/// # Arguments
/// * `statement` - The assignment.
///
/// # Returns
/// Its place among the locals, or nothing for a global one.
fn find_target(statement: &CheckedStatement) -> Option<usize> {
    let CheckedKind::Action(Typed {
        kind: TypedKind::Assign(None, target, _),
        ..
    }) = &statement.kind
    else {
        panic!("an assignment is needed");
    };
    let TypedKind::Name(_, local) = target.kind else {
        panic!("a variable is needed");
    };
    local
}

/// Verify that no statement is lost in programs without mistakes.
#[test]
fn verify_complete_programs() {
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let platform = "z80/spectrum48/original";
    let libraries = [project.join("library")];
    let libraries = list_directories(&libraries, Some(platform)).unwrap();
    let directory = project.join("examples").join(platform);
    let mut count = 0;
    for entry in std::fs::read_dir(directory).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|extension| extension != "zc") {
            continue;
        }
        let program =
            Program::read(&path, &Definitions::new(), &libraries).unwrap();
        let checker = Checker::check(&program);
        for (index, symbol) in checker.symbols.iter().enumerate() {
            let SymbolKind::Function(function) = symbol.kind else {
                continue;
            };
            if let Some(body) = &function.body {
                let written = count_written(body);
                let checked = count_checked(&checker.statements[&index]);
                assert_eq!(
                    checked,
                    written,
                    "{} {}",
                    path.display(),
                    symbol.name
                );
                count += written;
            }
        }
    }
    assert!(count > 100, "only {count} statements");
}
