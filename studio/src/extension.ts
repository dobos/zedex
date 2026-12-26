// The start of the extension.

import * as vscode from "vscode";

/**
 * Start the extension. VS Code calls this when it is needed first.
 *
 * @param context - What VS Code knows about the extension.
 */
export function activate(context: vscode.ExtensionContext): void {
    const command = vscode.commands.registerCommand("zedex.showVersion", () => {
        showVersion(context.extension);
    });
    context.subscriptions.push(command);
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
