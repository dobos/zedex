// Checks that builds start the right tool and that messages are found.

import assert from "node:assert/strict";
import {
    chmodSync,
    existsSync,
    mkdirSync,
    mkdtempSync,
    readFileSync,
    rmSync,
    writeFileSync,
} from "node:fs";
import { join } from "node:path";
import { after, beforeEach, test } from "node:test";
import { fileURLToPath } from "node:url";

import { type FakeTask, startExtension, world } from "../support/editor.ts";
import {
    EXTENSION_DIRECTORY,
    PROJECT_DIRECTORY,
} from "../support/tokenizer.ts";

/** A way to read messages, as in `package.json`. */
interface Matcher {
    name: string;
    pattern: { regexp: string } & Record<string, number | string>;
}

const manifest = JSON.parse(
    readFileSync(new URL("package.json", EXTENSION_DIRECTORY), "utf8"),
) as {
    contributes: {
        problemMatchers: Matcher[];
        configuration: {
            properties: Record<string, { default: unknown }>;
        };
    };
};

/** Stands in for zasm: shows its options, and fails for a bad program. */
const FAKE_TOOL = `#!/usr/bin/env node
const options = process.argv.slice(2);
console.log("options: " + options.join(" "));
if (options[0].includes("bad")) {
    console.error(options[0] + ":3: error Z0204: 300 is not a byte");
    process.exitCode = 1;
}
`;

const buildDirectory = fileURLToPath(new URL("build/", EXTENSION_DIRECTORY));
mkdirSync(buildDirectory, { recursive: true });
const directory = mkdtempSync(join(buildDirectory, "test-"));
after(() => {
    rmSync(directory, { recursive: true });
});
mkdirSync(join(directory, "tools"));
mkdirSync(join(directory, "source"));
writeFileSync(join(directory, "tools", "zasm"), FAKE_TOOL);
chmodSync(join(directory, "tools", "zasm"), 0o755);
process.env["PATH"] =
    `${process.env["PATH"] ?? ""}:${process.execPath.replace(/\/node$/, "")}`;

await startExtension();

beforeEach(() => {
    world.projectDirectory = directory;
    world.openFile = "";
    world.messages.length = 0;
    world.startedTasks.length = 0;
    world.settings.clear();
    world.settings.set("zedex.toolsDirectory", "tools");
    for (const name of ["zedex.build.results"]) {
        const setting = manifest.contributes.configuration.properties[name];
        world.settings.set(name, setting?.default);
    }
});

/**
 * Run a task to its end.
 *
 * @param task - The task.
 * @returns What it wrote, and its exit status.
 */
async function runTask(
    task: FakeTask | undefined,
): Promise<{ output: string; status: number }> {
    assert.ok(task);
    const terminal = await task.execution.start(task.definition);
    let output = "";
    terminal.onDidWrite((text) => {
        output += text;
    });
    return new Promise((resolve) => {
        terminal.onDidClose((status) => {
            resolve({ output, status });
        });
        terminal.open();
    });
}

/**
 * Press the button for building.
 *
 * @returns The task that was started, if there is one.
 */
async function pressBuild(): Promise<FakeTask | undefined> {
    world.startedTasks.length = 0;
    world.commands.get("zedex.build")?.();
    await new Promise((resolve) => setTimeout(resolve, 5));
    return world.startedTasks[0];
}

/**
 * Read a line as VS Code does for the Problems panel.
 *
 * @param line - A line of the output.
 * @returns The parts of each message that was found.
 */
function findProblems(line: string): Record<string, string | undefined>[] {
    return manifest.contributes.problemMatchers.flatMap(({ pattern }) => {
        const match = new RegExp(pattern.regexp).exec(line);
        if (!match) {
            return [];
        }
        const parts = Object.entries(pattern)
            .filter(([, group]) => typeof group === "number")
            .map(([name, group]) => [name, match[Number(group)]]);
        return [
            Object.fromEntries(parts) as Record<string, string | undefined>,
        ];
    });
}

test("the open program is built with the settings", async () => {
    world.openFile = join(directory, "source", "demo.asm");
    world.settings.set("zedex.assembler.arguments", ["--sizes"]);
    const task = await pressBuild();
    assert.equal(task?.name, "build source/demo.asm");
    const { output, status } = await runTask(task);
    assert.equal(status, 0);
    assert.match(
        output,
        /options: source\/demo\.asm --tap build\/demo\.tap --debug-file build\/demo\.dbg --sizes\r\n$/,
    );
    assert.ok(existsSync(join(directory, "build")));

    // An included file belongs to the last program.
    world.openFile = join(directory, "source", "names.inc");
    assert.equal((await pressBuild())?.name, "build source/demo.asm");

    world.settings.set("zedex.build.program", "source/main.asm");
    assert.equal((await pressBuild())?.name, "build source/main.asm");
});

