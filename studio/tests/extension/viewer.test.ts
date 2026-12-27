// Checks the command for the version, and the viewer for screens.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import type { ShowMessage } from "../../src/screen/messages.ts";
import { SCREEN_SIZE } from "../../src/screen/screen.ts";
import {
    FakeEmitter,
    FakeUri,
    startExtension,
    world,
} from "../support/editor.ts";
import { EXTENSION_DIRECTORY } from "../support/tokenizer.ts";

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
    world.settings.set("zedex.screen.scale", 5);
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
