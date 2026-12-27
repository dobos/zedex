// Runs the page of the screen viewer without VS Code.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test, type TestContext } from "node:test";
import { fileURLToPath } from "node:url";
import { build } from "esbuild";
import { JSDOM } from "jsdom";

import type { ShowMessage } from "../../src/screen/messages.ts";
import { SCREEN_SIZE } from "../../src/screen/screen.ts";
import { findScreens } from "../../src/screen/screenFile.ts";
import { buildBlock } from "../support/tapes.ts";
import { EXTENSION_DIRECTORY } from "../support/tokenizer.ts";

/** An open page, with what a test needs of it. */
interface Page {
    window: JSDOM["window"];
    /** Red, green and blue of the first pixel, each time it was drawn. */
    drawings: string[];
    sentMessages: unknown[];
    getState: () => unknown;
    show: (bytes: Uint8Array) => void;
    find: (id: string) => HTMLElement;
}

/**
 * Open the page as VS Code does.
 *
 * jsdom has no layout and cannot draw. So the picture has a fixed place, and
 * what is drawn is only written down.
 *
 * @param context - The test, which closes the page at its end.
 * @param state - What VS Code has kept from an earlier view.
 * @returns The page.
 */
async function openPage(context: TestContext, state?: unknown): Promise<Page> {
    const locate = (path: string): string =>
        fileURLToPath(new URL(path, EXTENSION_DIRECTORY));
    const result = await build({
        entryPoints: [locate("src/screen/page/main.ts")],
        bundle: true,
        format: "iife",
        write: false,
    });
    const page = readFileSync(locate("pages/screen.html"), "utf8");
    const { window } = new JSDOM(page.replace(/<script.*<\/script>/, ""), {
        runScripts: "outside-only",
        pretendToBeVisual: true,
    });
    context.after(() => {
        window.close();
    });
    const drawings: string[] = [];
    const sentMessages: unknown[] = [];
    let keptState = state;
    Object.assign(window, {
        acquireVsCodeApi: () => ({
            postMessage: (message: unknown) =>
                sentMessages.push(structuredClone(message)),
            getState: () => keptState,
            setState: (value: unknown) => {
                keptState = structuredClone(value);
            },
        }),
        ImageData: class {
            readonly data: Uint8ClampedArray;
            constructor(data: Uint8ClampedArray) {
                this.data = data;
            }
        },
    });
    const prototype = window.HTMLCanvasElement.prototype;
    Object.assign(prototype, {
        getContext: () => ({
            putImageData: (image: { data: Uint8ClampedArray }) =>
                drawings.push(image.data.slice(0, 3).join()),
        }),
        getBoundingClientRect: () => ({
            left: 100,
            top: 50,
            width: 512,
            height: 384,
        }),
    });
    window.eval(result.outputFiles[0]?.text ?? "");
    return {
        window,
        drawings,
        sentMessages,
        getState: () => keptState,
        show: (bytes) => {
            const data: ShowMessage = {
                type: "show",
                file: findScreens(bytes),
                scale: 3,
            };
            window.dispatchEvent(new window.MessageEvent("message", { data }));
        },
        find: (id) => {
            const element = window.document.getElementById(id);
            assert.ok(element, id);
            return element;
        },
    };
}

/**
 * Make a screen with one colour.
 *
 * @param attribute - Attribute of all characters.
 * @returns The screen.
 */
function buildScreen(attribute: number): Uint8Array {
    return new Uint8Array(SCREEN_SIZE).fill(attribute, 6144);
}

test("the page asks for the screen and shows it", async (context) => {
    const page = await openPage(context);
    assert.deepEqual(page.sentMessages, [{ type: "ready" }]);
    page.show(buildScreen(0b0001_0000));
    assert.deepEqual(page.drawings, ["215,0,0"]);
    assert.equal(page.find("picture").hidden, false);
    assert.equal(page.find("problem").hidden, true);
    assert.equal(page.find("screens").hidden, true);
    assert.equal(page.find("scale").textContent, "3x");
    assert.equal(page.find("picture").style.width, "768px");
    // The file has changed.
    page.show(buildScreen(0b0010_0000));
    assert.equal(page.drawings.at(-1), "0,215,0");
    page.show(new Uint8Array(5));
    assert.equal(page.find("picture").hidden, true);
    assert.match(page.find("problem").textContent, /neither/);
});

