//! Tests of what the debugger gets to know about variables.

use crate::intermediate::{Home, SourceType};
use crate::lowering::Translation;
use crate::lowering::tests::translate_file;

/// Describe the type of a variable.
///
/// # Arguments
/// * `program` - The program.
/// * `number` - Number of the type.
///
/// # Returns
/// A short text. A pointer to a struct only names it.
fn describe_type(program: &Translation, number: usize) -> String {
    match &program.types[number] {
        SourceType::Plain(name) => (*name).to_string(),
        SourceType::Pointer(target) => {
            let target = &program.types[*target];
            match target {
                SourceType::Structure(name, ..) => format!("{name}*"),
                other => format!("{other:?}*"),
            }
        }
        SourceType::Array(element, count) => {
            format!("{}[{count}]", describe_type(program, *element))
        }
        SourceType::String(element, size) => {
            assert_eq!(describe_type(program, *element), "char");
            format!("str[{size}]")
        }
        SourceType::StringAddress(element) => {
            assert_eq!(describe_type(program, *element), "char");
            "const str".to_string()
        }
        SourceType::Structure(name, size, fields) => {
            let fields = fields.iter().map(|field| {
                let kind = describe_type(program, field.kind);
                format!(" {}:{kind} {}", field.offset, field.name)
            });
            format!("{name}({size}){}", fields.collect::<String>())
        }
    }
}

/// List the variables of the first function.
///
/// # Arguments
/// * `source` - The program. Each statement has a line of its own.
///
/// # Returns
/// Type, name, kind of place and the lines that know it, for each.
fn list_variables(source: &str) -> Vec<String> {
    let program = translate_file(source);
    let function = program.functions[0].as_ref().unwrap();
    let lines = source.lines().count();
    let variables = function.locals.iter().map(|variable| {
        let kind = describe_type(&program, variable.kind);
        let home = match &variable.home {
            Home::Variable(_) => "value",
            Home::Address(_) => "address",
            Home::Item(_) => "item",
            Home::Data(name) => name,
        };
        let scope = variable.scope.map_or("all".to_string(), |scope| {
            assert!(scope.last.line <= lines);
            format!("{} to {}", scope.first.line, scope.last.line)
        });
        format!("{kind} {}: {home}, {scope}", variable.name)
    });
    variables.collect()
}

/// Verify in which lines variables are known.
#[test]
fn verify_scopes() {
    let source = "\
void f(u8 a) {
    u8 b = 1;
    if (a > b) {
        u8 c = 2;
        a = c;
        b = c;
    }
    for (u8 i = 0;
         i < 5;
         i++) {
        u16 c = 3;
        while (a > 0) {
            a--;
        }
        b = (u8)c;
    }
    u8 last = b;
}
";
    assert_eq!(
        list_variables(source),
        [
            "u8 a: value, all",
            "u8 b: value, 3 to 17",
            "u8 c: value, 5 to 6",
            "u8 i: value, 8 to 15",
            "u16 c: value, 12 to 15",
        ]
    );
}

/// Verify the places of variables that are not only a value.
#[test]
fn verify_homes() {
    let source = "\
void f(u8[2] list, u8 a) {
    static u8 count;
    u8[4] row;
    u8 b = 1;
    u8* p = &b;
    *p = a;
    row[1] = list[0];
    count++;
}
";
    assert_eq!(
        list_variables(source),
        [
            "u8[2] list: address, all",
            "u8 a: value, all",
            "u8 count: f.count, 3 to 8",
            "u8[4] row: item, 4 to 8",
            "u8 b: item, 5 to 8",
            "Plain(\"u8\")* p: value, 6 to 8",
        ]
    );
}

/// Verify that the debugger knows strings, and the size that travels with a
/// parameter.
#[test]
fn verify_strings() {
    let source = "\
void f(str a, const str b, out str c, str[2][6] e) {
    str[8] own;
    const str name = b;
    own[0] = a[0];
    c[0] = own[0];
    a[1] = name[0];
}
";
    assert_eq!(
        list_variables(source),
        [
            "str[0] a: address, all",
            "u8 a.size: value, all",
            "const str b: value, all",
            "str[0] c: address, all",
            "u8 c.size: value, all",
            "str[6][2] e: address, all",
            "str[8] own: item, 3 to 6",
            "const str name: value, 4 to 6",
        ]
    );
}

/// Verify a struct with a pointer to itself, and variables of the program.
#[test]
fn verify_structures() {
    let source = "struct Node { u8 value; Node* next; }\n\
                  Node[2] nodes;\nvoid f(in Node node) { nodes[0] = node; }";
    let node = "Node(3) 0:u8 value 1:Node* next";
    let program = translate_file(source);
    let variables: Vec<_> = program
        .variables
        .iter()
        .map(|variable| {
            assert_eq!(variable.scope, None);
            assert_eq!(variable.home, Home::Data(variable.name.clone()));
            let kind = describe_type(&program, variable.kind);
            format!("{kind} {}", variable.name)
        })
        .collect();
    assert_eq!(variables, [format!("{node}[2] nodes")]);
    assert_eq!(
        list_variables(source),
        [format!("{node} node: address, all")]
    );
    // Each type is there once.
    assert_eq!(program.types.len(), 4);
}
