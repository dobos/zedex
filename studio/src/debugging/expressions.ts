// Finds the expression under the mouse in a ZC source.
//
// VS Code itself would take `].x` out of `balls[2].x`.

/** An expression in a line of a source. */
export interface FoundExpression {
    text: string;
    /** Column of its first character, from 0. */
    start: number;
    /** Column behind its last character. */
    end: number;
}

/**
 * Find the variable at a place, with all that belongs in front of it.
 *
 * What stands behind the place is left out: at `balls` in `balls[2].x`, the
 * user wants to see the whole array.
 *
 * @param line - The line.
 * @param column - The place, from 0.
 * @returns The expression, or nothing if there is none.
 */
export function findExpression(
    line: string,
    column: number,
): FoundExpression | undefined {
    if (isText(line, column)) {
        return undefined;
    }
    const word = [...line.matchAll(/\w+/g)].find(
        ({ index, 0: text }) =>
            index <= column && column <= index + text.length,
    );
    if (!word || /^\d/.test(word[0])) {
        return undefined;
    }
    const end = word.index + word[0].length;
    let start = word.index;
    for (;;) {
        // `ball->` or `ball.` in front of a field.
        const access = /(?:->|\.)\s*$/.exec(line.slice(0, start));
        if (!access) {
            return { text: line.slice(start, end), start, end };
        }
        const owner = findOwner(line, access.index);
        if (owner === undefined) {
            return undefined;
        }
        start = owner;
    }
}

/**
 * Find the beginning of what has a field.
 *
 * @param line - The line.
 * @param end - Column behind it.
 * @returns The column of a name or an opening bracket, or nothing if this is
 * something that cannot be shown, such as a call.
 */
function findOwner(line: string, end: number): number | undefined {
    let position = line.slice(0, end).trimEnd().length;
    while (line[position - 1] === "]") {
        const start = findOpening(line, position - 1);
        if (start === undefined) {
            return undefined;
        }
        position = line.slice(0, start).trimEnd().length;
    }
    if (line[position - 1] === ")") {
        const start = findOpening(line, position - 1);
        // With a name in front, it is a call: nothing may run here.
        return start === undefined || /\w\s*$/.test(line.slice(0, start))
            ? undefined
            : start;
    }
    return /[A-Za-z_]\w*$/.exec(line.slice(0, position))?.index;
}

/**
 * Find the bracket that belongs to a closing one.
 *
 * @param line - The line.
 * @param closing - Column of the closing bracket.
 * @returns The column of the opening one, or nothing if it is not there.
 */
function findOpening(line: string, closing: number): number | undefined {
    let depth = 0;
    for (let index = closing; index >= 0; index -= 1) {
        const sign = line[index] ?? "";
        if (")]".includes(sign)) {
            depth += 1;
        } else if ("([".includes(sign)) {
            depth -= 1;
            if (depth === 0) {
                return index;
            }
        }
    }
    return undefined;
}

/**
 * Check whether a place is in a comment or in quotes.
 *
 * Comments over several lines are not recognized.
 *
 * @param line - The line.
 * @param column - The place.
 * @returns True if there is no code.
 */
function isText(line: string, column: number): boolean {
    const parts = /"(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*'|\/\/.*|\/\*.*?\*\//g;
    return [...line.matchAll(parts)].some(
        ({ index, 0: text }) => index <= column && column < index + text.length,
    );
}
