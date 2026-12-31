"""Check the Rust sources against docs/agent/coding-style-rust.md.

Layout and naming case are left to rustfmt, rustc and clippy. This script
checks function verbs, abbreviations, line length, documentation comments and
the places of tests. It also checks that general code names no platform.
Run: python scripts/check_style.py [files]
"""

import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).parent.parent
MAX_WIDTH = 80

# Verbs that our own functions may start with.
VERBS = set(
    """accept acknowledge add adjust advance announce answer apply ask assemble assert
    assign begin build calculate call cast change check close collect combine
    compile complement complete compute connect convert copy correct count create
    debug decode decrement delete describe detach disassemble discard draw dump edit
    eject encode end enter evaluate exchange execute explain fetch fill find finish follow
    format generate get go handle hold increment input insert jump leave list load locate
    manage match measure name notice notify observe open output pack parse peek
    place play poke pop prepare press print propose push quit read receive record
    refresh release remember remove repeat report request reset resolve restart
    restore return rotate run save search select send serve set shift show skip
    split start step store strip subtract suggest switch take talk test translate
    type update verify wait warn widen write""".split()
)
# Questions that return true or false.
QUESTION_WORDS = {"is", "has", "can"}
STANDARD_NAMES = {"main", "new", "default", "fmt", "len", "iter", "next"}
STANDARD_PREFIXES = {"from", "to", "as", "into"}

ABBREVIATIONS = set(
    """addr arg args buf calc cfg char cmd cnt col cond ctx cur cyc dec dest
    dev dst err exec idx img inc init instr int irq len lim mem msg num opc
    op ops param params pos prev ptr reg regs req res ret sec src str sz tmp
    val vec""".split()
)

SECTIONS = ["Arguments", "Returns", "Errors", "Details"]

FUNCTION = re.compile(
    r"^(?P<indent> *)(?:pub(?:\([^)]*\))? )?(?:const )?fn (?P<name>\w+)"
    r"(?:<[^>]*>)?\((?P<arguments>(?:[^()]|\([^()]*\))*)\)"
    r"(?: -> (?P<result>[^{;]*?))?"
    r"\s*(?:where[^{;]*)?[{;]",
    re.DOTALL | re.MULTILINE,
)
TEST_CODE = re.compile(
    r"^ *#\[cfg\(test\)\]\n(?: *#\[path = \"(?P<path>[^\"]*)\"\]\n)? *(?:pub\(crate\) )?mod |^ *#\[test\]",
    re.MULTILINE,
)
# A module in a file of its own, or one whose files are named in its braces.
MODULE = re.compile(r"^(?P<indent> *)mod (?P<name>\w+)(?P<end>;| \{)$", re.MULTILINE)
# Code that uses something of a platform, but not the line `pub mod platform;`.
PLATFORM = re.compile(r"^(?! *//).*(?:\bplatform::|::platform\b|\{.*\bplatform\b)", re.MULTILINE)
TYPE = re.compile(
    r"^ *(?:pub(?:\([^)]*\))? )?(?:struct|enum|trait|type) (?P<name>[A-Z]\w*)",
    re.MULTILINE,
)
VARIABLE = re.compile(
    r"\b(?:let mut|let|for|const|static) \(?(?!mut\b|str\b|char\b|Err\()([a-zA-Z_]\w*)"
)
TRAIT_IMPLEMENTATION = re.compile(
    r"^(?P<indent> *)impl\b[^{]*\bfor\b[^{]*\{(?!\})", re.MULTILINE
)


def find_trait_ranges(text):
    """Return the text ranges of all `impl Trait for Type` blocks."""
    ranges = []
    for match in TRAIT_IMPLEMENTATION.finditer(text):
        end = text.index("\n" + match["indent"] + "}", match.end() - 1)
        ranges.append((match.start(), end))
    return ranges


def read_documentation(text, position):
    """Return the documentation and attributes above a position."""
    documentation = []
    attributes = []
    for line in reversed(text[:position].splitlines()):
        line = line.strip()
        if line.startswith("///"):
            documentation.insert(0, line[3:].strip())
        elif line.startswith("#["):
            attributes.append(line)
        else:
            break
    return documentation, attributes