test("buttons, keys and the wheel change the view", async (context) => {
    const page = await openPage(context);
    page.show(buildScreen(0));
    const { window } = page;
    const press = (key: string, ctrlKey = false): void => {
        const event = new window.KeyboardEvent("keydown", { key, ctrlKey });
        window.dispatchEvent(event);
    };
    page.find("larger").click();
    assert.equal(page.find("scale").textContent, "4x");
    press("-");
    press("-");
    assert.equal(page.find("scale").textContent, "2x");
    press("+", true);
    assert.equal(page.find("scale").textContent, "2x", "keys of VS Code");
    for (const ctrlKey of [false, true]) {
        const event = new window.WheelEvent("wheel", {
            deltaY: -1,
            ctrlKey,
            cancelable: true,
        });
        page.find("viewport").dispatchEvent(event);
        assert.equal(event.defaultPrevented, ctrlKey);
    }
    assert.equal(page.find("scale").textContent, "3x");
    press("g");
    assert.equal(page.find("grid").getAttribute("aria-pressed"), "true");
    assert.ok(page.find("picture").classList.contains("has-grid"));
    assert.deepEqual(page.getState(), {
        index: 0,
        hasGrid: true,
        isFlashing: true,
        scale: 3,
    });
});

test("the choices of an earlier view are kept", async (context) => {
    const page = await openPage(context, {
        index: 1,
        hasGrid: true,
        isFlashing: false,
        scale: 6,
    });
    page.show(
        Uint8Array.from([
            ...buildBlock(0xff, buildScreen(0)),
            ...buildBlock(0xff, buildScreen(0b1000_1000)),
        ]),
    );
    assert.equal(page.find("scale").textContent, "6x");
    assert.deepEqual(page.drawings, ["0,0,215"]);
    const list = page.find("screens") as HTMLSelectElement;
    assert.equal(list.hidden, false);
    assert.equal(list.selectedIndex, 1);
    list.selectedIndex = 0;
    list.dispatchEvent(new page.window.Event("change"));
    assert.equal(page.drawings.at(-1), "0,0,0");
});

test("flashing characters swap until this is off", async (context) => {
    const page = await openPage(context);
    // INK red, PAPER blue.
    page.show(buildScreen(0b1000_1010));
    const waitForSwaps = (): Promise<void> =>
        new Promise((resolve) => setTimeout(resolve, 800));
    await waitForSwaps();
    assert.deepEqual(page.drawings.slice(0, 3), [
        "0,0,215",
        "215,0,0",
        "0,0,215",
    ]);
    page.find("flash").click();
    assert.equal(page.drawings.at(-1), "0,0,215");
    const count = page.drawings.length;
    await waitForSwaps();
    assert.equal(page.drawings.length, count);
});

test("the pixel under the mouse is described", async (context) => {
    const page = await openPage(context);
    page.show(buildScreen(7));
    const move = (clientX: number, clientY: number): string[] => {
        const event = new page.window.MouseEvent("mousemove", {
            clientX,
            clientY,
        });
        page.find("viewport").dispatchEvent(event);
        return [...page.find("details").children].map(
            (part) => part.textContent,
        );
    };
    // The picture starts at 100, 50 and is twice as large as the screen.
    assert.deepEqual(move(100, 50).slice(0, 2), [
        "x 0, y 0",
        "row 0, column 0",
    ]);
    assert.equal(move(611, 433)[0], "x 255, y 191");
    assert.deepEqual(move(99, 50), []);
    assert.deepEqual(move(612, 50), []);
});
