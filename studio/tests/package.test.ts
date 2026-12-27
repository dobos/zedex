// Checks what goes into the finished extension.

import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { listFiles, PackageManager } from "@vscode/vsce";

import { EXTENSION_DIRECTORY } from "./support/tokenizer.ts";

/** Files that the extension consists of; nothing else may be in it. */
const ALLOWED_FILES =
    /^(package\.json|README\.md|CHANGELOG\.md|LICENSE|icon\.png|(languages|syntaxes|snippets)\/[\w.]+\.json|pages\/(screen\.(html|css)|display\.html)|build\/(extension\.cjs|screen\.js))$/;

const manifestText = readFileSync(
    new URL("package.json", EXTENSION_DIRECTORY),
    "utf8",
);

test("the package contains only our own files", async () => {
    const files = await listFiles({
        cwd: fileURLToPath(EXTENSION_DIRECTORY),
        packageManager: PackageManager.None,
    });
    assert.ok(files.includes("syntaxes/assembly.tmLanguage.json"));
    for (const file of files) {
        assert.match(file, ALLOWED_FILES);
    }
    // Everything that the manifest names must be there.
    const named = manifestText.matchAll(/"\.\/([^"]+\.json)"/g);
    for (const [, file = ""] of named) {
        assert.ok(existsSync(new URL(file, EXTENSION_DIRECTORY)), file);
        assert.ok(files.includes(file), file);
    }
});

test("the changelog knows the version", () => {
    const { version } = JSON.parse(manifestText) as { version: string };
    const path = new URL("CHANGELOG.md", EXTENSION_DIRECTORY);
    const [, newest] = /^## (\S+)/m.exec(readFileSync(path, "utf8")) ?? [];
    assert.equal(newest, version);
});