def split_arguments(text):
    """Return the argument names of a function, without self."""
    depth = 0
    parts = [""]
    for character in text.replace("->", ""):
        depth += character in "([{<"
        depth -= character in ")]}>"
        if character == "," and depth == 0:
            parts.append("")
        else:
            parts[-1] += character
    names = [part.split(":")[0].strip() for part in parts if ":" in part]
    return [re.sub(r"^(mut |_)", "", name) for name in names]


def check_words(name):
    """Yield a message for each abbreviation in a name."""
    words = re.findall(r"[A-Z]?[a-z0-9]+|[A-Z]+(?![a-z])", name)
    for word in words:
        if word.lower() in ABBREVIATIONS:
            yield f"{name}: '{word}' is an abbreviation"


def check_function_name(name):
    """Yield a message if a function name does not follow the rules."""
    first = name.split("_")[0]
    is_standard = name in STANDARD_NAMES or first in STANDARD_PREFIXES
    if not is_standard:
        if first not in VERBS | QUESTION_WORDS:
            yield f"{name}: does not start with a known verb"
        yield from check_words(name)


def check_summary(name, documentation):
    """Yield messages about the first paragraph of the documentation."""
    if not documentation:
        yield f"{name}: documentation is missing"
        return
    if not " ".join(documentation).split("  ")[0].strip():
        yield f"{name}: summary is missing"
    paragraph = " ".join(documentation).split(" # ")[0]
    if "." not in paragraph:
        yield f"{name}: summary is not a sentence"


def check_sections(name, documentation, arguments, result):
    """Yield messages about the sections of a function's documentation."""
    sections = [line[2:] for line in documentation if line.startswith("# ")]
    known = [section for section in SECTIONS if section in sections]
    if sections != known:
        yield f"{name}: sections are unknown or in the wrong order"
    listed = [
        match.group(1)
        for line in documentation
        if (match := re.match(r"\* `(\w+)` - \S", line))
    ]
    if listed != arguments:
        yield f"{name}: documents arguments {listed}, not {arguments}"
    result = (result or "").strip().removeprefix("io::")
    is_empty_result = result.startswith("Result<()")
    has_value = bool(result) and not is_empty_result
    if has_value != ("Returns" in sections):
        yield f"{name}: section Returns does not match the signature"
    if result.startswith("Result<") and "Errors" not in sections:
        yield f"{name}: section Errors is missing"


def check_text(text):
    """Yield (line number, message) for each problem in a source text."""

    def get_line(position):
        return text.count("\n", 0, position) + 1

    for number, line in enumerate(text.splitlines(), 1):
        # Rust cannot break the path of a file.
        if len(line) > MAX_WIDTH and not line.startswith('#[path = "'):
            yield number, f"line has {len(line)} characters"

    trait_ranges = find_trait_ranges(text)
    for match in FUNCTION.finditer(text):
        line = get_line(match.start())
        name = match["name"]
        if any(start < match.start() < end for start, end in trait_ranges):
            # The trait defines the name and the documentation.
            continue
        documentation, attributes = read_documentation(text, match.start())
        arguments = split_arguments(match["arguments"])
        messages = [
            *check_function_name(name),
            *check_summary(name, documentation),
        ]
        for argument in arguments:
            messages.extend(check_words(argument))
        if "#[test]" not in attributes and documentation:
            messages.extend(
                check_sections(name, documentation, arguments, match["result"])
            )
        for message in messages:
            yield line, message

    for match in TYPE.finditer(text):
        if any(start < match.start() < end for start, end in trait_ranges):
            continue
        documentation, _ = read_documentation(text, match.start())
        for message in [
            *check_words(match["name"]),
            *check_summary(match["name"], documentation),
        ]:
            yield get_line(match.start()), message

    for match in VARIABLE.finditer(text):
        for message in check_words(match.group(1)):
            yield get_line(match.start()), message


