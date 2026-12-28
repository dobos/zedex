// Checks which tool builds a file, and what it can make.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import { findTool } from "../../../src/building/tools.ts";
import {
    EXTENSION_DIRECTORY,
    PROJECT_DIRECTORY,
} from "../../support/tokenizer.ts";

/** A setting or attribute that can be a list of words. */
interface Property {
    items?: { enum?: string[]; enumDescriptions?: string[] };
}

const manifest = JSON.parse(
    readFileSync(new URL("package.json", EXTENSION_DIRECTORY), "utf8"),
) as {
    contributes: {
        configuration: {
            properties: Record<string, Property>;
        };
        taskDefinitions: { properties: Record<string, Property> }[];
    };
};

test("a tool is chosen by the ending of the main file", () => {
    assert.equal(findTool("a/demo.asm")?.name, "zasm");
    assert.equal(findTool("DEMO.ASM")?.name, "zasm");
    assert.equal(findTool("game.zc")?.name, "zcc");
    assert.equal(findTool("spectrum48.inc"), undefined);
});

/** The sources in which each tool reads its options. */
const TOOL_SOURCES = {
    "demo.asm": "crates/assembler/src/main.rs",
    "demo.zc": "crates/zcc/src/settings.rs",
};

test("the settings offer all results, and the tools still know them", () => {
    const kinds = new Set<string>();
    for (const [program, path] of Object.entries(TOOL_SOURCES)) {
        const tool = findTool(program);
        assert.ok(tool);
        const source = readFileSync(new URL(path, PROJECT_DIRECTORY), "utf8");
        for (const [kind, { option }] of Object.entries(tool.results)) {
            kinds.add(kind);
            assert.ok(source.includes(`"${option}"`), option);
        }
        const { properties } = manifest.contributes.configuration;
        assert.ok(properties[`zedex.${tool.argumentsSetting}`], tool.name);
    }
    const { configuration, taskDefinitions } = manifest.contributes;
    for (const { items } of [
        configuration.properties["zedex.build.results"],
        taskDefinitions[0]?.properties["results"],
    ].filter((property) => property !== undefined)) {
        assert.deepEqual(items?.enum?.toSorted(), [...kinds].toSorted());
        assert.equal(items.enumDescriptions?.length, kinds.size);
    }
});
