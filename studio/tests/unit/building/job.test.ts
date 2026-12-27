// Checks the command line for a build.

import assert from "node:assert/strict";
import { test } from "node:test";

import { prepareJob } from "../../../src/building/job.ts";
import { findTool } from "../../../src/building/tools.ts";

test("paths inside of the project are short", () => {
    const tool = findTool("demo.asm");
    assert.ok(tool);
    const request = {
        tool,
        program: "source/my demo.asm",
        projectDirectory: "/work",
        outputDirectory: "target",
        results: ["tape", "debugFile"] as const,
        arguments: ["--sizes"],
    };
    assert.deepEqual(prepareJob(request), {
        arguments: [
            "source/my demo.asm",
            "--tap",
            "target/my demo.tap",
            "--debug-file",
            "target/my demo.dbg",
            "--sizes",
        ],
        workingDirectory: "/work",
        outputDirectory: "/work/target",
        results: {
            tape: "/work/target/my demo.tap",
            debugFile: "/work/target/my demo.dbg",
        },
    });
    const outside = prepareJob({ ...request, outputDirectory: "/tmp/out" });
    assert.equal(outside.arguments[2], "/tmp/out/my demo.tap");
});
