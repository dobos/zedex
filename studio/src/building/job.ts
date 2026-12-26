// Works out how a tool has to be started.

import { access, constants } from "node:fs/promises";
import {
    basename,
    delimiter,
    extname,
    isAbsolute,
    join,
    relative,
    resolve,
} from "node:path";

import type { ResultKind, Tool } from "./tools.ts";

/** A build request says what the user wants. */
export interface BuildRequest {
    tool: Tool;
    /** The main file. Paths may be relative to the directory of the project. */
    program: string;
    projectDirectory: string;
    outputDirectory: string;
    results: readonly ResultKind[];
    /** More options for the tool. */
    arguments: readonly string[];
}

/** A build job is a command that can be started. */
export interface BuildJob {
    arguments: string[];
    workingDirectory: string;
    /** Where the results go, with its whole path. */
    outputDirectory: string;
    /** The files that are written, with their whole paths. */
    results: Partial<Record<ResultKind, string>>;
}

/**
 * Prepare a build.
 *
 * Paths inside of the project stay short, so that messages and debug files do
 * not depend on the place of the project.
 *
 * @param request - What the user wants.
 * @returns The command.
 * @throws If the tool cannot make one of the results.
 */
export function prepareJob(request: BuildRequest): BuildJob {
    const { tool, projectDirectory } = request;
    const shorten = (path: string): string => {
        const short = relative(projectDirectory, path);
        return short.startsWith("..") || isAbsolute(short) ? path : short;
    };
    const program = resolve(projectDirectory, request.program);
    const outputDirectory = resolve(projectDirectory, request.outputDirectory);
    const name = basename(program, extname(program));
    const results: Partial<Record<ResultKind, string>> = {};
    const options = request.results.flatMap((kind) => {
        const result = tool.results[kind];
        if (!result) {
            throw new Error(`${tool.name} cannot make this result: ${kind}`);
        }
        const path = join(outputDirectory, name + result.ending);
        results[kind] = path;
        return [result.option, shorten(path)];
    });
    return {
        arguments: [shorten(program), ...options, ...request.arguments],
        workingDirectory: projectDirectory,
        outputDirectory,
        results,
    };
}

/**
 * Find the program file of a tool.
 *
 * @param toolName - Name of the tool.
 * @param toolsDirectory - Where it should be. If this is empty, the
 * directories in PATH are searched.
 * @param projectDirectory - Start of a relative directory.
 * @returns The path of the program.
 * @throws If it is not there.
 */
export async function locateTool(
    toolName: string,
    toolsDirectory: string,
    projectDirectory: string,
): Promise<string> {
    const directories =
        toolsDirectory === ""
            ? (process.env["PATH"] ?? "").split(delimiter).filter(Boolean)
            : [resolve(projectDirectory, toolsDirectory)];
    const names = [toolName, `${toolName}.exe`];
    for (const directory of directories) {
        for (const name of names) {
            const path = join(directory, name);
            try {
                await access(path, constants.X_OK);
                return path;
            } catch {
                // Try the next one.
            }
        }
    }
    const place = toolsDirectory === "" ? "in PATH" : `in ${toolsDirectory}`;
    throw new Error(
        `${toolName} was not found ${place}. ` +
            "The setting zedex.toolsDirectory tells where it is.",
    );
}
