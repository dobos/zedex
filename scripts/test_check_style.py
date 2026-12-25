"""Test the style checker. Run: python scripts/test_check_style.py"""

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


if __name__ == "__main__":
    unittest.main()
