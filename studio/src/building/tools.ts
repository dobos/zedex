// The programs that build something, and what they can make.
//
// Everything else in this directory works with any entry.

import { extname } from "node:path";

/** What a build can write. The settings use the same words. */
export type ResultKind =
    "tape" | "binary" | "debugFile" | "listing" | "header" | "assembly";

/** How a tool is asked for one of its results. */
export interface ResultOption {
    option: string;
    /** Ending of the file, with its dot. */
    ending: string;
}

/** A tool is a program that turns a source into results. */
export interface Tool {
    /** Name of the program. */
    name: string;
    /** Endings of the main files that it takes. */
    endings: readonly string[];
    results: Partial<Record<ResultKind, ResultOption>>;
    /** Setting with more options, behind `zedex.`. */
    argumentsSetting: string;
}

const TOOLS: readonly Tool[] = [
    {
        name: "zasm",
        // Not `.inc`: such a file is only a part of a program.
        endings: [".asm"],
        results: {
            tape: { option: "--tap", ending: ".tap" },
            binary: { option: "--output", ending: ".bin" },
            debugFile: { option: "--debug-file", ending: ".dbg" },
            listing: { option: "--listing", ending: ".lst" },
            header: { option: "--header", ending: ".inc" },
        },
        argumentsSetting: "assembler.arguments",
    },
    {
        name: "zcc",
        endings: [".zc"],
        results: {
            tape: { option: "--tap", ending: ".tap" },
            binary: { option: "--output", ending: ".bin" },
            debugFile: { option: "--debug-file", ending: ".dbg" },
            listing: { option: "--listing", ending: ".lst" },
            // `game.asm` could be a source of the user.
            assembly: { option: "--assembly", ending: ".zc.asm" },
        },
        argumentsSetting: "compiler.arguments",
    },
];

/**
 * Find the tool for a source.
 *
 * @param path - The main file of a program.
 * @returns The tool, or nothing if no program can start with this file.
 */
export function findTool(path: string): Tool | undefined {
    const ending = extname(path).toLowerCase();
    return TOOLS.find((tool) => tool.endings.includes(ending));
}
