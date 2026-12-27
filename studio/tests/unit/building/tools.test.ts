// Checks which tool builds a file, and what it can make.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import { findTool } from "../../../src/building/tools.ts";
import {
    EXTENSION_DIRECTORY,
    PROJECT_DIRECTORY,
} from "../../support/tokenizer.ts";

const manifest = JSON.parse(
    readFileSync(new URL("package.json", EXTENSION_DIRECTORY), "utf8"),
) as {
    contributes: {
        configuration: {
            properties: Record<string, { items?: { enum?: string[] } }>;
        };
    };
};

test("a tool is chosen by the ending of the main file", () => {
    assert.equal(findTool("a/demo.asm")?.name, "zasm");
    assert.equal(findTool("DEMO.ASM")?.name, "zasm");
    assert.equal(findTool("spectrum48.inc"), undefined);
});

test("the settings offer all results of zasm", () => {
    const tool = findTool("demo.asm");
    assert.ok(tool);
    const { properties } = manifest.contributes.configuration;
    assert.deepEqual(
        properties["zedex.build.results"]?.items?.enum?.toSorted(),
        Object.keys(tool.results).toSorted(),
    );
    // zasm still has these options.
    const source = readFileSync(
        new URL("crates/assembler/src/main.rs", PROJECT_DIRECTORY),
        "utf8",
    );
    for (const { option } of Object.values(tool.results)) {
        assert.ok(source.includes(`take_value("${option}")`), option);
    }
});
