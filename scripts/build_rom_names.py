"""Build the names of the original ROM for the debugger.

Reads the disassembly in third_party/spectrum-rom-disassembly, turns it into
source code for zasm, assembles it and compares the result with the ROM. If
both are equal, zasm's debug file is stored next to the ROM, where the
emulator finds it.
Run: python -I scripts/build_rom_names.py [path of zasm]
"""

import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
DISASSEMBLY = ROOT / "third_party/spectrum-rom-disassembly/rom.skool"
SOURCE = DISASSEMBLY.with_name("rom.asm")
ROM = ROOT / "third_party/spectrum-roms/48.rom"
ASSEMBLER = ROOT / "target/release/zasm"

ROM_SIZE = 0x4000
LABEL = re.compile(r"@label=(\w+)")
# A letter or sign for the kind of line, the address and the instruction.
INSTRUCTION = re.compile(r"[a-z* ]\$([0-9A-F]{4}) (.*)")
# A text, in which a backslash protects the next character.
TEXT = r'"(?:\\.|[^"\\])*"'
CHARACTER = re.compile(r'"(\\.|[^"\\])"')


def strip_comment(text):
    """Return an instruction without the comment behind it."""
    match = re.match(rf"(?:{TEXT}|[^;\"])*", text)
    return match.group().strip()


def convert_instruction(text):
    """Return an instruction in the notation of zasm.

    A single character in quotes is a number, which can be part of a
    calculation, so it gets single quotes. Longer texts stay as they are.
    """
    text = strip_comment(text)

    def replace_text(match):
        character = CHARACTER.fullmatch(match.group())
        if not character:
            return match.group()
        value = character.group(1).replace('\\"', '"').replace("'", "\\'")
        return f"'{value}'"

    return re.sub(TEXT, replace_text, text)


def convert_disassembly(lines):
    """Return the source code for zasm as a list of lines.

    The system variables are in RAM. They become external names, because
    the ROM does not contain them.
    """
    source = ["; Made by scripts/build_rom_names.py. Do not edit.", "org 0"]
    label = None
    for line in lines:
        if match := LABEL.match(line):
            label = match.group(1)
        elif match := INSTRUCTION.match(line):
            address = int(match.group(1), 16)
            if address < ROM_SIZE:
                if label:
                    source.append(f"{label}:")
                source.append(f"    {convert_instruction(match.group(2))}")
            elif label:
                source.append(f"extern {label} = 0x{address:04X}")
            label = None
    return source


def compare_images(image, rom):
    """Stop the program with a message if two images are not equal."""
    if len(image) != len(rom):
        sys.exit(f"the result has {len(image)} bytes, the ROM {len(rom)}")
    for address, (byte, expected) in enumerate(zip(image, rom)):
        if byte != expected:
            sys.exit(
                f"{address:04X}: {byte:02X} instead of {expected:02X}"
            )


def strip_source_lines(text):
    """Return a debug file without the records about source lines.

    The debugger would show the disassembly as the source of the ROM and
    step through it, although it says no more than the instructions.
    """
    kinds = ("file ", "code ", "used ")
    lines = text.splitlines(keepends=True)
    return "".join(line for line in lines if not line.startswith(kinds))


def main():
    """Convert, assemble and compare, and keep the debug file."""
    assembler = sys.argv[1] if len(sys.argv) > 1 else ASSEMBLER
    lines = DISASSEMBLY.read_text(encoding="utf-8").splitlines()
    source = convert_disassembly(lines)
    SOURCE.write_text("\n".join(source) + "\n", encoding="utf-8")
    image = SOURCE.with_suffix(".bin")
    names = SOURCE.with_suffix(".dbg")
    subprocess.run(
        [assembler, SOURCE, "--output", image, "--debug-file", names],
        check=True,
    )
    compare_images(image.read_bytes(), ROM.read_bytes())
    image.unlink()
    target = ROM.with_suffix(".dbg")
    text = strip_source_lines(names.read_text(encoding="utf-8"))
    target.write_text(text, encoding="utf-8")
    names.unlink()
    count = sum(line.endswith(":") for line in source)
    print(f"{count} names of the ROM written to {target}")


if __name__ == "__main__":
    main()
