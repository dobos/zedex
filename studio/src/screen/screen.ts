// The picture memory of a Spectrum: where its bytes are and what they mean.

/** Bytes of a screen: pixels, then attributes. */
export const SCREEN_SIZE = 6912;
/** Width of a screen in pixels. */
export const WIDTH = 256;
/** Height of a screen in pixels. */
export const HEIGHT = 192;
/** Width and height of a character cell in pixels. */
export const CELL_SIZE = 8;
/** Where a screen is in the memory of the Spectrum. */
export const SCREEN_ADDRESS = 0x4000;

const COLUMNS = WIDTH / CELL_SIZE;
const ATTRIBUTE_OFFSET = 6144;

/** The colours in the order of their numbers. */
export const COLOUR_NAMES = [
    "black",
    "blue",
    "red",
    "magenta",
    "green",
    "cyan",
    "yellow",
    "white",
] as const;

/** An attribute holds the colours of one character cell. */
export interface Attribute {
    /** Colour of the pixels that are set, 0 to 7. */
    ink: number;
    /** Colour of the other pixels, 0 to 7. */
    paper: number;
    isBright: boolean;
    isFlashing: boolean;
}

/**
 * Get the place of the byte with a pixel.
 *
 * The screen consists of three parts. Each part stores the first pixel row of
 * its 8 text lines, then the second row of each, and so on.
 *
 * @param x - Pixel, 0 at the left.
 * @param y - Pixel, 0 at the top.
 * @returns The offset from the start of the screen.
 */
export function getPixelOffset(x: number, y: number): number {
    const part = Math.floor(y / 64);
    const line = Math.floor(y / CELL_SIZE) % 8;
    const row = y % CELL_SIZE;
    return part * 2048 + row * 256 + line * 32 + Math.floor(x / CELL_SIZE);
}

/**
 * Get the place of the attribute of a pixel.
 *
 * @param x - Pixel, 0 at the left.
 * @param y - Pixel, 0 at the top.
 * @returns The offset from the start of the screen.
 */
export function getAttributeOffset(x: number, y: number): number {
    const line = Math.floor(y / CELL_SIZE);
    return ATTRIBUTE_OFFSET + line * COLUMNS + Math.floor(x / CELL_SIZE);
}

/**
 * Split an attribute into its parts.
 *
 * @param value - The byte.
 * @returns Its colours.
 */
export function parseAttribute(value: number): Attribute {
    return {
        ink: value & 7,
        paper: (value >> 3) & 7,
        isBright: (value & 0x40) !== 0,
        isFlashing: (value & 0x80) !== 0,
    };
}

/**
 * Check whether some character of a screen flashes.
 *
 * @param bytes - The screen.
 * @returns True if there is one.
 */
export function hasFlashing(bytes: Uint8Array): boolean {
    return bytes
        .subarray(ATTRIBUTE_OFFSET, SCREEN_SIZE)
        .some((value) => parseAttribute(value).isFlashing);
}

/**
 * Turn a screen into a picture.
 *
 * @param bytes - The screen.
 * @param isInverted - True in the half of the flash period in which flashing
 * characters swap their colours.
 * @returns Red, green, blue and opacity of each pixel, row by row.
 */
export function decodeScreen(
    bytes: Uint8Array,
    isInverted: boolean,
): Uint8ClampedArray<ArrayBuffer> {
    const picture = new Uint8ClampedArray(WIDTH * HEIGHT * 4);
    for (let y = 0; y < HEIGHT; y += 1) {
        for (let x = 0; x < WIDTH; x += 1) {
            const attribute = parseAttribute(
                bytes[getAttributeOffset(x, y)] ?? 0,
            );
            const isSwapped = isInverted && attribute.isFlashing;
            const isSet = isPixelSet(bytes, x, y) !== isSwapped;
            const colour = isSet ? attribute.ink : attribute.paper;
            picture.set(
                getColour(colour, attribute.isBright),
                (y * WIDTH + x) * 4,
            );
        }
    }
    return picture;
}

/**
 * Check a pixel.
 *
 * @param bytes - The screen.
 * @param x - Pixel, 0 at the left.
 * @param y - Pixel, 0 at the top.
 * @returns True if it has the colour of the ink.
 */
function isPixelSet(bytes: Uint8Array, x: number, y: number): boolean {
    const value = bytes[getPixelOffset(x, y)] ?? 0;
    return (value & (0x80 >> (x % CELL_SIZE))) !== 0;
}

/**
 * Get a colour as the emulator shows it.
 *
 * @param colour - Number of the colour, 0 to 7.
 * @param isBright - True for the bright one.
 * @returns Red, green, blue and opacity.
 */
function getColour(colour: number, isBright: boolean): number[] {
    const level = isBright ? 0xff : 0xd7;
    return [
        (colour & 2) !== 0 ? level : 0,
        (colour & 4) !== 0 ? level : 0,
        (colour & 1) !== 0 ? level : 0,
        0xff,
    ];
}
