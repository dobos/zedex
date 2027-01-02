//! Tests of the rules for the files in `library`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use zcc::checker::Checker;
use zcc::directives::Definitions;
use zcc::intermediate::{CALLBACK_WRITER, CONSTANT_GETTER};
use zcc::lexer::read_tokens;
use zcc::libraries::list_directories;
use zcc::parser::parse_file;
use zcc::program::Program;
use zcc::tree::{DeclarationKind, File, Function};

const LIBRARY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../library");

/// List all files below a directory.
///
/// # Arguments
/// * `directory` - The directory.
///
/// # Returns
/// The paths.
fn list_files(directory: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(directory).unwrap();
    let paths = entries.map(|entry| entry.unwrap().path());
    let paths = paths.flat_map(|path| {
        if path.is_dir() {
            list_files(&path)
        } else {
            vec![path]
        }
    });
    paths.collect()
}

/// Read a file of the library.
///
/// # Arguments
/// * `path` - The file.
///
/// # Returns
/// Its tree.
fn read_file(path: &Path) -> File {
    let (tokens, problems) = read_tokens(&fs::read(path).unwrap());
    assert_eq!(problems, [], "{}", path.display());
    parse_file(&tokens, &Definitions::new()).unwrap()
}

/// Describe what a caller of a function writes. Registers do not count.
///
/// # Arguments
/// * `function` - The function.
///
/// # Returns
/// A text such as `u8 divide_u8(Copy u8, Copy u8, Out u8)`.
fn describe_function(function: &Function) -> String {
    let parameters = function.parameters.iter();
    let parameters = parameters.map(|parameter| {
        format!("{:?} {}", parameter.direction, parameter.wanted)
    });
    let parameters = parameters.collect::<Vec<_>>().join(", ");
    format!("{} {}({parameters})", function.result, function.name)
}

/// Verify that all versions of a file offer the same functions, so that a
/// program works with each of them. Two are an exception: only the compiler
/// uses them, and it does without them where they do not exist.
#[test]
fn verify_versions() {
    let mut versions: BTreeMap<_, Vec<(PathBuf, Vec<String>)>> =
        BTreeMap::new();
    for path in list_files(Path::new(LIBRARY)) {
        let file = read_file(&path);
        let functions = file.declarations.iter();
        let functions = functions.filter_map(|found| match &found.kind {
            DeclarationKind::Function(function)
                if ![CONSTANT_GETTER, CALLBACK_WRITER]
                    .contains(&&*function.name) =>
            {
                Some(describe_function(function))
            }
            _ => None,
        });
        let mut functions: Vec<_> = functions.collect();
        functions.sort();
        let name = path.file_name().unwrap().to_os_string();
        versions.entry(name).or_default().push((path, functions));
    }
    assert!(versions.values().any(|versions| versions.len() > 1));
    for versions in versions.values() {
        let (first, expected) = &versions[0];
        for (path, functions) in &versions[1..] {
            let (first, path) = (first.display(), path.display());
            assert_eq!(functions, expected, "{first} and {path}");
        }
    }
}

/// Verify that files import others only by short names in `<...>`. So the
/// search decides once for the whole program.
#[test]
fn verify_imports() {
    for path in list_files(Path::new(LIBRARY)) {
        for import in read_file(&path).imports {
            let name = String::from_utf8(import.path).unwrap();
            let path = path.display();
            assert!(import.is_library, "{path} imports \"{name}\"");
            assert!(!name.contains('/'), "{path} imports <{name}>");
        }
    }
}

/// Verify that no file has a mistake, with all that it imports on its own
/// platform. What needs a file of the machine is verified with one of them.
#[test]
fn verify_files() {
    let library = Path::new(LIBRARY);
    for path in list_files(library) {
        let platform = path.parent().unwrap().strip_prefix(library).unwrap();
        let mut platform = platform.to_str().unwrap().replace('\\', "/");
        if path.ends_with("z80/boot.zc") {
            platform += "/spectrum";
        }
        let libraries = [library.to_path_buf()];
        let libraries = list_directories(&libraries, Some(&platform)).unwrap();
        let program = Program::read(&path, &Definitions::new(), &libraries);
        let program = program.unwrap();
        assert!(!program.has_errors(), "{}", path.display());
        let checker = Checker::check(&program);
        for index in 0..program.sources.len() {
            let problems = checker.collect_problems(index);
            assert_eq!(problems, [], "{}", path.display());
        }
    }
}
