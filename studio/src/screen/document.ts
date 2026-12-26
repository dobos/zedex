// A file with screens that is open in VS Code.

import * as vscode from "vscode";

import { findScreens, type ScreenFile } from "./screenFile.ts";

/**
 * A screen document knows the contents of a file and follows its changes.
 *
 * The views only show it. An editor would change the contents here and tell all
 * views with the same event.
 */
export class ScreenDocument implements vscode.CustomDocument {
    readonly uri: vscode.Uri;
    /** What is in the file. */
    file: ScreenFile = { screens: [] };

    private readonly changes = new vscode.EventEmitter<undefined>();
    /** Happens after the contents have changed. */
    readonly onDidChange = this.changes.event;

    private readonly watcher: vscode.FileSystemWatcher;
    private readCount = 0;

    /**
     * Create the document without its contents.
     *
     * @param uri - The file.
     */
    constructor(uri: vscode.Uri) {
        this.uri = uri;
        // The directory is watched, because the name of the file could contain
        // signs that have a meaning in patterns.
        const directory = vscode.Uri.joinPath(uri, "..");
        this.watcher = vscode.workspace.createFileSystemWatcher(
            new vscode.RelativePattern(directory, "*"),
        );
        const update = (changed: vscode.Uri): void => {
            if (changed.toString() === uri.toString()) {
                void this.refresh();
            }
        };
        this.watcher.onDidChange(update);
        this.watcher.onDidCreate(update);
    }

    /** Read the file again. */
    async refresh(): Promise<void> {
        this.readCount += 1;
        const count = this.readCount;
        let file: ScreenFile;
        try {
            const bytes = await vscode.workspace.fs.readFile(this.uri);
            // Node.js gives its own kind of array, which would not arrive on
            // the page as bytes.
            file = findScreens(new Uint8Array(bytes));
        } catch (error) {
            const reason = error instanceof Error ? error.message : "";
            file = { screens: [], problem: `Cannot read the file. ${reason}` };
        }
        // A newer change may have been read faster.
        if (count === this.readCount) {
            this.file = file;
            this.changes.fire(undefined);
        }
    }

    /** Stop following the file. VS Code calls this when the last view closes. */
    dispose(): void {
        this.watcher.dispose();
        this.changes.dispose();
    }
}
