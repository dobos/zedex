// Completes what is written in launch.json, and builds the program.

import { extname } from "node:path";
import * as vscode from "vscode";

import {
    type Builder,
    readSettings,
    resolvePath,
} from "../building/builder.ts";
import { findTool } from "../building/tools.ts";

/** Name of our debugger in `package.json` and `launch.json`. */
export const DEBUG_TYPE = "zedex";

/** The attributes of a launch, as in `package.json`. */
export interface LaunchConfiguration extends vscode.DebugConfiguration {
    program?: string;
    stopOnEntry?: boolean;
    machine?: string;
    /** One file, or several in the order of their numbers. */
    rom?: string | string[];
    /** ROM of an Interface 1. */
    interface1?: string;
    /** A ROM cartridge, which hides the ROM of the machine. */
    cartridge?: string;
    display?: boolean;
    displayPort?: number;
    contention?: boolean;
    emulatorArguments?: string[];
}

/**
 * List the ROMs of a configuration.
 *
 * @param rom - What is written there.
 * @returns The files, without empty names.
 */
export function listRoms(
    rom: string | readonly string[] | undefined,
): string[] {
    const files = typeof rom === "string" ? [rom] : (rom ?? []);
    return files.filter((file) => file !== "");
}

/** A configuration provider prepares each start of the debugger. */
export class ConfigurationProvider
    implements vscode.DebugConfigurationProvider
{
    private readonly builder: Builder;

    /**
     * Create the provider.
     *
     * @param builder - Builds programs before they are debugged.
     */
    constructor(builder: Builder) {
        this.builder = builder;
    }

    /**
     * Make a configuration if there is no `launch.json`.
     *
     * @param _folder - The project.
     * @param configuration - The configuration, empty without `launch.json`.
     * @returns The configuration, or nothing to give up.
     */
    resolveDebugConfiguration(
        _folder: vscode.WorkspaceFolder | undefined,
        configuration: vscode.DebugConfiguration,
    ): vscode.DebugConfiguration | undefined {
        // The types do not tell that VS Code leaves everything out here.
        const { type } = configuration as Partial<vscode.DebugConfiguration>;
        if (type) {
            return configuration;
        }
        const program = this.builder.findProgram();
        if (!program) {
            void vscode.window.showInformationMessage(
                "Open the main file of a program first, or name it in the " +
                    "setting zedex.build.program.",
            );
            return undefined;
        }
        return {
            type: DEBUG_TYPE,
            request: "launch",
            name: "Debug the program",
            program: program.fsPath,
        };
    }

    /**
     * Fill in the settings and build the program.
     *
     * @param folder - The project.
     * @param configuration - The configuration without variables.
     * @returns The complete configuration, or nothing to give up.
     */
    async resolveDebugConfigurationWithSubstitutedVariables(
        folder: vscode.WorkspaceFolder | undefined,
        configuration: vscode.DebugConfiguration,
    ): Promise<vscode.DebugConfiguration | undefined> {
        if (configuration.request !== "launch") {
            return { stopOnEntry: true, ...configuration };
        }
        try {
            return await this.prepareLaunch(folder, configuration);
        } catch (error) {
            const reason = error instanceof Error ? error.message : "";
            void vscode.window.showErrorMessage(reason);
            return undefined;
        }
    }

    /**
     * Prepare a launch.
     *
     * @param folder - The project.
     * @param configuration - What the user has written.
     * @returns The configuration with whole paths and a tape as program, or
     * nothing if the program has errors.
     * @throws If something is missing.
     */
    private async prepareLaunch(
        folder: vscode.WorkspaceFolder | undefined,
        configuration: LaunchConfiguration,
    ): Promise<LaunchConfiguration | undefined> {
        const project = folder ?? vscode.workspace.workspaceFolders?.[0];
        const locate = (path: string): vscode.Uri =>
            project ? resolvePath(project.uri, path) : vscode.Uri.file(path);
        const rom = configuration.rom ?? readSettings(project).get("rom", "");
        const roms = listRoms(rom);
        const { interface1, cartridge } = configuration;
        if (roms.length === 0 && cartridge === undefined) {
            throw new Error(
                'The emulator needs a ROM. Name it as "rom" in launch.json, ' +
                    "or for all configurations in the setting zedex.rom.",
            );
        }
        const complete: LaunchConfiguration = {
            ...configuration,
            rom: roms.map((path) => locate(path).fsPath),
        };
        if (interface1 !== undefined) {
            complete.interface1 = locate(interface1).fsPath;
        }
        if (cartridge !== undefined) {
            complete.cartridge = locate(cartridge).fsPath;
        }
        if (configuration.program === undefined) {
            return complete;
        }
        const program = locate(configuration.program);
        if (!findTool(program.fsPath)) {
            if (extname(program.fsPath).toLowerCase() !== ".tap") {
                throw new Error(
                    `${program.fsPath} is neither a main source file nor ` +
                        "a tape.",
                );
            }
            return { ...complete, program: program.fsPath };
        }
        const job = await this.builder.buildForDebugging(program);
        const tape = job?.results.tape;
        return tape === undefined ? undefined : { ...complete, program: tape };
    }
}
