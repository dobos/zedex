// The page that shows a screen. It runs in the window of VS Code.

import type { ReadyMessage, ShowMessage } from "../messages.ts";
import {
    CELL_SIZE,
    decodeScreen,
    hasFlashing,
    HEIGHT,
    WIDTH,
} from "../screen.ts";
import type { ScreenFile, StoredScreen } from "../screenFile.ts";
import { describePixel } from "./description.ts";
import { computeDotScale, changeScale, getUsableScale } from "./zoom.ts";

/** Time after which flashing characters swap: 16 frames of 1/50 second. */
const FLASH_TIME = 320;

/** What the user has chosen. VS Code keeps it while the tab is hidden. */
interface ViewState {
    /** Nothing until the user zooms; the setting counts then. */
    scale?: number;
    /** Which screen of the file, from 0. */
    index: number;
    hasGrid: boolean;
    isFlashing: boolean;
}

/** A place on the page. */
interface Point {
    clientX: number;
    clientY: number;
}

declare function acquireVsCodeApi(): {
    postMessage(message: ReadyMessage): void;
    getState(): ViewState | undefined;
    setState(state: ViewState): void;
};

const editor = acquireVsCodeApi();
const state: ViewState = editor.getState() ?? {
    index: 0,
    hasGrid: false,
    isFlashing: true,
};
let file: ScreenFile = { screens: [] };
let defaultScale = 1;
let isInverted = false;
/** Where the mouse was last, if it is on the picture. */
let pointer: Point | undefined;

const viewport = findElement("viewport", HTMLElement);
const picture = findElement("picture", HTMLElement);
const canvas = findElement("pixels", HTMLCanvasElement);
const list = findElement("screens", HTMLSelectElement);
const gridButton = findElement("grid", HTMLButtonElement);
const flashButton = findElement("flash", HTMLButtonElement);
const scaleText = findElement("scale", HTMLElement);
const problemText = findElement("problem", HTMLElement);
const detailText = findElement("details", HTMLElement);

/**
 * Find a part of the page.
 *
 * @param id - Its name in `screen.html`.
 * @param type - What it has to be.
 * @returns The part.
 */
function findElement<T extends HTMLElement>(id: string, type: new () => T): T {
    const element = document.getElementById(id);
    if (!(element instanceof type)) {
        throw new Error(`${id} is missing on the page`);
    }
    return element;
}

/**
 * Get the screen that the user has chosen.
 *
 * @returns The screen, or nothing if the file has none.
 */
function getScreen(): StoredScreen | undefined {
    return file.screens[state.index] ?? file.screens[0];
}

/**
 * Get the size of a pixel that the user has chosen.
 *
 * @returns The size.
 */
function getScale(): number {
    return state.scale ?? defaultScale;
}

/** Show the whole page again. */
function updatePage(): void {
    const screen = getScreen();
    picture.hidden = screen === undefined;
    list.hidden = file.screens.length < 2;
    list.replaceChildren(
        ...file.screens.map(({ name }) => {
            const option = document.createElement("option");
            option.textContent = name;
            return option;
        }),
    );
    list.selectedIndex = screen ? file.screens.indexOf(screen) : -1;
    const problems = [file.problem, screen?.warning];
    problemText.textContent = problems.filter(Boolean).join(" ");
    problemText.hidden = problemText.textContent === "";
    updateControls();
    drawPixels();
    updateDetails();
}

/** Show the size, the grid and the state of the buttons. */
function updateControls(): void {
    const size = computeDotScale(getScale(), window.devicePixelRatio);
    picture.style.width = `${String(WIDTH * size)}px`;
    picture.style.height = `${String(HEIGHT * size)}px`;
    picture.style.setProperty("--cell", `${String(CELL_SIZE * size)}px`);
    picture.classList.toggle("has-grid", state.hasGrid);
    scaleText.textContent = `${String(getScale())}x`;
    gridButton.setAttribute("aria-pressed", String(state.hasGrid));
    flashButton.setAttribute("aria-pressed", String(state.isFlashing));
}

/** Draw the pixels of the screen. */
function drawPixels(): void {
    const screen = getScreen();
    if (screen) {
        const pixels = decodeScreen(
            screen.bytes,
            isInverted && state.isFlashing,
        );
        const image = new ImageData(pixels, WIDTH, HEIGHT);
        canvas.getContext("2d")?.putImageData(image, 0, 0);
    }
}

