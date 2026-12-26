// The start of the extension.

import * as vscode from "vscode";

import { Builder, TASK_TYPE } from "./building/builder.ts";
import { ScreenViewer, VIEWER_TYPES } from "./screen/viewer.ts";

/**
 * Start the extension. VS Code calls this when it is needed first.
 *
 * @param context - What VS Code knows about the extension.
 */
export function activate(context: vscode.ExtensionContext): void {
    const command = vscode.commands.registerCommand("zedex.showVersion", () => {
        showVersion(context.extension);
    });
    const viewer = new ScreenViewer(context.extensionUri);
    const registrations = VIEWER_TYPES.map((type) =>
        vscode.window.registerCustomEditorProvider(type, viewer, {
            supportsMultipleEditorsPerDocument: true,
        }),
    );
    const builder = new Builder(context.workspaceState);
    context.subscriptions.push(
        command,
        ...registrations,
        vscode.tasks.registerTaskProvider(TASK_TYPE, builder),
        vscode.commands.registerCommand("zedex.build", () =>
            builder.runBuild(),
        ),
    );
}

/**
 * Show which version is installed and where it runs.
 *
 * @param extension - This extension.
 */
function showVersion(extension: vscode.Extension<unknown>): void {
    const manifest = extension.packageJSON as { version: string };
    const place = vscode.env.remoteName ?? "this computer";
    void vscode.window.showInformationMessage(
        `Zedex Studio ${manifest.version}, running on: ${place}`,
    );
}
