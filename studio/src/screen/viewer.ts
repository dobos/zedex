// Shows files with screens in a tab.

import * as vscode from "vscode";

import { buildPage } from "../pages.ts";
import { ScreenDocument } from "./document.ts";
import type { ShowMessage } from "./messages.ts";

/** Names of the viewer in `package.json`: for screens and for tapes. */
export const VIEWER_TYPES = ["zedex.screen", "zedex.tapeScreen"] as const;

/**
 * The screen viewer connects documents with the pages that show them.
 *
 * It only reads. For an editor, VS Code wants a `CustomEditorProvider`, which
 * adds saving and undoing to the functions here.
 */
export class ScreenViewer implements vscode.CustomReadonlyEditorProvider<ScreenDocument> {
    private readonly extensionUri: vscode.Uri;

    /**
     * Create the viewer.
     *
     * @param extensionUri - Directory of the extension.
     */
    constructor(extensionUri: vscode.Uri) {
        this.extensionUri = extensionUri;
    }

    /**
     * Open a file.
     *
     * @param uri - The file.
     * @returns The document.
     */
    async openCustomDocument(uri: vscode.Uri): Promise<ScreenDocument> {
        const document = new ScreenDocument(uri);
        await document.refresh();
        return document;
    }

    /**
     * Fill a new tab.
     *
     * @param document - What to show.
     * @param panel - The tab.
     */
    async resolveCustomEditor(
        document: ScreenDocument,
        panel: vscode.WebviewPanel,
    ): Promise<void> {
        const { webview } = panel;
        const show = (): void => {
            const message: ShowMessage = {
                type: "show",
                file: document.file,
                scale: readScale(document.uri),
            };
            void webview.postMessage(message);
        };
        // The page asks when it is ready, also after it was hidden.
        // That is its only message until it can edit.
        webview.onDidReceiveMessage(show);
        const subscription = document.onDidChange(show);
        panel.onDidDispose(() => {
            subscription.dispose();
        });
        webview.options = {
            enableScripts: true,
            localResourceRoots: [this.extensionUri],
        };
        const locate = (...path: string[]): string =>
            String(
                webview.asWebviewUri(
                    vscode.Uri.joinPath(this.extensionUri, ...path),
                ),
            );
        webview.html = await buildPage(this.extensionUri, "screen.html", {
            source: webview.cspSource,
            style: locate("pages", "screen.css"),
            script: locate("build", "screen.js"),
        });
    }
}

/**
 * Read the size of a pixel from the settings.
 *
 * @param uri - The file, because each folder can have its own settings.
 * @returns The size.
 */
function readScale(uri: vscode.Uri): number {
    return vscode.workspace
        .getConfiguration("zedex.screen", uri)
        .get<number>("scale", 3);
}
