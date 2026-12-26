// Checks how screens are found in files and turned into pictures.

import assert from "node:assert/strict";
import { test } from "node:test";

import { describePixel } from "../src/screen/page/description.ts";
import {
    changeScale,
    computeDotScale,
    getUsableScale,
} from "../src/screen/page/zoom.ts";
import {
    decodeScreen,
    getAttributeOffset,
    getPixelOffset,
    hasFlashing,
    SCREEN_SIZE,
} from "../src/screen/screen.ts";
import { findScreens } from "../src/screen/screenFile.ts";
import { buildBlock, buildHeader } from "./tapes.ts";

test("bytes are where the Spectrum has them", () => {
    assert.equal(getPixelOffset(0, 0), 0);
    assert.equal(getPixelOffset(8, 1), 0x0101);
    assert.equal(getPixelOffset(0, 8), 0x0020);
    assert.equal(getPixelOffset(0, 64), 0x0800);
    assert.equal(getPixelOffset(255, 191), 0x17ff);
    assert.equal(getAttributeOffset(0, 0), 0x1800);
    assert.equal(getAttributeOffset(255, 191), SCREEN_SIZE - 1);
    // Every byte belongs to 8 pixels.
    const offsets = new Set<number>();
    for (let y = 0; y < 192; y += 1) {
        for (let x = 0; x < 256; x += 8) {
            offsets.add(getPixelOffset(x, y));
        }
    }
    assert.equal(offsets.size, 6144);
});

test("pixels get their colours", () => {
    const bytes = new Uint8Array(SCREEN_SIZE);
    bytes[0] = 0b1000_0000;
    // FLASH, BRIGHT, PAPER red, INK green.
    bytes[0x1800] = 0b1101_0100;
    bytes[0x1801] = 0b0000_1000;
    const picture = decodeScreen(bytes, false);
    assert.deepEqual([...picture.slice(0, 4)], [0, 255, 0, 255]);
    assert.deepEqual([...picture.slice(4, 8)], [255, 0, 0, 255]);
    assert.deepEqual([...picture.slice(32, 36)], [0, 0, 0xd7, 255]);
    const inverted = decodeScreen(bytes, true);
    assert.deepEqual([...inverted.slice(0, 4)], [255, 0, 0, 255]);
    assert.deepEqual([...inverted.slice(4, 8)], [0, 255, 0, 255]);
    assert.deepEqual(
        [...inverted.slice(32, 36)],
        [0, 0, 0xd7, 255],
        "does not flash",
    );
    assert.equal(hasFlashing(bytes), true);
    assert.equal(hasFlashing(new Uint8Array(SCREEN_SIZE)), false);
});

test("the pixel under the mouse is described", () => {
    const bytes = new Uint8Array(SCREEN_SIZE);
    bytes[0x0121] = 0x0f;
    bytes[0x1821] = 0b1101_0100;
    assert.deepEqual(describePixel(bytes, 12, 9), [
        "x 12, y 9",
        "row 1, column 1",
        "pixels 0x4121 = 0x0F",
        "attribute 0x5821 = 0xD4",
        "INK 4 green",
        "PAPER 2 red",
        "BRIGHT",
        "FLASH",
    ]);
});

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

test("zooming goes from the smallest to the largest size and back", () => {
    const sizes = [1];
    while ((sizes.at(-1) ?? 32) < 32) {
        sizes.push(changeScale(sizes.at(-1) ?? 32, 1));
    }
    assert.deepEqual(
        sizes,
        [1, 2, 3, 4, 5, 6, 7, 8, 10, 12, 14, 16, 20, 24, 28, 32],
    );
    for (const [index, size] of sizes.entries()) {
        assert.equal(changeScale(size, -1), sizes[Math.max(0, index - 1)]);
    }
    assert.equal(changeScale(32, 1), 32);
    assert.equal(getUsableScale(2.9), 2);
    assert.equal(getUsableScale(0), 1);
    assert.equal(getUsableScale(Number.NaN), 1);
    // A pixel always has a whole number of dots.
    assert.equal(computeDotScale(3, 2), 3);
    assert.equal(computeDotScale(3, 1.5) * 1.5, 5);
    assert.equal(computeDotScale(1, 0.25) * 0.25, 1);
});
