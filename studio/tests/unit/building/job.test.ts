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

test("one setting for results serves all tools", () => {
    const build = (program: string): string => {
        const tool = findTool(program);
        assert.ok(tool);
        const job = prepareJob({
            tool,
            program,
            projectDirectory: "/work",
            outputDirectory: ".",
            results: ["tape", "header", "assembly"],
            arguments: [],
        });
        return job.arguments.join(" ");
    };
    assert.equal(
        build("game.asm"),
        "game.asm --tap game.tap --header game.inc",
    );
    // The assembly must not replace a source.
    assert.equal(
        build("game.zc"),
        "game.zc --tap game.tap --assembly game.zc.asm",
    );
});
