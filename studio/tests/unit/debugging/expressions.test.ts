// Checks what is shown for a place in a ZC source.

import assert from "node:assert/strict";
import { test } from "node:test";

import { findExpression } from "../../../src/debugging/expressions.ts";

/**
 * Find the expression at a mark.
 *
 * @param marked - A line with `|` where the mouse is.
 * @returns The expression.
 */
function find(marked: string): string | undefined {
    const column = marked.indexOf("|");
    const line = marked.replace("|", "");
    const found = findExpression(line, column);
    assert.equal(found && line.slice(found.start, found.end), found?.text);
    return found?.text;
}

test("a variable comes with all that belongs in front of it", () => {
    for (const [line, expected] of [
        ["    co|unt++;", "count"],
        ["x = |count;", "count"],
        ["x = count|;", "count"],
        ["ba|lls[2].x = 5;", "balls"],
        ["balls[2].|x = 5;", "balls[2].x"],
        ["balls[in|dex].x = 5;", "index"],
        ["a = -grid[1][row[2]] . si|ze;", "grid[1][row[2]] . size"],
        ["ball->next->sp|eed--;", "ball->next->speed"],
        ["(*ball).sp|eed = 1;", "(*ball).speed"],
        ["*pl|ace = 1;", "place"],
    ] as const) {
        assert.equal(find(line), expected, line);
    }
});

test("nothing is shown for what is no variable", () => {
    for (const line of [
        "x = 3|2;",
        "x = 0x1|0;",
        "x = 5; // the co|unt",
        'print("the co|unt");',
        "/* the co|unt */",
        "make(5).si|ze",
        ")].si|ze",
        "    | ",
    ]) {
        assert.equal(find(line), undefined, line);
    }
    // Behind a text, there is code again.
    assert.equal(find('print("it\'s", co|unt); // x'), "count");
});
