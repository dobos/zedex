"""Download a sample of the SingleStepTests Z80 cases as one text file.

The full set is 1.4 GB. Only the first cases of each opcode are fetched.
Run: python scripts/fetch_instruction_tests.py [cases per opcode] [output]
"""

import json
import pathlib
import sys
import urllib.parse
import urllib.request
from concurrent.futures import ThreadPoolExecutor

REPOSITORY = "SingleStepTests/z80"
TREE_URL = f"https://api.github.com/repos/{REPOSITORY}/git/trees/main?recursive=1"
FILE_URL = f"https://raw.githubusercontent.com/{REPOSITORY}/main/"
OUTPUT = (
    pathlib.Path(__file__).parent.parent
    / "third_party/z80-tests/instruction-tests.txt"
)
REGISTERS = (
    "pc sp a b c d e f h l i r wz ix iy af_ bc_ de_ hl_ im q iff1 iff2"
).split()
BYTES_PER_CASE = 2500


def read_url(url, byte_count=None):
    """Return the content of a URL, or only its first bytes."""
    request = urllib.request.Request(url)
    if byte_count:
        request.add_header("Range", f"bytes=0-{byte_count - 1}")
    with urllib.request.urlopen(request, timeout=60) as response:
        return response.read()


def parse_cases(text, count):
    """Return the first complete cases of a possibly truncated JSON list."""
    decoder = json.JSONDecoder()
    cases = []
    position = 1
    while len(cases) < count:
        case, position = decoder.raw_decode(text, position)
        cases.append(case)
        while text[position : position + 1] in (",", " ", "\n"):
            position += 1
        if text[position : position + 1] == "]":
            break
    return cases


def format_case(case):
    """Return a case as one line of text; see the README for the format."""

    def format_registers(state):
        return " ".join(str(state[name]) for name in REGISTERS)

    def format_memory(state):
        return " ".join(f"{address}:{value}" for address, value in state["ram"])

    return ";".join(
        [
            case["name"],
            format_registers(case["initial"]),
            format_memory(case["initial"]),
            format_registers(case["final"]),
            format_memory(case["final"]),
            " ".join(str(cycle[0]) for cycle in case["cycles"]),
            " ".join(f"{p}:{v}:{d}" for p, v, d in case.get("ports", [])),
        ]
    )


def fetch_cases(path, count):
    """Return the formatted cases of one opcode file."""
    url = FILE_URL + urllib.parse.quote(path)
    size = count * BYTES_PER_CASE
    while True:
        text = read_url(url, size).decode("ascii")
        try:
            return [format_case(case) for case in parse_cases(text, count)]
        except json.JSONDecodeError:
            size *= 4


def main():
    """Fetch all opcodes and write the output file."""
    count = int(sys.argv[1]) if len(sys.argv) > 1 else 10
    output = pathlib.Path(sys.argv[2]) if len(sys.argv) > 2 else OUTPUT
    tree = json.loads(read_url(TREE_URL))["tree"]
    paths = [
        entry["path"]
        for entry in tree
        if entry["path"].startswith("v1/") and entry["path"].endswith(".json")
    ]
    with ThreadPoolExecutor(12) as pool:
        results = pool.map(lambda path: fetch_cases(path, count), paths)
        lines = [line for cases in results for line in cases]
    output.write_text("\n".join(lines) + "\n")
    print(f"{len(lines)} cases of {len(paths)} opcodes")


if __name__ == "__main__":
    main()
