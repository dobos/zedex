// Checks what goes into the finished extension, and that it starts.

import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { runInNewContext } from "node:vm";
import { listFiles, PackageManager } from "@vscode/vsce";
import { build } from "esbuild";

import { EXTENSION_DIRECTORY } from "./tokenizer.ts";

/** Files that the extension consists of; nothing else may be in it. */
const ALLOWED_FILES =
    /^(package\.json|README\.md|CHANGELOG\.md|LICENSE|icon\.png|(languages|syntaxes|snippets)\/[\w.]+\.json|build\/extension\.cjs)$/;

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

test("the command shows the version and the place", async () => {
    const result = await build({
        entryPoints: [
            fileURLToPath(new URL("src/extension.ts", EXTENSION_DIRECTORY)),
        ],
        bundle: true,
        platform: "node",
        format: "cjs",
        external: ["vscode"],
        write: false,
    });
    const messages: string[] = [];
    const commands = new Map<string, () => void>();
    const editor = {
        commands: {
            registerCommand: (name: string, action: () => void) => {
                commands.set(name, action);
            },
        },
        env: { remoteName: "ssh-remote" },
        window: {
            showInformationMessage: (message: string) => {
                messages.push(message);
                return Promise.resolve();
            },
        },
    };
    const require = createRequire(import.meta.url);
    const module: { exports: { activate?: (context: unknown) => void } } = {
        exports: {},
    };
    runInNewContext(result.outputFiles[0]?.text ?? "", {
        module,
        exports: module.exports,
        require: (name: string): unknown =>
            name === "vscode" ? editor : require(name),
    });
    module.exports.activate?.({
        subscriptions: [],
        extension: { packageJSON: { version: "1.2.3" } },
    });
    commands.get("zedex.showVersion")?.();
    assert.deepEqual(messages, ["Zedex Studio 1.2.3, running on: ssh-remote"]);
});
