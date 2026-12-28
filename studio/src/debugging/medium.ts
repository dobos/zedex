// Lets the user choose a file when a program needs a tape.

import { dirname } from "node:path";
import * as vscode from "vscode";

import { DEBUG_TYPE } from "./configurations.ts";

/** Name of the event with which the debugger asks. */
const EVENT = "zedex.mediumWanted";
/** Button that opens the window for the file again. */
const CHOOSE = "Choose File...";
/** Button that lets the program go on without a tape. */
const GO_ON = "Go On Without";

/** What the program wants. */
interface MediumWanted {
    text: string;
    /** The command that serves it. The path of the file follows. */
    command: string;
    /** The file, if the debugger has found the right one. */
    file: string | null;
    /** Ending of the names of such files. */
    ending: string;
    isSaving: boolean;
}

/**
 * Ask for a file whenever a program needs a tape.
 *
 * @returns What has to be undone when the extension ends.
 */
export function observeMedia(): vscode.Disposable {
    let lastDirectory: vscode.Uri | undefined;
    return vscode.debug.onDidReceiveDebugSessionCustomEvent(async (event) => {
        const { session } = event;
        if (session.type !== DEBUG_TYPE || event.event !== EVENT) {
            return;
        }
        const request = event.body as MediumWanted;
        const program = session.configuration["program"] as string | undefined;
        lastDirectory ??=
            program === undefined
                ? session.workspaceFolder?.uri
                : vscode.Uri.file(dirname(program));
        let file = await selectFile(request, lastDirectory);
        while (!file) {
            const choice = await vscode.window.showInformationMessage(
                request.text,
                CHOOSE,
                GO_ON,
            );
            if (choice === undefined) {
                return;
            }
            if (choice === GO_ON) {
                await runCommands(session, "run");
                return;
            }
            file = await selectFile(request, lastDirectory);
        }
        lastDirectory = vscode.Uri.file(dirname(file.fsPath));
        await runCommands(session, `${request.command}${file.fsPath}\nrun`);
    });
}

/**
 * Open the window of VS Code for a file.
 *
 * With a remote connection, it shows the files of the other computer.
 *
 * @param request - What the program wants.
 * @param directory - Where to begin if no file is known.
 * @returns The file, or nothing if the user has closed the window.
 */
async function selectFile(
    request: MediumWanted,
    directory: vscode.Uri | undefined,
): Promise<vscode.Uri | undefined> {
    const place =
        request.file === null ? directory : vscode.Uri.file(request.file);
    const options = {
        title: request.text,
        filters: { Tapes: [request.ending], "All Files": ["*"] },
        ...(place && { defaultUri: place }),
    };
    if (request.isSaving) {
        return vscode.window.showSaveDialog(options);
    }
    const files = await vscode.window.showOpenDialog({
        ...options,
        openLabel: "Insert",
    });
    return files?.[0];
}

/**
 * Enter commands in the debugger.
 *
 * @param session - The session.
 * @param expression - The commands, one in each line.
 */
export async function runCommands(
    session: vscode.DebugSession,
    expression: string,
): Promise<void> {
    try {
        await session.customRequest("evaluate", {
            expression,
            context: "repl",
        });
    } catch (error) {
        // The user may have let the program run on or ended it meanwhile.
        const reason = error instanceof Error ? error.message : String(error);
        void vscode.window.showErrorMessage(reason);
    }
}
