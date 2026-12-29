//! Tests of programs with several files.

use std::fs;
use std::path::{Path, PathBuf};

use zcc::checker::Checker;
use zcc::directives::Definitions;
use zcc::libraries::list_directories;
use zcc::messages::MessageKind;
use zcc::program::Program;

const PROJECT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// Write the files of a program into a new directory.
///
/// # Arguments
/// * `name` - The directory. Each test needs its own.
/// * `files` - Path and text of each file. The first one is the main file.
///
/// # Returns
/// The directory.
fn write_files(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let directory = directory.join("zcc_programs").join(name);
    if directory.exists() {
        fs::remove_dir_all(&directory).unwrap();
    }
    for (path, text) in files {
        let path = directory.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    directory
}

/// Read a program that was written into a directory.
///
/// # Arguments
/// * `directory` - The directory.
/// * `main` - The main file in it.
/// * `libraries` - The directories of its libraries.
///
/// # Returns
/// The program.
fn read_program(directory: &Path, main: &str, libraries: &[&str]) -> Program {
    let libraries = libraries.iter().map(|path| directory.join(path));
    let libraries: Vec<PathBuf> = libraries.collect();
    let definitions = Definitions::from([("SIZE".to_string(), 4)]);
    Program::read(&directory.join(main), &definitions, &libraries).unwrap()
}

/// List the files of a program.
///
/// # Arguments
/// * `program` - The program.
/// * `directory` - The paths are shown from here.
///
/// # Returns
/// The paths with a space between them.
fn list_paths(program: &Program, directory: &Path) -> String {
    let paths = program.sources.iter().map(|source| {
        let path = source.path.strip_prefix(directory).unwrap();
        path.to_str().unwrap().replace('\\', "/")
    });
    paths.collect::<Vec<_>>().join(" ")
}

/// List all mistakes in a program.
///
/// # Arguments
/// * `program` - The program.
///
/// # Returns
/// Name of the file, kind and line of each.
fn list_problems(program: &Program) -> Vec<(String, MessageKind, usize)> {
    let mut all = Vec::new();
    for source in &program.sources {
        let name = source.path.file_name().unwrap().to_str().unwrap();
        for problem in &source.problems {
            all.push((name.to_string(), problem.kind, problem.place.line));
        }
    }
    all
}

/// Verify that files can import each other and themselves, and that each is
/// read once, also if it has several paths.
#[test]
fn verify_circles() {
    let directory = write_files(
        "circles",
        &[
            ("a.zc", "import \"b.zc\";\nimport \"parts/c.zc\";\nu8 a;"),
            ("b.zc", "import \"a.zc\";\nimport \"b.zc\";\nu8 b;"),
            (
                "parts/c.zc",
                "import \"../a.zc\";\nimport \"d.zc\";\nimport \"./d.zc\";",
            ),
            ("parts/d.zc", "import \"../parts/../b.zc\";\nu8 d;"),
        ],
    );
    let program = read_program(&directory, "a.zc", &[]);
    assert_eq!(list_problems(&program), []);
    let paths = list_paths(&program, &directory);
    assert_eq!(paths, "a.zc b.zc parts/c.zc parts/d.zc");
    assert!(program.draw_tree().contains("new u8\n└─ d\n"));
}

/// Verify that a link to a file is the same file.
#[cfg(unix)]
#[test]
fn verify_links() {
    let main = "import \"b.zc\";\nimport \"link.zc\";";
    let directory = write_files("links", &[("a.zc", main), ("b.zc", "u8 b;")]);
    let link = directory.join("link.zc");
    std::os::unix::fs::symlink("b.zc", link).unwrap();
    let program = read_program(&directory, "a.zc", &[]);
    assert_eq!(list_paths(&program, &directory), "a.zc b.zc");
}

/// Verify that the first library with a file wins, and that a library finds
/// its own files beside each other.
#[test]
fn verify_libraries() {
    let directory = write_files(
        "libraries",
        &[
            ("a.zc", "import <io.zc>;\nimport <text.zc>;"),
            ("io.zc", "wrong"),
            ("one/io.zc", "import \"port.zc\";\nu8 one;"),
            ("one/port.zc", "u8 port;"),
            ("two/io.zc", "wrong"),
            ("two/text.zc", "import <io.zc>;\nu8 text;"),
        ],
    );
    let program = read_program(&directory, "a.zc", &["one", "two"]);
    assert_eq!(list_problems(&program), []);
    let paths = list_paths(&program, &directory);
    assert_eq!(paths, "a.zc one/io.zc two/text.zc one/port.zc");
}

/// Verify that a program with two versions of a file has one mistake, which
/// names both, and that files with nothing in common are no versions.
#[test]
fn verify_versions() {
    let functions = "u8 one() { return 1; }\nu8 two() { return 2; }";
    let directory = write_files(
        "versions",
        &[
            ("a.zc", "import <math.zc>;\n\nimport <text.zc>;"),
            ("generic/math.zc", functions),
            ("generic/text.zc", "import <fast/math.zc>;"),
            ("fast/math.zc", functions),
            ("b.zc", "import <own/math.zc>;"),
            ("own/math.zc", "import <fast/math.zc>;"),
        ],
    );
    let program = read_program(&directory, "a.zc", &["generic", "."]);
    let checker = Checker::check(&program);
    let problems: Vec<_> = (0..program.sources.len())
        .flat_map(|source| checker.collect_problems(source))
        .collect();
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert_eq!(problems[0].kind, MessageKind::TwoVersions);
    for part in ["generic/math.zc, imported in ", "a.zc:1, and ", "text.zc:1"] {
        assert!(problems[0].text.contains(part), "{}", problems[0]);
    }

    let program = read_program(&directory, "b.zc", &["generic", "."]);
    let checker = Checker::check(&program);
    for source in 0..program.sources.len() {
        assert_eq!(checker.collect_problems(source), []);
    }
}

/// Verify which names are known in which file: those of `-D` in all of them,
/// those of `#define` only in their own.
#[test]
fn verify_definitions() {
    let directory = write_files(
        "definitions",
        &[
            (
                "a.zc",
                "#define OWN 1\n#if SIZE == 4\nimport \"b.zc\";\n#else\n\
                 import \"missing.zc\";\n#endif",
            ),
            ("b.zc", "#ifdef OWN\nu8 wrong;\n#endif\nu8[SIZE] b;"),
        ],
    );
    let program = read_program(&directory, "a.zc", &[]);
    assert_eq!(list_problems(&program), []);
    assert_eq!(program.sources[1].file.to_string(), "u8[4] b;\n");
}

/// Verify files that are missing, and what the messages suggest.
#[test]
fn verify_missing_files() {
    let directory = write_files(
        "missing",
        &[
            (
                "a.zc",
                "import \"b.zc\";\nimport \"none.zc\";\nimport <none.zc>;\n\
                 import <b.zc>;\nimport \"text.zc\";\nimport \"library\";",
            ),
            ("b.zc", "import \"none.zc\";"),
            ("library/text.zc", ""),
            ("c.zc", "import <port.zc>;"),
            ("library/z80/port.zc", ""),
        ],
    );
    let kind = MessageKind::MissingFile;
    let program = read_program(&directory, "a.zc", &["library"]);
    let lines = [2, 3, 4, 5, 6].map(|line| ("a.zc".to_string(), kind, line));
    let mut expected = lines.to_vec();
    expected.push(("b.zc".to_string(), kind, 1));
    assert_eq!(list_problems(&program), expected);
    assert!(program.has_errors());
    let problems = &program.sources[0].problems;
    for (index, part) in [
        (0, "there is no file none.zc"),
        (1, "searched in "),
        (2, "written \"b.zc\""),
        (3, "written <text.zc>"),
    ] {
        assert!(problems[index].text.contains(part), "{}", problems[index]);
    }
    let program = read_program(&directory, "c.zc", &["library"]);
    let problems = &program.sources[0].problems;
    assert!(problems[0].text.contains("--platform"), "{}", problems[0]);
    let program = read_program(&directory, "a.zc", &[]);
    assert!(program.sources[0].problems[1].text.contains("with -L"));

    let main = directory.join("none.zc");
    assert!(Program::read(&main, &Definitions::new(), &[]).is_err());
}

/// Verify that one run finds the mistakes of all files, whether they are for
/// the lexer or for the parser.
#[test]
fn verify_all_problems() {
    let directory = write_files(
        "problems",
        &[
            ("a.zc", "import \"b.zc\"\nimport \"c.zc\";\nu8 a = ;"),
            ("b.zc", "import \"d.zc\";\nu8 b = 010;"),
            ("c.zc", "u8 c;"),
            ("d.zc", "#if 1\nu8 d;"),
        ],
    );
    let program = read_program(&directory, "a.zc", &[]);
    let expected = [
        ("a.zc", MessageKind::MissingSemicolon, 1),
        ("a.zc", MessageKind::UnexpectedToken, 3),
        ("b.zc", MessageKind::WrongNumber, 2),
        ("d.zc", MessageKind::OpenCondition, 1),
    ];
    let expected =
        expected.map(|(name, kind, line)| (name.to_string(), kind, line));
    assert_eq!(list_problems(&program), expected);
}

/// Verify that all samples are complete programs.
#[test]
fn verify_samples() {
    let platform = "z80/spectrum48/original";
    let library = [PathBuf::from(PROJECT).join("library")];
    let libraries = list_directories(&library, Some(platform)).unwrap();
    for (main, count) in [
        ("original/game", 6),
        ("line_editor", 4),
        ("original/curve", 3),
        ("original/numbers", 5),
    ] {
        let path = format!("{PROJECT}/examples/z80/spectrum48/{main}.zc");
        let path = Path::new(&path);
        let program =
            Program::read(path, &Definitions::new(), &libraries).unwrap();
        assert_eq!(list_problems(&program), [], "{main}");
        assert_eq!(program.sources.len(), count, "{main}");
        let checker = Checker::check(&program);
        for source in 0..count {
            assert_eq!(checker.collect_problems(source), [], "{main}");
        }
    }
}
