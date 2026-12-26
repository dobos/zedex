// Finds the screens in a file: a plain screen, or a tape with screens.

import { SCREEN_SIZE } from "./screen.ts";

/** Kind of a tape block that describes the block behind it. */
const HEADER_KIND = 0x00;
const HEADER_SIZE = 17;
/** How files on tape in the other usual format begin. */
const TZX_START = "ZXTape!";

/** A screen in a file. */
export interface StoredScreen {
    /** What the user sees if there are several. */
    name: string;
    /**
     * Where its bytes start in the file. A program that changes the screen
     * writes them back to this place.
     */
    start: number;
    bytes: Uint8Array;
    /** What is wrong with it, if it can still be shown. */
    warning?: string;
}

/** What was found in a file. */
export interface ScreenFile {
    screens: StoredScreen[];
    /** Why there are no screens, or not all of them. */
    problem?: string;
}

/** A block of a tape. */
interface Block {
    /** Number on the tape, from 1. */
    number: number;
    kind: number;
    /** Where the contents start in the file. */
    start: number;
    /** The bytes between the kind and the checksum. */
    contents: Uint8Array;
    isIntact: boolean;
}

/**
 * Find the screens in a file.
 *
 * The contents decide, not the name of the file.
 *
 * @param bytes - Contents of the file.
 * @returns The screens, or the reason why there are none.
 */
export function findScreens(bytes: Uint8Array): ScreenFile {
    if (bytes.length === SCREEN_SIZE) {
        return { screens: [{ name: "Screen", start: 0, bytes }] };
    }
    if (readText(bytes.subarray(0, TZX_START.length)) === TZX_START) {
        return { screens: [], problem: "Tapes in TZX format are not known." };
    }
    const { blocks, isComplete } = readBlocks(bytes);
    if (blocks.length === 0) {
        const size = String(bytes.length);
        const problem =
            `This is neither a screen of ${String(SCREEN_SIZE)} bytes nor ` +
            `a tape. The file has ${size} bytes.`;
        return { screens: [], problem };
    }
    const screens = collectScreens(blocks);
    if (!isComplete) {
        return { screens, problem: "The tape is cut off or damaged." };
    }
    return screens.length === 0
        ? { screens, problem: "There is no screen on this tape." }
        : { screens };
}

/**
 * Split a tape file into its blocks.
 *
 * Each block has its length in two bytes, a byte for its kind, the contents,
 * and a checksum.
 *
 * @param bytes - Contents of the file.
 * @returns The blocks up to the first damage, and whether that is all.
 */
function readBlocks(bytes: Uint8Array): {
    blocks: Block[];
    isComplete: boolean;
} {
    const blocks: Block[] = [];
    let position = 0;
    while (position < bytes.length) {
        const length =
            (bytes[position] ?? 0) + 256 * (bytes[position + 1] ?? 0);
        const block = bytes.subarray(position + 2, position + 2 + length);
        if (length < 2 || block.length < length) {
            return { blocks, isComplete: false };
        }
        blocks.push({
            number: blocks.length + 1,
            kind: block[0] ?? 0,
            start: position + 3,
            contents: block.subarray(1, -1),
            isIntact: block.reduce((sum, byte) => sum ^ byte, 0) === 0,
        });
        position += 2 + length;
    }
    return { blocks, isComplete: true };
}

/**
 * Pick the blocks that have the size of a screen.
 *
 * Games often store their picture without a header, or load it to another
 * place first, so that only the size counts.
 *
 * @param blocks - All blocks of a tape.
 * @returns The screens.
 */
function collectScreens(blocks: Block[]): StoredScreen[] {
    const screens: StoredScreen[] = [];
    for (const [index, block] of blocks.entries()) {
        if (block.contents.length !== SCREEN_SIZE) {
            continue;
        }
        const screen: StoredScreen = {
            name: describeBlock(block, blocks[index - 1]),
            start: block.start,
            bytes: block.contents,
        };
        if (!block.isIntact) {
            screen.warning = "The checksum of this block is wrong.";
        }
        screens.push(screen);
    }
    return screens;
}

/**
 * Name a block after its header.
 *
 * @param block - The block.
 * @param previous - The block in front of it, if there is one.
 * @returns A name such as `title (block 2)`.
 */
function describeBlock(block: Block, previous: Block | undefined): string {
    const place = `block ${String(block.number)}`;
    const isHeader =
        previous?.kind === HEADER_KIND &&
        previous.contents.length === HEADER_SIZE;
    const name = isHeader
        ? readText(previous.contents.subarray(1, 11)).trim()
        : "";
    return name === "" ? place : `${name} (${place})`;
}

/**
 * Read bytes as a text. Signs outside of ASCII become `?`.
 *
 * @param bytes - The bytes.
 * @returns The text.
 */
function readText(bytes: Uint8Array): string {
    return Array.from(bytes, (byte) =>
        byte >= 0x20 && byte < 0x7f ? String.fromCharCode(byte) : "?",
    ).join("");
}
