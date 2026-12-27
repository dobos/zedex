// Checks how the bytes of a screen become a picture.

import assert from "node:assert/strict";
import { test } from "node:test";

import {
    decodeScreen,
    getAttributeOffset,
    getPixelOffset,
    hasFlashing,
    SCREEN_SIZE,
} from "../../../src/screen/screen.ts";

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
