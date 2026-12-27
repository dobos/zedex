// Checks the sizes in which a screen is shown.

import assert from "node:assert/strict";
import { test } from "node:test";

import {
    changeScale,
    computeDotScale,
    getUsableScale,
} from "../../../../src/screen/page/zoom.ts";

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
