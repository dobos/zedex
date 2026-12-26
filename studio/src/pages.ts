// Builds the pages that the extension shows in tabs.

import { randomBytes } from "node:crypto";
import * as vscode from "vscode";

/**
 * Build a page from its template.
 *
 * The template gets a new `nonce`, which allows its own scripts and styles.
 *
 * @param extensionUri - Directory of the extension.
 * @param name - Name of the file in `pages`.
 * @param values - What replaces the names in double braces.
 * @returns The page.
 */
export async function buildPage(
    extensionUri: vscode.Uri,
    name: string,
    values: Readonly<Record<string, string>>,
): Promise<string> {
    const bytes = await vscode.workspace.fs.readFile(
        vscode.Uri.joinPath(extensionUri, "pages", name),
    );
    const all: Record<string, string> = {
        ...values,
        nonce: randomBytes(16).toString("hex"),
    };
    return new TextDecoder()
        .decode(bytes)
        .replace(/\{\{(\w+)\}\}/g, (_, key: string) => all[key] ?? "");
}
