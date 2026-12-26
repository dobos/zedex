// Shows the screen of the emulated machine in a tab.

import * as vscode from "vscode";

import { buildPage } from "../pages.ts";

/** Name of the tab for VS Code. */
const PANEL_TYPE = "zedex.display";

/**
 * A display tab shows the page that the emulator serves.
 *
 * There is only one. Its page connects to the next emulator by itself.
 */
export class DisplayTab implements vscode.Disposable {
    private readonly extensionUri: vscode.Uri;
    private panel: vscode.WebviewPanel | undefined;
    /** The page in the tab. */
    private address = "";

    /**
     * Create the tab. It opens when it is needed first.
     *
     * @param extensionUri - Directory of the extension.
     */
    constructor(extensionUri: vscode.Uri) {
        this.extensionUri = extensionUri;
    }

    /** Close the tab. */
    dispose(): void {
        this.panel?.dispose();
    }

    /**
     * Open the tab next to the source, which stays selected.
     *
     * A tab that is open stays where the user has put it.
     *
     * @param port - TCP port of the page, on the computer of the emulator.
     */
    async show(port: number): Promise<void> {
        const page = vscode.Uri.parse(`http://localhost:${String(port)}/`);
        // With a remote connection, this forwards the port.
        const uri = await vscode.env.asExternalUri(page);
        // Without `true`, the text is not the one that browsers use.
        const address = uri.toString(true);
        const panel = this.panel ?? this.openPanel();
        if (address === this.address) {
            return;
        }
        this.address = address;
        panel.webview.html = await buildPage(
            this.extensionUri,
            "display.html",
            { address, origin: new URL(address).origin },
        );
    }

    /** Bring the tab to the front, if it is open. */
    select(): void {
        this.panel?.reveal();
    }

    /**
     * Open an empty tab.
     *
     * @returns The tab.
     */
    private openPanel(): vscode.WebviewPanel {
        const panel = vscode.window.createWebviewPanel(
            PANEL_TYPE,
            "Zedex Display",
            { viewColumn: vscode.ViewColumn.Beside, preserveFocus: true },
            { enableScripts: true, localResourceRoots: [] },
        );
        panel.onDidDispose(() => {
            this.panel = undefined;
            this.address = "";
        });
        this.panel = panel;
        return panel;
    }
}
