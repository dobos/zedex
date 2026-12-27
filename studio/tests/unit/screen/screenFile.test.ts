// Checks how screens are found in files.

import assert from "node:assert/strict";
import { test } from "node:test";

import { SCREEN_SIZE } from "../../../src/screen/screen.ts";
import { findScreens } from "../../../src/screen/screenFile.ts";
import { buildBlock, buildHeader } from "../../support/tapes.ts";

test("a plain screen is found", () => {
    const bytes = new Uint8Array(SCREEN_SIZE);
    const file = findScreens(bytes);
    assert.equal(file.problem, undefined);
    assert.equal(file.screens.length, 1);
    assert.equal(file.screens[0]?.start, 0);
});

test("screens on tapes are found, with and without a header", () => {
    const first = new Uint8Array(SCREEN_SIZE).fill(1);
    const second = new Uint8Array(SCREEN_SIZE).fill(2);
    const tape = Uint8Array.from([
        ...buildHeader("program", 0, 3),
        ...buildBlock(0xff, [1, 2, 3]),
        ...buildHeader("title", 3, SCREEN_SIZE),
        ...buildBlock(0xff, first),
        ...buildBlock(0xff, second),
    ]);
    const { screens, problem } = findScreens(tape);
    assert.equal(problem, undefined);
    assert.deepEqual(
        screens.map((screen) => screen.name),
        ["title (block 4)", "block 5"],
    );
    for (const [index, screen] of screens.entries()) {
        assert.equal(screen.warning, undefined);
        assert.equal(screen.bytes[0], index + 1);
        // The place leads to the same bytes in the file.
        const { start } = screen;
        const stored = tape.slice(start, start + SCREEN_SIZE);
        assert.deepEqual(stored, screen.bytes);
    }
});

test("damaged and other files are explained", () => {
    const tape = Uint8Array.from([
        ...buildHeader("title", 3, SCREEN_SIZE),
        ...buildBlock(0xff, new Uint8Array(SCREEN_SIZE)),
    ]);
    const damaged = tape.slice();
    damaged[100] = 1;
    assert.match(findScreens(damaged).screens[0]?.warning ?? "", /checksum/);

    const longer = findScreens(Uint8Array.from([...tape, 5, 0, 1]));
    assert.equal(longer.screens.length, 1);
    assert.match(longer.problem ?? "", /cut off/);

    const cases: [Uint8Array, RegExp][] = [
        [new Uint8Array(0), /neither .* 0 bytes/],
        [new TextEncoder().encode("some text"), /neither/],
        [new TextEncoder().encode("ZXTape!\u001a"), /TZX/],
        [Uint8Array.from(buildBlock(0xff, [1])), /no screen on this tape/],
    ];
    for (const [bytes, reason] of cases) {
        const file = findScreens(bytes);
        assert.equal(file.screens.length, 0);
        assert.match(file.problem ?? "", reason);
    }
});
