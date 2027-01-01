// Checks how the emulator is started for debugging.

import assert from "node:assert/strict";
import { test } from "node:test";

import {
    findDebuggerPort,
    listEmulatorOptions,
} from "../../../src/debugging/launch.ts";

test("the emulator gets its options", () => {
    const settings = {
        roms: ["/a.rom", "/b.rom"],
        displayPort: 5,
        hasContention: true,
        arguments: ["--x"],
    };
    assert.equal(
        listEmulatorOptions(settings).join(" "),
        "--rom /a.rom /b.rom --debug wait --debug-port 0 " +
            "--display web --display-port 5 --x",
    );
    const fast = listEmulatorOptions({ ...settings, hasContention: false });
    assert.ok(fast.join(" ").endsWith("--contention off --x"));
    const plugged = listEmulatorOptions({ ...settings, interface1: "/i.rom" });
    assert.ok(plugged.join(" ").includes("/b.rom --interface1 /i.rom --debug"));
    const cartridge = { ...settings, roms: [], cartridge: "/c.rom" };
    assert.equal(
        listEmulatorOptions(cartridge).slice(0, 3).join(" "),
        "--cartridge /c.rom --debug",
    );
    const hidden = listEmulatorOptions({ ...settings, displayPort: undefined });
    assert.ok(!hidden.includes("--display"));
});

test("the port is found when its line is complete", () => {
    const text = "display at http://localhost:8048/\n";
    const line = "debugger listens on 127.0.0.1:41234";
    assert.equal(findDebuggerPort(text), undefined);
    assert.equal(findDebuggerPort(text + line), undefined);
    assert.equal(findDebuggerPort(`${text}${line}\n`), 41234);
});
