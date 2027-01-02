// Checks the colors of ZC sources.

import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { test } from "node:test";

import { PROJECT_DIRECTORY, readTokens } from "../support/tokenizer.ts";

const EXAMPLES = [
    "library/generic/",
    "library/z80/",
    "library/z80/spectrum/",
    "library/z80/spectrum/basic48/",
    "examples/",
    "examples/z80/",
    "examples/z80/spectrum/",
    "examples/z80/spectrum/basic48/",
    "examples/circle/",
    "examples/circle/library/",
];
const WORDS = new URL("crates/zcc/src/words.rs", PROJECT_DIRECTORY);

/** Short names for the scopes, to keep the expected results readable. */
const SHORT_NAMES: Record<string, string> = {
    "constant.language.boolean": "boolean",
    "constant.numeric.binary": "number",
    "constant.numeric.decimal": "number",
    "constant.numeric.float": "number",
    "constant.numeric.hex": "number",
    "entity.name.function": "function",
    "entity.name.section": "section",
    "entity.name.type": "type",
    "entity.other.attribute-name": "attribute",
    "keyword.control": "control",
    "keyword.control.directive": "directive",
    "storage.modifier": "modifier",
    "storage.type.built-in": "type",
    "variable.other": "name",
    "variable.other.constant": "constant",
    "variable.other.enummember": "constant",
    "variable.other.property": "member",
    "variable.other.register": "register",
};

/**
 * Describe the tokens of a text, leaving out signs.
 *
 * @param text - One or more lines.
 * @returns A text such as `u8=type x=name`.
 */
async function describeText(text: string): Promise<string> {
    const lines = await readTokens("zedex-zc", text);
    return lines
        .flat()
        .filter(
            (token) => !/^(punctuation|keyword\.operator$)/.test(token.scope),
        )
        .filter((token) => token.scope !== "keyword.operator.assignment")
        .map(
            (token) =>
                `${token.text}=${SHORT_NAMES[token.scope] ?? token.scope}`,
        )
        .join(" ");
}

/**
 * Check the descriptions of several texts.
 *
 * @param cases - Each text with its expected description.
 */
async function checkCases(cases: [string, string][]): Promise<void> {
    for (const [text, expected] of cases) {
        assert.equal(await describeText(text), expected, text);
    }
}