/** Describe what is under the mouse. */
function updateDetails(): void {
    const screen = getScreen();
    const pixel = pointer && findPixel(pointer);
    const isInside =
        pixel !== undefined &&
        pixel.x >= 0 &&
        pixel.x < WIDTH &&
        pixel.y >= 0 &&
        pixel.y < HEIGHT;
    const parts =
        screen && isInside ? describePixel(screen.bytes, pixel.x, pixel.y) : [];
    detailText.replaceChildren(
        ...parts.map((part) => {
            const element = document.createElement("span");
            element.textContent = part;
            return element;
        }),
    );
}

/**
 * Find the pixel at a place on the page.
 *
 * @param point - The place.
 * @returns The pixel, which can be outside of the picture.
 */
function findPixel(point: Point): { x: number; y: number } {
    const area = canvas.getBoundingClientRect();
    return {
        x: Math.floor(((point.clientX - area.left) * WIDTH) / area.width),
        y: Math.floor(((point.clientY - area.top) * HEIGHT) / area.height),
    };
}

/**
 * Change the size and keep one place of the picture where it is.
 *
 * @param scale - Wanted size of a pixel.
 * @param anchor - The place; the middle of the view if there is none.
 */
function applyScale(scale: number, anchor?: Point): void {
    const view = viewport.getBoundingClientRect();
    const point = anchor ?? {
        clientX: view.left + view.width / 2,
        clientY: view.top + view.height / 2,
    };
    const before = canvas.getBoundingClientRect();
    state.scale = getUsableScale(scale);
    editor.setState(state);
    updateControls();
    const after = canvas.getBoundingClientRect();
    const ratio = after.width / before.width;
    viewport.scrollLeft +=
        after.left + (point.clientX - before.left) * ratio - point.clientX;
    viewport.scrollTop +=
        after.top + (point.clientY - before.top) * ratio - point.clientY;
    updateDetails();
}

/** Choose the largest size at which the whole picture is visible. */
function applyFittingScale(): void {
    const style = getComputedStyle(viewport);
    const margin = 2 * (Number.parseFloat(style.paddingLeft) || 0);
    applyScale(
        Math.min(
            (viewport.offsetWidth - margin) / WIDTH,
            (viewport.offsetHeight - margin) / HEIGHT,
        ),
    );
}

/** Switch the grid on or off. */
function switchGrid(): void {
    state.hasGrid = !state.hasGrid;
    editor.setState(state);
    updateControls();
}

/** Let characters flash or stand still. */
function switchFlashing(): void {
    state.isFlashing = !state.isFlashing;
    editor.setState(state);
    updateControls();
    drawPixels();
}

/** What the buttons do. */
const buttonActions: Record<string, () => void> = {
    smaller: () => {
        applyScale(changeScale(getScale(), -1));
    },
    larger: () => {
        applyScale(changeScale(getScale(), 1));
    },
    fit: applyFittingScale,
    grid: switchGrid,
    flash: switchFlashing,
};

/** The buttons that also have a key. */
const keyButtons: Record<string, string> = {
    "-": "smaller",
    "+": "larger",
    "=": "larger",
    "0": "fit",
    g: "grid",
    f: "flash",
};

for (const [id, action] of Object.entries(buttonActions)) {
    findElement(id, HTMLButtonElement).addEventListener("click", action);
}
window.addEventListener("keydown", (event) => {
    // VS Code uses keys with Ctrl itself, and the list searches for letters.
    const isFree = !event.ctrlKey && !event.metaKey && !event.altKey;
    if (isFree && event.target !== list) {
        buttonActions[keyButtons[event.key] ?? ""]?.();
    }
});
viewport.addEventListener(
    "wheel",
    (event) => {
        if ((event.ctrlKey || event.metaKey) && event.deltaY !== 0) {
            event.preventDefault();
            const direction = event.deltaY < 0 ? 1 : -1;
            applyScale(changeScale(getScale(), direction), event);
        }
    },
    { passive: false },
);
viewport.addEventListener("scroll", updateDetails);
viewport.addEventListener("mousemove", (event) => {
    pointer = event;
    updateDetails();
});
viewport.addEventListener("mouseleave", () => {
    pointer = undefined;
    updateDetails();
});
list.addEventListener("change", () => {
    state.index = list.selectedIndex;
    editor.setState(state);
    updatePage();
});
window.addEventListener("resize", updateControls);
window.addEventListener("message", (event: MessageEvent<ShowMessage>) => {
    file = event.data.file;
    defaultScale = getUsableScale(event.data.scale);
    updatePage();
});
setInterval(() => {
    isInverted = !isInverted;
    const screen = getScreen();
    if (state.isFlashing && screen && hasFlashing(screen.bytes)) {
        drawPixels();
    }
}, FLASH_TIME);
editor.postMessage({ type: "ready" });
