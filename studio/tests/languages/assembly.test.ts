// Checks the colors of assembly sources.

import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { test } from "node:test";

import { PROJECT_DIRECTORY, readTokens } from "../support/tokenizer.ts";

const EXAMPLES = new URL("examples/z80/spectrum/basic48/", PROJECT_DIRECTORY);
const ASSEMBLER = new URL("crates/zasm/src/", PROJECT_DIRECTORY);

/** The scope of words that are neither instructions nor statements. */
const MACRO_SCOPE = "entity.name.function.macro.use";

/**
 * Read a source file of the assembler up to its tests.
 *
 * @param name - Name of the file.
 * @returns The text.
 */
function readAssemblerSource(name: string): string {
    const text = readFileSync(new URL(name, ASSEMBLER), "utf8");
    return text.split("#[cfg(test)]")[0] ?? "";
}

/**
 * Find all words in quotes in a part of a source file.
 *
 * @param text - The source file.
 * @param start - Text at which the part begins.
 * @param end - Text at which it ends.
 * @returns The words.
 */
function findWords(text: string, start: string, end: string): string[] {
    const from = text.indexOf(start);
    assert.notEqual(from, -1, `${start} is not in the assembler any more`);
    const part = text.slice(from + start.length);
    const words = part.slice(0, part.indexOf(end)).matchAll(/"([^" ]+)"/g);
    return [...words].map((word) => word[1] ?? "");
}

/**
 * Describe the tokens of a line, leaving out signs.
 *
 * @param line - The line.
 * @returns A text such as `LD=keyword.other.instruction A=...`.
 */
async function describeLine(line: string): Promise<string> {
    const [tokens = []] = await readTokens("zedex-asm", line);
    return tokens
        .filter(
            (token) => !/^(punctuation|keyword\.operator)/.test(token.scope),
        )
        .map((token) => `${token.text}=${token.scope}`)
        .join(" ");
}

test("every instruction of zasm has a color", async () => {
    const source = readAssemblerSource("target/z80/instruction.rs");
    const words = [
        ...findWords(source, "PLAIN_INSTRUCTIONS", "];"),
        ...findWords(source, "OPERAND_INSTRUCTIONS", "];"),
    ];
    assert.ok(words.length > 60);
    for (const word of words) {
        for (const text of [word, word.toLowerCase()]) {
            const [tokens = []] = await readTokens("zedex-asm", ` ${text}`);
            const scope = tokens[0]?.scope ?? "";
            assert.match(scope, /^keyword\.(other|control)/, text);
        }
    }
});

test("every statement of zasm has a color", async () => {
    const source = readAssemblerSource("statement.rs");
    const start = "match name.as_str() {";
    const arms = source.slice(
        source.indexOf(start),
        source.indexOf("_ if is_"),
    );
    const statements = [...arms.matchAll(/^ {8}("[^=]*") =>/gm)]
        .flatMap((arm) => (arm[1] ?? "").split("|"))
        .map((word) => word.trim().replaceAll('"', ""));
    statements.push(...findWords(source, "LATER_STATEMENTS", "];"));
    assert.ok(statements.length > 35);
    for (const word of statements) {
        const text = `${word.toLowerCase()} name`;
        const [tokens = []] = await readTokens("zedex-asm", text);
        assert.match(tokens[0]?.scope ?? "", /^(keyword|storage)/, word);
        assert.equal(tokens[0]?.text, word.toLowerCase());
    }
});

test("every register and condition of zasm has a color", async () => {
    const source = readAssemblerSource("target/z80/operand.rs");
    const words = findWords(source, "NAMED_OPERANDS", "];");
    assert.equal(words.length, 30);
    for (const word of words) {
        const [tokens = []] = await readTokens("zedex-asm", ` LD ${word},1`);
        const scope = tokens[1]?.scope ?? "";
        assert.match(scope, /register$|condition$/, word);
        assert.equal(tokens[1]?.text, word);
    }
});

