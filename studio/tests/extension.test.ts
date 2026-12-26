// Runs the whole extension with a small replacement for VS Code.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { runInThisContext } from "node:vm";
import { build } from "esbuild";

import type { ShowMessage } from "../src/screen/messages.ts";
import { SCREEN_SIZE } from "../src/screen/screen.ts";
import { EXTENSION_DIRECTORY } from "./tokenizer.ts";

/** A replacement for the addresses of files in VS Code. */
class FakeUri {
    readonly path: string;
    constructor(path: string) {
        this.path = path;
    }
    static readonly joinPath = (base: FakeUri, ...parts: string[]): FakeUri => {
        const url = new URL(parts.join("/"), `file://${base.path}/`);
        return new FakeUri(url.pathname.replace(/\/$/, ""));
    };
    readonly toString = (): string => `file://${this.path}`;
}

/** A replacement for the events of VS Code. */
class FakeEmitter<T> {
    readonly listeners = new Set<(value: T) => void>();
    readonly event = (
        listener: (value: T) => void,
    ): { dispose: () => void } => {
        this.listeners.add(listener);
        return { dispose: () => this.listeners.delete(listener) };
    };
    readonly fire = (value: T): void => {
        for (const listener of this.listeners) {
            listener(value);
        }
    };
    readonly dispose = (): void => {
        this.listeners.clear();
    };
}

/** The functions of the viewer that VS Code calls. */
interface Viewer {
    openCustomDocument: (uri: FakeUri) => Promise<{ dispose: () => void }>;
    resolveCustomEditor: (document: object, panel: object) => Promise<void>;
}

const EXTENSION_PATH = fileURLToPath(EXTENSION_DIRECTORY).replace(/\/$/, "");

/** What the replacement knows and what the extension did with it. */
const world = {
    files: new Map<string, Uint8Array>(),
    commands: new Map<string, () => void>(),
    viewers: new Map<string, Viewer>(),
    messages: [] as string[],
    changes: new FakeEmitter<FakeUri>(),
};

const replacement = {
    Uri: FakeUri,
    EventEmitter: FakeEmitter,
    RelativePattern: Object,
    env: { remoteName: "ssh-remote" },
    commands: {
        registerCommand: (name: string, action: () => void) => {
            world.commands.set(name, action);
        },
    },
    window: {
        showInformationMessage: (message: string) => {
            world.messages.push(message);
        },
        registerCustomEditorProvider: (type: string, viewer: Viewer) => {
            world.viewers.set(type, viewer);
        },
    },
    workspace: {
        createFileSystemWatcher: () => ({
            onDidChange: world.changes.event,
            onDidCreate: () => undefined,
            dispose: () => undefined,
        }),
        getConfiguration: () => ({ get: () => 5 }),
        fs: {
            readFile: (uri: FakeUri) => {
                const bytes = uri.path.startsWith(EXTENSION_PATH)
                    ? readFileSync(uri.path)
                    : world.files.get(uri.path);
                return bytes
                    ? Promise.resolve(bytes)
                    : Promise.reject(new Error("no such file"));
            },
        },
    },
};

/** Build the extension and start it with the replacement. */
async function startExtension(): Promise<void> {
    const result = await build({
        entryPoints: [`${EXTENSION_PATH}/src/extension.ts`],
        bundle: true,
        platform: "node",
        format: "cjs",
        external: ["vscode"],
        write: false,
    });
    const require = createRequire(import.meta.url);
    const module: { exports: { activate?: (context: unknown) => void } } = {
        exports: {},
    };
    const code = result.outputFiles[0]?.text ?? "";
    const run = runInThisContext(
        `(function (module, exports, require) {${code}\n})`,
    ) as (...values: unknown[]) => void;
    run(module, module.exports, (name: string): unknown =>
        name === "vscode" ? replacement : (require(name) as unknown),
    );
    module.exports.activate?.({
        subscriptions: [],
        extensionUri: new FakeUri(EXTENSION_PATH),
        extension: { packageJSON: { version: "1.2.3" } },
    });
}

await startExtension();

test("the command shows the version and the place", () => {
    world.commands.get("zedex.showVersion")?.();
    assert.deepEqual(world.messages, [
        "Zedex Studio 1.2.3, running on: ssh-remote",
    ]);
});

test("every viewer of the manifest exists", () => {
    const path = new URL("package.json", EXTENSION_DIRECTORY);
    const manifest = JSON.parse(readFileSync(path, "utf8")) as {
        contributes: { customEditors: { viewType: string }[] };
    };
    assert.deepEqual(
        manifest.contributes.customEditors.map((entry) => entry.viewType),
        [...world.viewers.keys()],
    );
});

test("the viewer sends the screen, also after changes", async () => {
    const viewer = world.viewers.get("zedex.screen");
    assert.ok(viewer);
    const uri = new FakeUri("/work/title[1].scr");
    // Files arrive in the array type of Node.js.
    world.files.set(uri.path, Buffer.alloc(SCREEN_SIZE));

    const requests = new FakeEmitter<unknown>();
    const closing = new FakeEmitter<undefined>();
    const sent: ShowMessage[] = [];
    const webview = {
        html: "",
        cspSource: "https://pages",
        asWebviewUri: (path: FakeUri) => `https://pages${path.path}`,
        onDidReceiveMessage: requests.event,
        postMessage: (message: ShowMessage) => sent.push(message),
    };
    const document = await viewer.openCustomDocument(uri);
    await viewer.resolveCustomEditor(document, {
        webview,
        onDidDispose: closing.event,
    });
    assert.doesNotMatch(webview.html, /\{\{|undefined/);
    assert.match(webview.html, /src="https:\/\/pages[^"]*\/build\/screen\.js"/);
    const nonces = [...webview.html.matchAll(/nonce[-=]"?(\w+)/g)];
    assert.equal(nonces.length, 2);
    assert.equal(nonces[0]?.[1], nonces[1]?.[1]);

    requests.fire({ type: "ready" });
    assert.equal(sent.length, 1);
    assert.equal(sent[0]?.scale, 5);
    assert.equal(sent[0].file.screens.length, 1);
    const type = sent[0].file.screens[0]?.bytes.constructor;
    assert.equal(type, Uint8Array, "only this type reaches the page");

    const waitForReading = (): Promise<void> =>
        new Promise((resolve) => setTimeout(resolve, 10));
    world.changes.fire(new FakeUri("/work/other.scr"));
    await waitForReading();
    assert.equal(sent.length, 1, "another file has changed");
    world.files.set(uri.path, new Uint8Array(3));
    world.changes.fire(uri);
    await waitForReading();
    assert.match(sent[1]?.file.problem ?? "", /3 bytes/);
    world.files.delete(uri.path);
    world.changes.fire(uri);
    await waitForReading();
    assert.match(sent[2]?.file.problem ?? "", /no such file/);

    closing.fire(undefined);
    world.changes.fire(uri);
    await waitForReading();
    assert.equal(sent.length, 3, "the tab is closed");
    document.dispose();
});
