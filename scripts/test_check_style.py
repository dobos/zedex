"""Test the style checker. Run: python scripts/test_check_style.py"""

import pathlib
import tempfile
import unittest

import check_style

GOOD = """
/// Read one byte.
///
/// # Arguments
/// * `address` - Address to read.
///
/// # Returns
/// The byte.
fn read_byte(&self, address: u16) -> u8 {
"""


class StyleTest(unittest.TestCase):
    """Checks that problems are found and good code is accepted."""

    def check(self, text, expected):
        """Check that exactly one message contains the expected text."""
        messages = [message for _, message in check_style.check_text(text)]
        self.assertEqual(len(messages), 1, messages)
        self.assertIn(expected, messages[0])

    def test_good_function(self):
        self.assertEqual(list(check_style.check_text(GOOD)), [])

    def test_verb(self):
        self.check(GOOD.replace("read_byte", "byte_read"), "verb")

    def test_abbreviation(self):
        self.check(GOOD.replace("address", "addr"), "abbreviation")
        self.check("let mut ptr = 1;", "abbreviation")

    def test_missing_argument(self):
        self.check(GOOD.replace("* `address`", "* `other`"), "arguments")

    def test_missing_result(self):
        text = GOOD.replace("/// # Returns\n/// The byte.\n", "")
        self.check(text, "Returns")

    def test_missing_documentation(self):
        self.check("struct Tape {", "documentation")

    def test_line_length(self):
        self.check("x" * 81, "81 characters")

    def check_crate(self, files, expected):
        """Check the messages about the places of tests in a crate."""
        with tempfile.TemporaryDirectory() as directory:
            crate = pathlib.Path(directory)
            for name, text in files.items():
                path = crate / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(text)
            found = check_style.check_unit_tests(crate)
            messages = [message for _, _, message in found]
        self.assertEqual(len(messages), len(expected), messages)
        for message, part in zip(messages, expected):
            self.assertIn(part, message)

    def test_unit_tests(self):
        link = '#[cfg(test)]\n#[path = "{}"]\nmod tests;\n'
        good = {
            "src/a.rs": link.format("../tests/unit/test_a.rs"),
            "src/a/b.rs": link.format("../../tests/unit/a/test_b.rs"),
            "src/c/mod.rs": link.format("../../tests/unit/test_c.rs"),
            "tests/unit/test_a.rs": "",
            "tests/unit/a/test_b.rs": "",
            "tests/unit/test_c.rs": "",
            "tests/whole.rs": "",
        }
        self.check_crate(good, [])
        wrong = {"src/d.rs": link.format("../tests/unit/test_a.rs")}
        self.check_crate(good | wrong, ["is not tests/unit/test_d.rs"])
        self.check_crate(good | {"tests/unit/test_d.rs": ""}, ["never run"])

    def test_inner_tests(self):
        expected = ["belong into tests/unit/test_a.rs"]
        self.check_crate({"src/a.rs": "#[cfg(test)]\nmod tests;\n"}, expected)
        text = "#[cfg(test)]\nmod tests {\n    #[test]\n    fn f() {}\n}\n"
        self.check_crate({"src/a.rs": text}, expected * 2)


if __name__ == "__main__":
    unittest.main()
