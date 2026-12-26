// Offers builds as tasks of VS Code, and as a command.

import { dirname, isAbsolute, relative } from "node:path";
import * as vscode from "vscode";

import { type BuildJob, locateTool, prepareJob } from "./job.ts";
import {
    type BuildListener,
    BuildTerminal,
    type PreparedBuild,
} from "./terminal.ts";
import { findTool, type ResultKind } from "./tools.ts";

/** Name of our tasks in `package.json` and `tasks.json`. */
export const TASK_TYPE = "zedex";

/** What reads the messages of the tools; described in `package.json`. */
const PROBLEM_MATCHERS = ["$zedex", "$zedex-file"];

/** Where the last program is remembered. */
const LAST_PROGRAM_KEY = "building.lastProgram";

/** A task as it is written in `tasks.json`. Settings fill what is missing. */
interface BuildDefinition extends vscode.TaskDefinition {
    program: string;
    outputDirectory?: string;
    results?: ResultKind[];
    arguments?: string[];
}

/** A builder makes the tasks and starts them. */
export class Builder implements vscode.TaskProvider {
    private readonly memory: vscode.Memento;

    /**
     * Create the builder.
     *
     * @param memory - Keeps the last program of this project.
     */
    constructor(memory: vscode.Memento) {
        this.memory = memory;
    }

    /**
     * Offer a task for the current program.
     *
     * @returns The task, or nothing if there is no program.
     */
    provideTasks(): vscode.Task[] {
        const program = this.findProgram();
        return program === undefined ? [] : [this.createTask(program)];
    }

    /**
     * Complete a task from `tasks.json`.
     *
     * @param task - What is written there.
     * @returns The task that can run, or nothing if it has no program.
     */
    resolveTask(task: vscode.Task): vscode.Task | undefined {
        const definition = task.definition as Partial<BuildDefinition>;
        if (typeof definition.program !== "string") {
            return undefined;
        }
        const folder =
            typeof task.scope === "object"
                ? task.scope
                : vscode.workspace.workspaceFolders?.[0];
        return this.buildTask(
            task.definition as BuildDefinition,
            folder,
            task.name,
        );
    }

    /** Build the current program. */
    async runBuild(): Promise<void> {
        const program = this.findProgram();
        if (program === undefined) {
            void vscode.window.showInformationMessage(
                "Open the main file of a program first, or name it in the " +
                    "setting zedex.build.program.",
            );
            return;
        }
        await vscode.workspace.saveAll(false);
        await vscode.tasks.executeTask(this.createTask(program));
    }

    /**
     * Build a program so that it can be debugged, and wait for the end.
     *
     * @param program - The main file.
     * @returns What was built, or nothing if there were errors. The user has
     * seen them then.
     */
    async buildForDebugging(
        program: vscode.Uri,
    ): Promise<BuildJob | undefined> {
        await vscode.workspace.saveAll(false);
        const folder = vscode.workspace.getWorkspaceFolder(program);
        const settings = readSettings(folder);
        const wanted = settings.get<ResultKind[]>("build.results", []);
        const results: ResultKind[] = [
            ...new Set<ResultKind>(["tape", "debugFile", ...wanted]),
        ];
        return new Promise((resolve, reject) => {
            const task = this.createTask(program, results, resolve);
            // The task tells by itself when it has ended.
            vscode.tasks.executeTask(task).then(undefined, reject);
        });
    }

    /**
     * Find out which program the user works on.
     *
     * That is the one in the settings, then the open file, and for a file that
     * is only a part of a program, the one that was built last.
     *
     * @returns The main file.
     */
    findProgram(): vscode.Uri | undefined {
        const open = vscode.window.activeTextEditor?.document.uri;
        const folder =
            (open && vscode.workspace.getWorkspaceFolder(open)) ??
            vscode.workspace.workspaceFolders?.[0];
        const chosen = readSettings(folder).get<string>("build.program", "");
        if (chosen !== "" && folder) {
            return resolvePath(folder.uri, chosen);
        }
        if (open?.scheme === "file" && findTool(open.fsPath)) {
            return open;
        }
        const last = this.memory.get<string>(LAST_PROGRAM_KEY);
        return last === undefined ? undefined : vscode.Uri.file(last);
    }