test("every keyword of zcc has a color", async () => {
    const source = readFileSync(WORDS, "utf8");
    const words = [...source.matchAll(/^ {4}\("(\w+)", Keyword::/gm)];
    const count = /KEYWORDS: \[.*; (\d+)\]/.exec(source)?.[1];
    assert.equal(words.length, Number(count));
    for (const [, word = ""] of words) {
        const [tokens = []] = await readTokens("zedex-zc", word);
        assert.equal(tokens.length, 1, word);
        assert.match(
            tokens[0]?.scope ?? "",
            /^(keyword|storage|constant\.language)/,
            word,
        );
        // A longer name is not a keyword.
        assert.equal(await describeText(`${word}_x`), `${word}_x=name`);
    }
});

test("every sign of zcc is one token", async () => {
    const source = readFileSync(WORDS, "utf8");
    const signs = [...source.matchAll(/^ {4}\("(\W+)", Sign::/gm)];
    const count = /SIGNS: \[.*; (\d+)\]/.exec(source)?.[1];
    assert.equal(signs.length, Number(count));
    for (const [, sign = ""] of signs) {
        const [tokens = []] = await readTokens("zedex-zc", `a ${sign} b`);
        const token = tokens.find((other) => other.text === sign);
        assert.match(token?.scope ?? "", /^(keyword|punctuation)/, sign);
    }
});

test("types are found by their place", async () => {
    await checkCases([
        ["ball_state ball;", "ball_state=type ball=name"],
        ["ball_state* moving = x;", "ball_state=type moving=name x=name"],
        ["f5[N][2] table;", "f5=type N=constant 2=number table=name"],
        ["const f5* const p;", "const=modifier f5=type const=modifier p=name"],
        [
            "typedef f5 float;",
            "typedef=storage.type.typedef f5=type float=type",
        ],
        ["struct ball_state {", "struct=storage.type.struct ball_state=type"],
        [
            "function void key_callback(u8 key);",
            "function=storage.type.function void=type key_callback=type " +
                "u8=type key=name",
        ],
        ["key_callback h = on_key;", "key_callback=type h=name on_key=name"],
        ["x = a * b;", "x=name a=name b=name"],
        ["x = a*b;", "x=name a=name b=name"],
        [
            "f5 sin(in f5 angle, out u8 x)",
            "f5=type sin=function in=modifier f5=type angle=name " +
                "out=modifier u8=type x=name",
        ],
        ["read(out key);", "read=function out=modifier key=name"],
        [
            "[section(A)] override f;",
            "section=attribute A=section override=modifier f=name",
        ],
        [
            "[size(9), !default]\noverride section A;",
            "size=attribute 9=number default=attribute " +
                "override=modifier section=storage.type.section A=section",
        ],
        [
            "[at(5)]\nextern section A;",
            "at=attribute 5=number " +
                "extern=modifier section=storage.type.section A=section",
        ],
        [
            "override naked inline void stop() {",
            "override=modifier naked=modifier inline=modifier void=type " +
                "stop=function",
        ],
    ]);
});

test("a for loop can have several variables", async () => {
    const names = "i=name 0=number j=name 7=number i=name j=name i=name j=name";
    await checkCases([
        [
            "for (u8 i = 0, j = 7; i < j; i++, j--) {",
            `for=control u8=type ${names}`,
        ],
        ["for (i = 0, j = 7; i < j; i++, j--) {", `for=control ${names}`],
    ]);
});

test("casts are found by the rule of zcc", async () => {
    await checkCases([
        ["y = (f5)x;", "y=name f5=type x=name"],
        ["y = (f5)(-x);", "y=name f5=type x=name"],
        ["y = (f5)-x;", "y=name f5=name x=name"],
        ["y = (f5)*x;", "y=name f5=name x=name"],
        ["y = (ball_state*)x;", "y=name ball_state=type x=name"],
        ["return (f5)1.5;", "return=control f5=type 1.5=number"],
        ["if (done) stop();", "if=control done=name stop=function"],
        ["while (done) x++;", "while=control done=name x=name"],
        ["if ((f5)x < y) {", "if=control f5=type x=name y=name"],
        ["print(text);", "print=function text=name"],
    ]);
});

test("attributes are not indexes", async () => {
    await checkCases([
        [
            "[at(0x10), returns(CARRY), destroys(AF, DE_)]",
            "at=attribute 0x10=number returns=attribute CARRY=register " +
                "destroys=attribute AF=register DE_=register",
        ],
        [
            "f([register(HL)] u8* p)",
            "f=function register=attribute " + "HL=register u8=type p=name",
        ],
        ["[section(SLOW)]", "section=attribute SLOW=section"],
        ["    [careful]", "careful=attribute"],
        ["[careful] [at(0)]", "careful=attribute at=attribute 0=number"],
        ["x = table[i][j];", "x=name table=name i=name j=name"],
        ["place[HL] = 1;", "place=name HL=constant 1=number"],
        ["x = place[i];", "x=name place=name i=name"],
    ]);
});

test("sections and enumerations name their parts", async () => {
    await checkCases([
        [
            '[at(0x80), default, variables(RAM), file("a")]\n' +
                "section FAST;\nu8 x;",
            "at=attribute 0x80=number default=attribute " +
                "variables=attribute RAM=section file=attribute " +
                '"=string.quoted.double a=string.quoted.double ' +
                '"=string.quoted.double ' +
                "section=storage.type.section FAST=section u8=type x=name",
        ],
        [
            "use section FAST;",
            "use=keyword.control.import " + "section=storage.type FAST=section",
        ],
        [
            "enum { RED, second = RED + 1,\n    last }",
            "enum=storage.type.enum RED=constant second=constant " +
                "RED=constant 1=number last=constant",
        ],
        ["ball->x = other.y;", "ball=name x=member other=name y=member"],
    ]);
});

test("lines with # end with their line", async () => {
    await checkCases([
        [
            "#define SIZE 5\nu8 x;",
            "#define=directive SIZE=constant 5=number u8=type x=name",
        ],
        [
            "# if A && \\\n    B\nu8 x;",
            "# if=directive A=constant \\= B=constant u8=type x=name",
        ],
        [
            "enum {\n    A,\n#ifdef DEBUG\n    B\n#endif\n}",
            "enum=storage.type.enum A=constant #ifdef=directive " +
                "DEBUG=constant B=constant #endif=directive",
        ],
        // Two names in a row are no type and variable here.
        [
            "#define BIG SIZE * 2",
            "#define=directive BIG=constant SIZE=constant 2=number",
        ],
        [
            "#pragma warning(201, off)",
            "#pragma=directive warning=support.function.pragma " +
                "201=number off=constant.language.level",
        ],
        [
            "#pragma wide on",
            "#pragma=directive wide=support.function.pragma " +
                "on=constant.language.level",
        ],
        [
            "#pragma stroverflow(stars)",
            "#pragma=directive stroverflow=support.function.pragma " +
                "stars=constant.language.level",
        ],
        [
            "#pragma strbuffer(library)",
            "#pragma=directive strbuffer=support.function.pragma " +
                "library=constant.language.level",
        ],
        [
            "#pragma unassigned on",
            "#pragma=directive unassigned=support.function.pragma " +
                "on=constant.language.level",
        ],
    ]);
});

test("numbers and texts are those of zcc", async () => {
    for (const number of ["0", "25", "0xFF", "0b101", "1.5", "1.5e-3", "1e6"]) {
        assert.equal(await describeText(number), `${number}=number`);
    }
    for (const number of ["010", "0x", "0b2", "1_0", "5x", "1.5.2", "0x1.5"]) {
        assert.equal(
            await describeText(number),
            `${number}=invalid.illegal.number`,
        );
    }
    await checkCases([
        ["'a'", "'a'=string.quoted.single"],
        ["'\\x41'", "'\\x41'=string.quoted.single"],
        ["'ab'", "'ab'=invalid.illegal.character"],
        ["'\\q'", "'\\q'=invalid.illegal.character"],
        [
            "import <rom/text.zc>;",
            "import=keyword.control.import " +
                "<rom/text.zc>=string.quoted.other.path",
        ],
    ]);
    // Values in a text are expressions, with their own colors.
    const text = "string.quoted.double";
    const open = "{=punctuation.section.interpolation.begin";
    const close = "}=punctuation.section.interpolation.end";
    const [joined = [], , behind = []] = await readTokens(
        "zedex-zc",
        '$"{{a}} {5 + \'x\'}!{"b"}" /\n$"{5\nu8 x;',
    );
    assert.deepEqual(
        joined.map((token) => `${token.text}=${token.scope}`),
        [
            `$"=${text}`,
            "{{=constant.character.escape",
            `a=${text}`,
            "}}=constant.character.escape",
            open,
            "5=constant.numeric.decimal",
            "+=keyword.operator",
            "'x'=string.quoted.single",
            close,
            `!=${text}`,
            open,
            `"=${text}`,
            `b=${text}`,
            `"=${text}`,
            close,
            `"=${text}`,
            "/=keyword.operator",
        ],
    );
    assert.equal(behind[0]?.scope, "storage.type.built-in");
    // A : behind a value begins a format, if it does not belong to a ?.
    const [formats = []] = await readTokens(
        "zedex-zc",
        '$"{n,8:X4}{a ? b : c}{a ? b : c:T}"',
    );
    const letters = formats.filter((token) => /^(b|c|X4|T)$/.test(token.text));
    assert.deepEqual(
        letters.map((token) => `${token.text}=${token.scope}`),
        [
            "X4=constant.other.format",
            "b=variable.other",
            "c=variable.other",
            "b=variable.other",
            "c=variable.other",
            "T=constant.other.format",
        ],
    );
    // A text that is still open ends with its line.
    const [first = [], second = []] = await readTokens(
        "zedex-zc",
        '"a\\n\\q // b\nu8 x;',
    );
    const scopes = first.map((token) => `${token.text}=${token.scope}`);
    assert.ok(scopes.includes("\\n=constant.character.escape"));
    assert.ok(scopes.includes("\\q=invalid.illegal.escape"));
    assert.ok(scopes.includes("// b=string.quoted.double"));
    assert.equal(second[0]?.scope, "storage.type.built-in");
});

test("asm blocks have the colors of assembly", async () => {
    const instruction = "keyword.other.instruction";
    const flow = "keyword.control.flow";
    const start = "asm=keyword.control.assembly";
    await checkCases([
        [
            "asm { EX AF,AF' }\nu8 x;",
            `${start} EX=${instruction} AF=register AF'=register ` +
                "u8=type x=name",
        ],
        [
            "asm {\n    RET ; not } here\n}\nu8 x;",
            `${start} RET=${flow} ` +
                "; not } here=comment.line.semicolon u8=type x=name",
        ],
        [
            "asm\n{\n    LD A,'}'\n    DB \"}\"\n}\nu8 x;",
            `${start} LD=${instruction} A=register ` +
                "'}'=string.quoted.single DB=storage.type.data " +
                "}=string.quoted.double u8=type x=name",
        ],
        [
            "[destroys(A)] asm { RET }",
            `destroys=attribute A=register ${start} RET=${flow}`,
        ],
    ]);
});

test("everything in the examples has a color", async () => {
    const names = EXAMPLES.flatMap((directory) =>
        readdirSync(new URL(directory, PROJECT_DIRECTORY))
            .filter((name) => name.endsWith(".zc"))
            .map((name) => directory + name),
    ).filter((name) => !/(messages|names)\.zc$/.test(name));
    assert.ok(names.length >= 12);
    for (const name of names) {
        const text = readFileSync(new URL(name, PROJECT_DIRECTORY), "utf8");
        const types = new Set(
            [
                ...text.matchAll(
                    /^struct (\w+)|^typedef .* (\w+);|^function .* (\w+)\(/gm,
                ),
            ].map((match) => match[1] ?? match[2] ?? match[3]),
        );
        for (const type of [
            "f5",
            "float",
            "memory_block",
            "sprite_data",
            "str_callback",
        ]) {
            types.add(type);
        }
        const lines = await readTokens("zedex-zc", text);
        for (const [index, tokens] of lines.entries()) {
            const place = `${name}:${String(index + 1)}`;
            for (const token of tokens) {
                assert.doesNotMatch(token.scope, /invalid/, place);
                assert.notEqual(token.scope, "", `${place} ${token.text}`);
                if (token.scope === "entity.name.type") {
                    assert.ok(types.has(token.text), `${place} ${token.text}`);
                } else if (types.has(token.text)) {
                    assert.fail(`${place} ${token.text} is a type`);
                }
            }
        }
        // A block that does not end would color the last line wrongly.
        const last = lines
            .flat()
            .findLast((token) => !token.scope.includes("comment"));
        assert.match(last?.scope ?? "", /^punctuation/, name);
    }
});
