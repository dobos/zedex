// Checks folding, indentation and comments of assembly sources.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import {
    EXTENSION_DIRECTORY,
    PROJECT_DIRECTORY,
} from "../support/tokenizer.ts";

/** The parts of the configuration that are checked here. */
interface Configuration {
    folding: { markers: { start: string; end: string } };
    indentationRules: Record<
        "increaseIndentPattern" | "decreaseIndentPattern",
        { pattern: string; flags: string }
    >;
}

const configuration = JSON.parse(
    readFileSync(new URL("languages/assembly.json", EXTENSION_DIRECTORY), {
        encoding: "utf8",
    }),
) as Configuration;
const { start, end } = configuration.folding.markers;
const { increaseIndentPattern, decreaseIndentPattern } =
    configuration.indentationRules;

const OPENING_LINES = [
    "proc main",
    "export proc main",
    "export optional proc main",
    "    IF DEBUG",
    "Macro wait count",
    "repeat 8",
    "struct Note",
    "place 0x0038",
];
const CLOSING_LINES = ["end", "    end proc", "END IF ; text"];
const OTHER_LINES = [
    "extern proc_name",
    "    LD A,1 ; if",
    "if: LD A,1",
    "end: RET",
    "section code",
    "places 5",
    "process 1",
    "ending",
];

test("blocks can be folded", () => {
    for (const line of OPENING_LINES) {
        assert.match(line, new RegExp(start));
        assert.doesNotMatch(line, new RegExp(end));
    }
    for (const line of CLOSING_LINES) {
        assert.match(line, new RegExp(end));
    }
    for (const line of OTHER_LINES) {
        assert.doesNotMatch(line, new RegExp(start));
        assert.doesNotMatch(line, new RegExp(end));
    }
});

test("blocks are indented", () => {
    const increase = new RegExp(
        increaseIndentPattern.pattern,
        increaseIndentPattern.flags,
    );
    const decrease = new RegExp(
        decreaseIndentPattern.pattern,
        decreaseIndentPattern.flags,
    );
    for (const line of [...OPENING_LINES, "else"]) {
        assert.match(line, increase);
    }
    for (const line of [...CLOSING_LINES, "else"]) {
        assert.match(line, decrease);
    }
    for (const line of OTHER_LINES) {
        assert.doesNotMatch(line, increase);
        assert.doesNotMatch(line, decrease);
    }
});

test("every block of the examples is closed", () => {
    for (const name of ["demo.asm", "messages.asm", "basic48.inc"]) {
        const path = new URL(
            `examples/z80/spectrum/basic48/${name}`,
            PROJECT_DIRECTORY,
        );
        const lines = readFileSync(path, "utf8").split("\n");
        const count = (pattern: string): number =>
            lines.filter((line) => new RegExp(pattern).test(line)).length;
        assert.equal(count(start), count(end), name);
    }
});
