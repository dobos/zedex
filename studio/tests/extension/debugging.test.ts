// Checks how a debugging session is prepared and started.

import assert from "node:assert/strict";
import {
    existsSync,
    mkdirSync,
    mkdtempSync,
    rmSync,
    writeFileSync,
} from "node:fs";
import { connect, type Socket } from "node:net";
import { dirname, join } from "node:path";
import { after, beforeEach, test } from "node:test";
import { fileURLToPath } from "node:url";

import { type FakeUri, startExtension, world } from "../support/editor.ts";
import {
    EXTENSION_DIRECTORY,
    PROJECT_DIRECTORY,
} from "../support/tokenizer.ts";

const locate = (path: string, base: URL): string =>
    fileURLToPath(new URL(path, base));
const buildDirectory = locate("build/", EXTENSION_DIRECTORY);
const toolsDirectory = locate("target/release", PROJECT_DIRECTORY);
const rom = locate("third_party/spectrum-roms/48.rom", PROJECT_DIRECTORY);
const interface1 = join(dirname(rom), "if1-2.rom");
const roms128 = ["128-0.rom", "128-1.rom"].map((name) =>
    join(dirname(rom), name),
);
const romsPlus3 = ["0", "1", "2", "3"].map((number) =>
    join(dirname(rom), `plus3-${number}.rom`),
);
const hasEmulator =
    ["spectrum48", "spectrum16", "spectrum128", "spectrum_plus3"].every(
        (name) => existsSync(join(toolsDirectory, name)),
    ) &&
    [rom, interface1, ...roms128, ...romsPlus3].every((path) =>
        existsSync(path),
    );

mkdirSync(buildDirectory, { recursive: true });
const directory = mkdtempSync(join(buildDirectory, "test-"));
after(() => {
    rmSync(directory, { recursive: true });
});
const source = join(directory, "demo.asm");
writeFileSync(source, "org 0x8000\nmain:\n    LD A,1\n    INC A\n    RET\n");
writeFileSync(
    join(directory, "game.zc"),
    "section RAM { start = 0x8000; size = 100; default; }\n" +
        "void main() {\n    u8 count = 1;\n    count++;\n}\n",
);

await startExtension();
const provider = world.configurationProviders.get("zedex");
const factory = world.adapterFactories.get("zedex");

beforeEach(() => {
    world.projectDirectory = directory;
    world.openFile = source;
    world.errors.length = 0;
    world.panels.length = 0;
    world.isRunningTasks = true;
    world.settings.clear();
    world.settings.set("zedex.toolsDirectory", toolsDirectory);
    world.settings.set("zedex.rom", rom);
});

/**
 * Complete a configuration as VS Code does.
 *
 * @param configuration - What is in `launch.json`.
 * @returns The complete one, or nothing if the start was given up.
 */
async function resolveConfiguration(
    configuration: object,
): Promise<Record<string, unknown> | undefined> {
    const first = provider?.resolveDebugConfiguration(undefined, configuration);
    return (
        first &&
        provider?.resolveDebugConfigurationWithSubstitutedVariables(
            undefined,
            first,
        )
    );
}

/**
 * Send a request to the debugger.
 *
 * @param socket - The connection.
 * @param name - Name of the request.
 * @param body - Its arguments.
 */
function sendRequest(socket: Socket, name: string, body: object): void {
    const message = { seq: 1, type: "request", command: name, arguments: body };
    const text = JSON.stringify(message);
    const size = Buffer.byteLength(text);
    socket.write(`Content-Length: ${String(size)}\r\n\r\n${text}`);
}

/**
 * Wait until a tab has its page.
 *
 * @param index - Number of the tab.
 */
async function waitForPage(index: number): Promise<void> {
    for (let count = 0; !world.panels[index]?.webview.html; count += 1) {
        assert.ok(count < 100, "no page");
        await new Promise((resolve) => setTimeout(resolve, 10));
    }
}