    /**
     * Create a task that takes nearly everything from the settings.
     *
     * @param program - The main file.
     * @param results - What to write, if not what is in the settings.
     * @param notify - Is called when the build has ended.
     * @returns The task.
     */
    private createTask(
        program: vscode.Uri,
        results?: ResultKind[],
        notify?: BuildListener,
    ): vscode.Task {
        const folder = vscode.workspace.getWorkspaceFolder(program);
        const path = folder
            ? relative(folder.uri.fsPath, program.fsPath)
            : program.fsPath;
        const definition: BuildDefinition = { type: TASK_TYPE, program: path };
        if (results) {
            definition.results = results;
        }
        return this.buildTask(definition, folder, `build ${path}`, notify);
    }

    /**
     * Put a task together.
     *
     * @param definition - What to build.
     * @param folder - The project, if the program is in one.
     * @param name - What the user sees.
     * @param notify - Is called when the build has ended.
     * @returns The task.
     */
    private buildTask(
        definition: BuildDefinition,
        folder: vscode.WorkspaceFolder | undefined,
        name: string,
        notify: BuildListener = () => undefined,
    ): vscode.Task {
        const execution = new vscode.CustomExecution((resolved) =>
            Promise.resolve(
                new BuildTerminal(
                    () =>
                        this.prepareBuild(resolved as BuildDefinition, folder),
                    notify,
                ),
            ),
        );
        const task = new vscode.Task(
            definition,
            folder ?? vscode.TaskScope.Workspace,
            name,
            TASK_TYPE,
            execution,
            PROBLEM_MATCHERS,
        );
        task.group = vscode.TaskGroup.Build;
        task.presentationOptions = {
            reveal: vscode.TaskRevealKind.Always,
            clear: true,
            showReuseMessage: false,
        };
        return task;
    }

    /**
     * Combine a task with the settings and find its tool.
     *
     * @param definition - The task, in which VS Code has filled in variables.
     * @param folder - The project, if the program is in one.
     * @returns The build.
     * @throws If something is missing.
     */
    private async prepareBuild(
        definition: BuildDefinition,
        folder: vscode.WorkspaceFolder | undefined,
    ): Promise<PreparedBuild> {
        const projectDirectory =
            folder?.uri.fsPath ?? dirname(definition.program);
        const tool = findTool(definition.program);
        if (!tool) {
            throw new Error(`No tool can build ${definition.program}.`);
        }
        const settings = readSettings(folder);
        const job = prepareJob({
            tool,
            program: definition.program,
            projectDirectory,
            outputDirectory:
                definition.outputDirectory ??
                settings.get("build.outputDirectory", "build"),
            results:
                definition.results ??
                settings.get<ResultKind[]>("build.results", []),
            arguments:
                definition.arguments ??
                settings.get<string[]>(tool.argumentsSetting, []),
        });
        const command = await locateTool(
            tool.name,
            settings.get("toolsDirectory", ""),
            projectDirectory,
        );
        const path = resolvePath(
            folder?.uri ?? vscode.Uri.file(projectDirectory),
            definition.program,
        ).fsPath;
        await this.memory.update(LAST_PROGRAM_KEY, path);
        return { command, job };
    }
}

/**
 * Read our settings.
 *
 * @param folder - The project, because each one can have its own.
 * @returns The settings, without `zedex.` in their names.
 */
export function readSettings(
    folder: vscode.WorkspaceFolder | undefined,
): vscode.WorkspaceConfiguration {
    return vscode.workspace.getConfiguration("zedex", folder?.uri);
}

/**
 * Find a file from a directory.
 *
 * @param base - The directory.
 * @param path - A relative or whole path.
 * @returns The file.
 */
export function resolvePath(base: vscode.Uri, path: string): vscode.Uri {
    return isAbsolute(path)
        ? vscode.Uri.file(path)
        : vscode.Uri.joinPath(base, path);
}