def find_unit_test(path):
    """Return where the unit tests of a source file belong.

    src/parser/files.rs has them in tests/unit/parser/test_files.rs. A module
    in src/parser/mod.rs is called parser, and so are its tests.
    """
    source = next(parent for parent in path.parents if parent.name == "src")
    module = path.relative_to(source).with_suffix("")
    if module.name == "mod":
        module = module.parent
    directory = source.parent / "tests" / "unit" / module.parent
    return directory / f"test_{module.name}.rs"


def check_unit_tests(crate):
    """Yield (path, line number, message) for unit tests in a wrong place."""
    named = set()
    for path in sorted((crate / "src").rglob("*.rs")):
        text = path.read_text()
        expected = find_unit_test(path)
        for match in TEST_CODE.finditer(text):
            line = text.count("\n", 0, match.start()) + 1
            place = expected.relative_to(crate)
            if not match["path"]:
                yield path, line, f"unit tests belong into {place}"
            elif (path.parent / match["path"]).resolve() != expected.resolve():
                yield path, line, f"the path of the tests is not {place}"
            else:
                named.add(expected)
    # Cargo would leave these out without a word.
    for path in sorted((crate / "tests" / "unit").rglob("*.rs")):
        if path not in named:
            yield path, 1, "no source file names these tests, so they never run"


def list_named_files(path):
    """Yield the files that a file of integration tests names with `mod`."""
    directory = path.parent if path.name == "main.rs" else path.with_suffix("")
    # The modules around this place, each with its indentation.
    around = []
    for match in MODULE.finditer(path.read_text()):
        indent = len(match["indent"])
        while around and around[-1][0] >= indent:
            around.pop()
        place = directory.joinpath(*(name for _, name in around), match["name"])
        if match["end"] == ";":
            yield place.with_suffix(".rs")
        else:
            around.append((indent, match["name"]))


def check_integration_tests(crate):
    """Yield (path, line number, message) for integration tests in a wrong place.

    Their directories are those of src. A file has the name of the module that
    it tests, or of a topic if it is about the whole directory.
    """
    directory = crate / "tests" / "integration"
    main_file = directory / "main.rs"
    if not main_file.exists():
        return
    for path in sorted((crate / "tests").glob("*.rs")):
        yield path, 1, "integration tests belong into tests/integration"
    waiting, named = [main_file], set()
    while waiting:
        path = waiting.pop()
        named.add(path)
        if path.exists():
            waiting.extend(list_named_files(path))
    for path in sorted(directory.rglob("*.rs")):
        if path not in named:
            yield path, 1, "no file names these tests, so they never run"
        parent = path.parent.relative_to(directory)
        module = crate / "src" / parent
        # A topic with parts, such as random.rs and random/numbers.rs.
        is_topic = path.parent.with_suffix(".rs").exists()
        is_module = module.with_suffix(".rs").exists() or (module / "mod.rs").exists()
        if parent.parts and not is_topic and not is_module:
            yield path, 1, f"src has no module {parent}"


def check_platforms(crate):
    """Yield (path, line number, message) for general code that names a platform.

    Only the platforms themselves and the programs in src/bin may do that.
    """
    source = crate / "src"
    platforms = source / "target" / "platform"
    if not platforms.exists():
        return
    for path in sorted(source.rglob("*.rs")):
        if platforms in path.parents or source / "bin" in path.parents:
            continue
        text = path.read_text()
        for match in PLATFORM.finditer(text):
            line = text.count("\n", 0, match.start()) + 1
            yield path, line, "only target/platform and bin may name a platform"


def main():
    """Check all files and return the exit status."""
    paths = [pathlib.Path(name) for name in sys.argv[1:]]
    paths = paths or sorted((ROOT / "crates").rglob("*.rs"))
    count = 0
    for path in paths:
        for line, message in sorted(check_text(path.read_text())):
            print(f"{path}:{line}: {message}")
            count += 1
    if not sys.argv[1:]:
        for crate in sorted((ROOT / "crates").iterdir()):
            problems = [
                *check_unit_tests(crate),
                *check_integration_tests(crate),
                *check_platforms(crate),
            ]
            for path, line, message in problems:
                print(f"{path}:{line}: {message}")
                count += 1
    print(f"{len(paths)} files, {count} problems")
    return 1 if count else 0


if __name__ == "__main__":
    sys.exit(main())