test("the display has one tab until the user closes it", async () => {
    const open = world.commands.get("zedex.openDisplay");
    open?.();
    await waitForPage(0);
    const panel = world.panels[0];
    const page = panel?.webview.html ?? "";
    assert.doesNotMatch(page, /\{\{|undefined/);
    assert.match(page, /frame-src http:\/\/localhost:8048;/);
    assert.deepEqual(panel?.options, { viewColumn: -2, preserveFocus: true });
    open?.();
    await new Promise((resolve) => setTimeout(resolve, 20));
    assert.equal(world.panels.length, 1);
    assert.equal(panel.revealCount, 2);
    panel.dispose();
    open?.();
    await waitForPage(1);
    world.panels[1]?.dispose();
});

test("a program that needs a tape gets one", async () => {
    const sent: unknown[] = [];
    const session = {
        type: "zedex",
        configuration: { program: "/work/target/demo.tap" },
        customRequest: (_name: string, body: { expression: string }) => {
            sent.push(body.expression);
            return Promise.reject(new Error("it runs already"));
        },
    };
    const ask = async (request: object): Promise<void> => {
        world.sessionEvents.fire({
            session,
            event: "zedex.mediumWanted",
            body: {
                text: "load it",
                command: "tape play ",
                file: null,
                ending: "tap",
                isSaving: false,
                ...request,
            },
        });
        await new Promise((resolve) => setTimeout(resolve, 5));
    };
    const getPlace = (index: number): string | undefined =>
        (world.fileWindows[index]?.[1]["defaultUri"] as FakeUri | undefined)
            ?.path;
    // The window opens where the program is, then where the last file was.
    world.chosenFiles.push("/games/my game.tap");
    await ask({});
    assert.equal(world.errors[0], "it runs already");
    assert.equal(getPlace(0), "/work/target");
    // After closing the window, the user can choose again or go on.
    world.chosenFiles.push(undefined, undefined);
    world.pressedButtons.push("Choose File...", "Go On Without");
    await ask({});
    assert.equal(getPlace(1), "/games");
    // A file that the debugger knows is selected, but the user decides.
    world.chosenFiles.push("/games/new.tap");
    const command = "tape record --replace ";
    await ask({ command, file: "/games/x.tap", isSaving: true });
    assert.equal(getPlace(3), "/games/x.tap");
    // Closing the message does nothing.
    await ask({});
    assert.deepEqual(sent, [
        "tape play /games/my game.tap\nrun",
        "run",
        "tape record --replace /games/new.tap\nrun",
    ]);
    assert.deepEqual(
        world.fileWindows.map(([kind]) => kind),
        ["open", "open", "open", "save", "open"],
    );
});

test("a button switches between ZC and assembly", async () => {
    const press = world.commands.get("zedex.switchLevel");
    world.messages.length = 0;
    press?.();
    assert.match(world.messages[0] ?? "", /while a program is debugged/);
    const sent: unknown[] = [];
    world.activeSession = {
        type: "zedex",
        customRequest: (name: string, body: object) => {
            sent.push([name, body]);
            return Promise.reject(new Error("no assembly"));
        },
    };
    press?.();
    await new Promise((resolve) => setTimeout(resolve, 5));
    world.activeSession = undefined;
    const body = { expression: "level switch", context: "repl" };
    assert.deepEqual(sent, [["evaluate", body]]);
    assert.equal(world.errors[0], "no assembly");
});

test("the variable under the mouse is found", () => {
    const provider = world.expressionProviders.get("zedex-zc");
    const document = { lineAt: () => ({ text: "balls[2].x = 5;" }) };
    const find = (character: number): unknown => {
        const position = { line: 7, character };
        const found = provider?.provideEvaluatableExpression(
            document,
            position,
        );
        return found && [found.expression, ...found.range.places];
    };
    assert.deepEqual(find(9), ["balls[2].x", 7, 0, 7, 10]);
    assert.equal(find(13), undefined);
});

test("what starts and stops the machine is logged", () => {
    const factory = world.trackerFactories.get("zedex");
    const tracker = factory?.createDebugAdapterTracker({ name: "demo" });
    world.output.length = 0;
    tracker?.onWillReceiveMessage({ command: "threads" });
    tracker?.onWillReceiveMessage({ command: "continue" });
    tracker?.onWillReceiveMessage({
        command: "evaluate",
        arguments: { context: "repl", expression: "calls" },
    });
    tracker?.onDidSendMessage({ event: "stopped", body: { reason: "step" } });
    assert.deepEqual(
        world.output.map((line) => line.replace(/^\S+ /, "")),
        [
            "demo: VS Code: continue",
            "demo: command: calls",
            "demo: debugger: stopped step",
        ],
    );
});

test("what is missing is explained", async () => {
    world.settings.delete("zedex.rom");
    const launch = { type: "zedex", request: "launch", name: "x" };
    assert.equal(await resolveConfiguration(launch), undefined);
    assert.match(world.errors[0] ?? "", /zedex\.rom/);
    world.settings.set("zedex.rom", "48.rom");
    const other = await resolveConfiguration({ ...launch, rom: "my/new.rom" });
    assert.deepEqual(other?.["rom"], [join(directory, "my/new.rom")]);
    const several = { ...launch, rom: ["0.rom", "1.rom"] };
    assert.deepEqual((await resolveConfiguration(several))?.["rom"], [
        join(directory, "0.rom"),
        join(directory, "1.rom"),
    ]);
    assert.equal(await resolveConfiguration({ ...launch, rom: [] }), undefined);
    assert.match(world.errors.pop() ?? "", /needs a ROM/);
    // Without a program, only the ROM runs.
    const plugged = { ...launch, rom: [], cartridge: "c.rom" };
    assert.equal(
        (await resolveConfiguration(plugged))?.["cartridge"],
        join(directory, "c.rom"),
    );
    const complete = await resolveConfiguration(launch);
    assert.deepEqual(complete?.["rom"], [join(directory, "48.rom")]);
    const wrong = { ...launch, program: "demo.txt" };
    assert.equal(await resolveConfiguration(wrong), undefined);
    assert.match(world.errors[1] ?? "", /neither a main source file nor/);
    const tape = await resolveConfiguration({ ...launch, program: "a.tap" });
    assert.equal(tape?.["program"], join(directory, "a.tap"));
    assert.equal(world.startedTasks.length, 0);
});

test("attaching needs no emulator of its own", async () => {
    const attach = { type: "zedex", request: "attach", name: "x", port: 5 };
    const configuration = await resolveConfiguration(attach);
    assert.equal(configuration?.["stopOnEntry"], true);
    const address = await factory?.createDebugAdapterDescriptor({
        id: "1",
        configuration,
    });
    assert.deepEqual({ ...address }, { port: 5, host: "127.0.0.1" });
});

test(
    "a program with errors is not started",
    { skip: !hasEmulator },
    async () => {
        world.openFile = join(directory, "bad.asm");
        writeFileSync(world.openFile, "org 0x8000\nmain:\n    LD A,300\n");
        assert.equal(await resolveConfiguration({}), undefined);
    },
);

/** Programs, and the line at which each of them stops first. */
const PROGRAMS = [
    { name: "demo.asm", line: 3, hasVariables: false, launch: {} },
    { name: "game.zc", line: 3, hasVariables: true, launch: {} },
    {
        name: "demo.asm",
        line: 3,
        hasVariables: false,
        launch: { machine: "spectrum128", rom: roms128 },
    },
    {
        name: "demo.asm",
        line: 3,
        hasVariables: false,
        launch: { machine: "spectrum_plus3", rom: romsPlus3 },
    },
    {
        name: "demo.asm",
        line: 3,
        hasVariables: false,
        launch: { machine: "spectrum16", interface1 },
    },
];

for (const { name, line, hasVariables, launch } of PROGRAMS) {
    const machine = launch.machine ?? "spectrum48";
    test(
        `F5 builds ${name} and stops at its first line on the ${machine}`,
        { skip: !hasEmulator },
        async () => {
            const source = join(directory, name);
            world.openFile = source;
            // Without anything of its own, it starts without launch.json.
            const start = { type: "zedex", request: "launch", name };
            const configuration = await resolveConfiguration(
                launch.machine ? { ...start, program: source, ...launch } : {},
            );
            assert.equal(
                configuration?.["program"],
                join(directory, "build", name.replace(/\.\w+$/, ".tap")),
            );
            const session = {
                id: `${name} ${machine}`,
                configuration: { ...configuration, displayPort: 0 },
            };
            const address =
                await factory?.createDebugAdapterDescriptor(session);
            assert.ok(address);
            await waitForPage(0);
            assert.match(
                world.panels[0]?.webview.html ?? "",
                /<iframe[^>]* src="http:\/\/localhost:0\/"/,
            );

            const socket = connect(address.port, address.host);
            let received = "";
            socket.setEncoding("utf8");
            socket.on("data", (text: string) => {
                received += text;
            });
            const waitFor = async (pattern: RegExp): Promise<void> => {
                for (let count = 0; !pattern.test(received); count += 1) {
                    assert.ok(
                        count < 1000,
                        `${String(pattern)} in ${received}`,
                    );
                    await new Promise((resolve) => setTimeout(resolve, 20));
                }
            };
            const startTime = performance.now();
            sendRequest(socket, "initialize", {});
            sendRequest(socket, "launch", {
                program: configuration["program"],
                stopOnEntry: true,
            });
            await waitFor(/"event":"initialized"/);
            sendRequest(socket, "configurationDone", {});
            await waitFor(/"reason":"entry"/);
            console.log(
                `start: ${String(Math.round(performance.now() - startTime))} ms`,
            );
            sendRequest(socket, "stackTrace", { threadId: 1 });
            await waitFor(/"command":"stackTrace"/);
            assert.ok(received.includes(JSON.stringify(source)));
            assert.ok(received.includes(`"line":${String(line)},`));
            sendRequest(socket, "scopes", { frameId: 0 });
            await waitFor(/"command":"scopes"/);
            assert.equal(received.includes("Local variables"), hasVariables);
            const hasBanks = machine !== "spectrum48";
            assert.equal(received.includes("Visible memory"), hasBanks);

            const closed = new Promise((resolve) =>
                socket.on("close", resolve),
            );
            sendRequest(socket, "disconnect", {});
            await closed;
            world.endedSessions.fire(session);
            world.panels[0]?.dispose();
        },
    );
}
