// Checks what is told about a pixel.

import assert from "node:assert/strict";
import { test } from "node:test";

import { describePixel } from "../../../../src/screen/page/description.ts";
import { SCREEN_SIZE } from "../../../../src/screen/screen.ts";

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
