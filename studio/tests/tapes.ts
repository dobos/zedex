// Makes tape files for the tests.

/**
 * Build a block of a tape.
 *
 * @param kind - 0 for a header, 0xFF for data.
 * @param contents - Bytes between the kind and the checksum.
 * @returns The bytes in the file.
 */
export function buildBlock(kind: number, contents: Iterable<number>): number[] {
    const block = [kind, ...contents];
    block.push(block.reduce((sum, byte) => sum ^ byte, 0));
    return [block.length & 0xff, block.length >> 8, ...block];
}

/**
 * Build the header of a file on tape.
 *
 * @param name - Name with up to 10 characters.
 * @param type - 0 for a program, 3 for bytes.
 * @param size - Length of the block behind it.
 * @returns The bytes in the file.
 */
export function buildHeader(
    name: string,
    type: number,
    size: number,
): number[] {
    const text = new TextEncoder().encode(name.padEnd(10));
    const values = [size & 0xff, size >> 8, 0x00, 0x40, 0x00, 0x80];
    return buildBlock(0, [type, ...text, ...values]);
}