test("a task in tasks.json can replace the settings", async () => {
    const provider = world.providers.get("zedex");
    const definition = {
        type: "zedex",
        program: "source/rom.asm",
        outputDirectory: "rom",
        results: ["binary"],
        arguments: [],
    };
    const task = provider?.resolveTask({ definition, name: "ROM" });
    assert.equal(task?.definition, definition, "VS Code wants the same one");
    assert.equal(task.name, "ROM");
    const { output } = await runTask(task);
    assert.match(
        output,
        /options: source\/rom\.asm --output rom\/rom\.bin\r\n/,
    );
    const incomplete = { definition: { type: "zedex" }, name: "x" };
    assert.equal(provider?.resolveTask(incomplete), undefined);
});

test("failures are explained", async () => {
    world.openFile = join(directory, "source", "bad.asm");
    const failed = await runTask(await pressBuild());
    assert.equal(failed.status, 1);
    const problems = failed.output.split("\r\n").flatMap(findProblems);
    assert.equal(problems.length, 1);
    assert.equal(problems[0]?.["file"], "source/bad.asm");

    world.settings.set("zedex.toolsDirectory", "nowhere");
    const missing = await runTask(await pressBuild());
    assert.equal(missing.status, 127);
    assert.match(missing.output, /zasm was not found in nowhere/);
});

test("messages are found once, and nothing else is", () => {
    assert.deepEqual(findProblems("a b/demo.asm:12: error Z0203: too: far"), [
        {
            file: "a b/demo.asm",
            line: "12",
            column: undefined,
            severity: "error",
            code: "Z0203",
            message: "too: far",
        },
    ]);
    // With a column, as ZC could have it.
    const [problem] = findProblems("demo.zc:12:5: warning C1001: text");
    assert.equal(problem?.["column"], "5");
    assert.equal(problem["severity"], "warning");
    const [file, ...others] = findProblems("demo.asm: error Z0901: no file");
    assert.deepEqual(file, {
        file: "demo.asm",
        severity: "error",
        code: "Z0901",
        message: "no file",
    });
    assert.deepEqual(others, []);
    for (const line of [
        "zasm: error Z0902: cannot write x.tap: no space",
        "1012 bytes, 0x8000 to 0x83F3",
        "> target/release/zasm demo.asm --tap build/demo.tap",
    ]) {
        assert.deepEqual(findProblems(line), [], line);
    }
});

const realCompiler = fileURLToPath(
    new URL("target/release/zcc", PROJECT_DIRECTORY),
);

test(
    "the real zcc reports errors in a form that is found",
    { skip: !existsSync(realCompiler) },
    async () => {
        world.settings.set("zedex.toolsDirectory", join(realCompiler, ".."));
        world.settings.set("zedex.compiler.arguments", ["-D", "WRONG"]);
        world.settings.set("zedex.build.results", [
            "tape",
            "debugFile",
            "header",
            "assembly",
        ]);
        world.openFile = join(directory, "source", "real.zc");
        writeFileSync(
            world.openFile,
            "section RAM { start = 0x8000; size = 100; default; }\n" +
                "void main() {\n#ifdef WRONG\n    x = 1;\n#endif\n}\n",
        );
        const failed = await runTask(await pressBuild());
        assert.equal(failed.status, 1);
        const [problem] = failed.output.split("\r\n").flatMap(findProblems);
        assert.equal(problem?.["file"], "source/real.zc");
        assert.equal(problem["line"], "4");
        assert.equal(problem["column"], "5");

        world.settings.delete("zedex.compiler.arguments");
        const { output, status } = await runTask(await pressBuild());
        assert.equal(status, 0, output);
        for (const ending of ["tap", "dbg", "zc.asm"]) {
            assert.ok(existsSync(join(directory, "build", `real.${ending}`)));
        }
    },
);

const realTool = fileURLToPath(
    new URL("target/release/zasm", PROJECT_DIRECTORY),
);

test(
    "the real zasm reports errors in a form that is found",
    { skip: !existsSync(realTool) },
    async () => {
        world.settings.set("zedex.toolsDirectory", join(realTool, ".."));
        world.openFile = join(directory, "source", "real.asm");
        writeFileSync(
            world.openFile,
            'include "part.inc"\norg 0x8000\nmain:\n    LD A,300\n',
        );
        const part = join(directory, "source", "part.inc");
        writeFileSync(part, "const X = 1\nconst X = 2\n");
        const failed = await runTask(await pressBuild());
        assert.equal(failed.status, 1);
        assert.deepEqual(
            failed.output
                .split("\r\n")
                .flatMap(findProblems)
                .map((problem) => [problem["file"], problem["line"]]),
            [
                ["source/part.inc", "2"],
                ["source/real.asm", "4"],
            ],
        );
        writeFileSync(part, "const X = 1\n");
        writeFileSync(world.openFile, "org 0x8000\nmain:\n    RET\n");
        assert.equal((await runTask(await pressBuild())).status, 0);
        assert.ok(existsSync(join(directory, "build", "real.tap")));
        assert.ok(existsSync(join(directory, "build", "real.dbg")));
    },
);
