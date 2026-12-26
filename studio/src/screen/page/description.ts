// The text about the pixel under the mouse.

import {
    CELL_SIZE,
    COLOUR_NAMES,
    getAttributeOffset,
    getPixelOffset,
    parseAttribute,
    SCREEN_ADDRESS,
} from "../screen.ts";

/**
 * Describe a pixel and its character cell.
 *
 * @param bytes - The screen.
 * @param x - Pixel, 0 at the left.
 * @param y - Pixel, 0 at the top.
 * @returns The parts of the text.
 */
export function describePixel(
    bytes: Uint8Array,
    x: number,
    y: number,
): string[] {
    const attribute = parseAttribute(bytes[getAttributeOffset(x, y)] ?? 0);
    const flags = [
        attribute.isBright ? "BRIGHT" : "",
        attribute.isFlashing ? "FLASH" : "",
    ].filter((flag) => flag !== "");
    const row = String(Math.floor(y / CELL_SIZE));
    const column = String(Math.floor(x / CELL_SIZE));
    return [
        `x ${String(x)}, y ${String(y)}`,
        `row ${row}, column ${column}`,
        `pixels ${describeByte(bytes, getPixelOffset(x, y))}`,
        `attribute ${describeByte(bytes, getAttributeOffset(x, y))}`,
        `INK ${describeColour(attribute.ink)}`,
        `PAPER ${describeColour(attribute.paper)}`,
        ...flags,
    ];
}

/**
 * Describe a byte with its address in the Spectrum.
 *
 * @param bytes - The screen.
 * @param offset - Place in the screen.
 * @returns A text such as `0x4000 = 0xFF`.
 */
function describeByte(bytes: Uint8Array, offset: number): string {
    const address = (SCREEN_ADDRESS + offset).toString(16).toUpperCase();
    const value = (bytes[offset] ?? 0).toString(16).toUpperCase();
    return `0x${address} = 0x${value.padStart(2, "0")}`;
}

/**
 * Describe a colour.
 *
 * @param colour - Number of the colour, 0 to 7.
 * @returns A text such as `2 red`.
 */
function describeColour(colour: number): string {
    return `${String(colour)} ${COLOUR_NAMES[colour] ?? ""}`;
}
