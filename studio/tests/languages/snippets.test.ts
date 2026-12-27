// Checks that the snippets are correct assembly.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import { EXTENSION_DIRECTORY, readTokens } from "../support/tokenizer.ts";

/** A snippet is a text with gaps to fill in. */
interface Snippet {
    prefix: string;
    body: string[];
}

/**
 * Fill the gaps of a snippet with the values they suggest.
 *
 * @param snippet - The snippet.
 * @returns The lines, as they are when nothing else is typed.
 */
function fillGaps(snippet: Snippet): string {
    return snippet.body
        .join("\n")
        .replace(/\$\{\d+\|([^,]+)[^}]*\}/g, "$1")
        .replace(/\$\{\d+:([^}]*)\}/g, "$1")
        .replace(/\$\d/g, "");
}

test("snippets are statements and close their blocks", async () => {
    const path = new URL("snippets/assembly.json", EXTENSION_DIRECTORY);
    const snippets = Object.values(
        JSON.parse(readFileSync(path, "utf8")) as Record<string, Snippet>,
    );
    for (const snippet of snippets) {
        const text = fillGaps(snippet);
        assert.doesNotMatch(text, /[${}|]/, text);
        const lines = await readTokens("zedex-asm", text);
        assert.equal(lines[0]?.[0]?.scope, "keyword.control", text);
        const block = lines[0][0].text;
        if (block !== "section") {
            const last = lines.at(-1)?.map((token) => token.text);
            assert.deepEqual(last, ["end", block]);
        }
    }
});
