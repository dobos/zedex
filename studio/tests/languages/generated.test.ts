// Checks the colours of files that zasm writes.

import assert from "node:assert/strict";
import { test } from "node:test";

import { readTokens } from "../support/tokenizer.ts";

/** One line of each kind, as described in the `debug_file.rs` of zasm. */
const DEBUG_FILE = `zasm-debug 1
area 8000 17 code
area 9000 2
shared C000 2000
label 8010 main.next
proc 8000 15 main
external 0010 rom_print
constant -24 LIMIT
file 1 my file.asm
code 8000 2 1 5
origin 8000 2 2 12
used 8010 C 1 77
type 0 struct 3 Ball 0:1:x 1:2:next
variable 8003 1A 0 frame -4 ball
variable 0000 10000 0 address 9000 balls`;

const LISTING = `; test.asm
; address, bytes, T-states, line, source
8000                           10  main:
8000  3E 01             7      11      LD A,1
8002  18 FC            12      12+ .next: JR main
      = -5                      1  const X = -5
8004  01 02 03 04              13  DB 1,2,3,4,5
      05
      ... 90 bytes
                               14
                               15  ; the end`;

test("every line of a debug file has its colours", async () => {
    const lines = await readTokens("zedex-debug", DEBUG_FILE);
    for (const [index, tokens] of lines.entries()) {
        const line = DEBUG_FILE.split("\n")[index];
        assert.match(tokens[0]?.scope ?? "", /^keyword/, line);
        assert.ok(
            tokens.every((token) => token.scope !== ""),
            line,
        );
    }
    assert.equal(lines[8]?.at(-1)?.text, "my file.asm");
    const [damaged = []] = await readTokens("zedex-debug", "label main");
    assert.equal(damaged[0]?.scope, "", "damaged lines stand out");
});

test("a listing has its columns and the colours of the source", async () => {
    const lines = await readTokens("zedex-listing", LISTING);
    const texts = lines.map((tokens) =>
        tokens
            .map((token) => `${token.text}=${token.scope.replace(/^.*\./, "")}`)
            .join(" "),
    );
    assert.deepEqual(texts.slice(2, 9), [
        "8000=address 10=number main=label :=label",
        "8000=address 3E 01=bytes 7=time 11=number LD=instruction " +
            "A=register ,=comma 1=decimal",
        "8002=address 18 FC=bytes 12=time 12=number +=inserted .next=local " +
            ":=label JR=flow main=target",
        "= -5=value 1=number const=control X=constant ==operator " +
            "-=operator 5=decimal",
        "8004=address 01 02 03 04=bytes 13=number DB=data 1=decimal ,=comma " +
            "2=decimal ,=comma 3=decimal ,=comma 4=decimal ,=comma 5=decimal",
        "05=bytes",
        "... 90 bytes=line",
    ]);
    assert.equal(texts[10], "15=number ; the end=semicolon");
});