test("lines are split like in zasm", async () => {
    const instruction = "keyword.other.instruction";
    const register = "variable.other.register";
    const control = "keyword.control";
    const cases: [string, string][] = [
        [
            "main: ld a,(ix+Note.pitch) ; text",
            `main=entity.name.function.label ld=${instruction} a=${register} ` +
                `ix=${register} Note=variable.other.object ` +
                "pitch=variable.other.property ; text=comment.line.semicolon",
        ],
        ["\tEX AF,AF'", `EX=${instruction} AF=${register} AF'=${register}`],
        ["\tEX AF,AF_", `EX=${instruction} AF=${register} AF_=${register}`],
        [
            ".next: JR NZ,.next",
            ".next=entity.name.label.local JR=keyword.control.flow " +
                "NZ=constant.language.condition .next=entity.name.label.local",
        ],
        [
            "CALL print_text",
            "CALL=keyword.control.flow print_text=entity.name.function.target",
        ],
        [
            "const LIMIT = 0b11 + %101 + $FF + 0FFh + 12 % 5",
            `const=${control} LIMIT=variable.other.constant ` +
                "0b11=constant.numeric.binary %101=constant.numeric.binary " +
                "$FF=constant.numeric.hex 0FFh=constant.numeric.hex " +
                "12=constant.numeric.decimal 5=constant.numeric.decimal",
        ],
        [
            "SIZE EQU $ - start",
            `SIZE=variable.other.constant EQU=${control} ` +
                "$=variable.language.address start=",
        ],
        [
            "SIZE: EQU 1",
            `SIZE=variable.other.constant EQU=${control} ` +
                "1=constant.numeric.decimal",
        ],
        [
            "export optional proc f1 (HL text) returns A changes F",
            `export=${control} optional=${control} proc=${control} ` +
                `f1=entity.name.function HL=${register} text= ` +
                `returns=${control} A=${register} changes=${control} ` +
                `F=${register}`,
        ],
        [
            "section code, start = 0, noload",
            `section=${control} code=entity.name.namespace.section ` +
                "start=storage.modifier 0=constant.numeric.decimal " +
                "noload=storage.modifier",
        ],
        [
            "macro m1 a, count",
            `macro=${control} m1=entity.name.function.macro ` +
                "a=variable.parameter count=variable.parameter",
        ],
        // Words of statements are free as names elsewhere.
        [
            "text: LD HL,text",
            `text=entity.name.function.label LD=${instruction} ` +
                `HL=${register} text=`,
        ],
        [
            "print_at 1, 8",
            `print_at=${MACRO_SCOPE} ` +
                "1=constant.numeric.decimal 8=constant.numeric.decimal",
        ],
        ["end proc", `end=${control} proc=${control}`],
        [
            "LD A,';'",
            `LD=${instruction} A=${register} ` + "';'=string.quoted.single",
        ],
        ["byte 1_0", "byte=storage.type.data 1_0=invalid.illegal.number"],
    ];
    for (const [line, expected] of cases) {
        assert.equal(await describeLine(line), expected, line);
    }
});

test("texts know their prefix and their escapes", async () => {
    const [tokens = [], next = []] = await readTokens(
        "zedex-asm",
        'DB z"a;\\n\\q", "open\nNOP',
    );
    const scopes = tokens.map((token) => `${token.text}=${token.scope}`);
    assert.ok(scopes.includes("z=storage.type.string"));
    assert.ok(scopes.includes("a;=string.quoted.double"));
    assert.ok(scopes.includes("\\n=constant.character.escape"));
    assert.ok(scopes.includes("\\q=invalid.illegal.escape"));
    // A text that is still open ends with its line.
    assert.equal(next[0]?.scope, "keyword.other.instruction");
});

test("the examples have no unknown words", async () => {
    const names = readdirSync(EXAMPLES).filter((name) =>
        /\.(asm|inc)$/.test(name),
    );
    assert.ok(names.length >= 4);
    for (const name of names) {
        const text = readFileSync(new URL(name, EXAMPLES), "utf8");
        const macros = [...text.matchAll(/^macro (\w+)/gm)].map(
            (match) => match[1],
        );
        const lines = await readTokens("zedex-asm", text);
        for (const [index, tokens] of lines.entries()) {
            const place = `${name}:${String(index + 1)}`;
            for (const token of tokens) {
                assert.doesNotMatch(token.scope, /invalid/, place);
                if (token.scope === MACRO_SCOPE) {
                    assert.ok(macros.includes(token.text), place);
                }
            }
        }
    }
});
