// The start of the extension.

import * as vscode from "vscode";

import { Builder, TASK_TYPE } from "./building/builder.ts";
import {
    ConfigurationProvider,
    DEBUG_TYPE,
} from "./debugging/configurations.ts";
import { DisplayTab } from "./debugging/display.ts";
import { EmulatorStarter } from "./debugging/emulator.ts";
import { findExpression } from "./debugging/expressions.ts";
import { observeMedia, runCommands } from "./debugging/medium.ts";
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
        ...connectDebugger(builder, context.extensionUri),
    );
}

/**
 * Offer the debugger.
 *
 * @param builder - Builds programs before they are debugged.
 * @param extensionUri - Directory of the extension.
 * @returns What has to be undone when the extension ends.
 */
function connectDebugger(
    builder: Builder,
    extensionUri: vscode.Uri,
): { dispose: () => unknown }[] {
    const display = new DisplayTab(extensionUri);
    const starter = new EmulatorStarter(display);
    return [
        display,
        observeMedia(),
        starter,
        vscode.debug.registerDebugConfigurationProvider(
            DEBUG_TYPE,
            new ConfigurationProvider(builder),
        ),
        vscode.debug.registerDebugAdapterDescriptorFactory(DEBUG_TYPE, starter),
        vscode.debug.registerDebugAdapterTrackerFactory(DEBUG_TYPE, starter),
        vscode.commands.registerCommand("zedex.openDisplay", () =>
            starter.openDisplay(),
        ),
        vscode.commands.registerCommand("zedex.switchLevel", switchLevel),
        vscode.languages.registerEvaluatableExpressionProvider("zedex-zc", {
            provideEvaluatableExpression: findHoveredExpression,
        }),
    ];
}

/** Go on with the assembly instead of the ZC source, or back. */
async function switchLevel(): Promise<void> {
    const session = vscode.debug.activeDebugSession;
    if (session?.type !== DEBUG_TYPE) {
        void vscode.window.showInformationMessage(
            "This works while a program is debugged.",
        );
        return;
    }
    await runCommands(session, "level switch");
}

/**
 * Tell VS Code which variable of a ZC source is under the mouse.
 *
 * @param document - The source.
 * @param position - Where the mouse is.
 * @returns The expression, or nothing if there is no variable.
 */
function findHoveredExpression(
    document: vscode.TextDocument,
    position: vscode.Position,
): vscode.EvaluatableExpression | undefined {
    const { text } = document.lineAt(position.line);
    const found = findExpression(text, position.character);
    if (!found) {
        return undefined;
    }
    const { line } = position;
    const range = new vscode.Range(line, found.start, line, found.end);
    return new vscode.EvaluatableExpression(range, found.text);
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
