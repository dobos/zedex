// Colours texts as VS Code does, but without VS Code.

import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import oniguruma from "vscode-oniguruma";
import textmate from "vscode-textmate";

/** Directory of the extension. */
export const EXTENSION_DIRECTORY = new URL("../../", import.meta.url);
/** Directory of the whole project. */
export const PROJECT_DIRECTORY = new URL("../../../", import.meta.url);

/** A token is a part of a line with one colour. */
export interface Token {
    /** The part of the line. */
    text: string;
    /** What it is, without the name of the language. */
    scope: string;
}

/** What `package.json` says about a grammar. */
interface GrammarEntry {
    language: string;
    scopeName: string;
    path: string;
}

/**
 * Read the grammars that the extension offers.
 *
 * @returns The entries of `package.json`.
 */
function readGrammarEntries(): GrammarEntry[] {
    const path = new URL("package.json", EXTENSION_DIRECTORY);
    const manifest = JSON.parse(readFileSync(path, "utf8")) as {
        contributes: { grammars: GrammarEntry[] };
    };
    return manifest.contributes.grammars;
}

/**
 * Create the registry that knows all grammars of the extension.
 *
 * @returns The registry.
 */
function createRegistry(): textmate.Registry {
    const require = createRequire(import.meta.url);
    const library = readFileSync(
        require.resolve("vscode-oniguruma/release/onig.wasm"),
    );
    const isReady = oniguruma.loadWASM(library).then(() => ({
        createOnigScanner: (patterns: string[]) =>
            new oniguruma.OnigScanner(patterns),
        createOnigString: (text: string) => new oniguruma.OnigString(text),
    }));
    return new textmate.Registry({
        onigLib: isReady,
        loadGrammar: (scopeName) => {
            const entry = readGrammarEntries().find(
                (other) => other.scopeName === scopeName,
            );
            if (!entry) {
                return Promise.resolve(null);
            }
            const path = new URL(entry.path, EXTENSION_DIRECTORY);
            const text = readFileSync(path, "utf8");
            return Promise.resolve(
                textmate.parseRawGrammar(text, path.pathname),
            );
        },
    });
}

const registry = createRegistry();

/**
 * Split a text into its coloured parts.
 *
 * @param language - Identifier of the language, such as `zedex-asm`.
 * @param text - The text, with one or more lines.
 * @returns The tokens of each line. Spaces are left out, and so are parts
 * without a colour of their own, which have an empty scope.
 */
export async function readTokens(
    language: string,
    text: string,
): Promise<Token[][]> {
    const entry = readGrammarEntries().find(
        (other) => other.language === language,
    );
    const grammar = await registry.loadGrammar(entry?.scopeName ?? "");
    if (!grammar) {
        throw new Error(`no grammar for ${language}`);
    }
    let state = textmate.INITIAL;
    return text.split(/\r?\n/).map((line) => {
        const result = grammar.tokenizeLine(line, state);
        state = result.ruleStack;
        return result.tokens
            .map((token) => ({
                text: line.slice(token.startIndex, token.endIndex).trim(),
                scope: describeScope(token.scopes),
            }))
            .filter((token) => token.text !== "");
    });
}

/**
 * Get the innermost scope without the name of its language.
 *
 * @param scopes - All scopes of a token, the innermost one last.
 * @returns The scope, or an empty text if it is only that of the file.
 */
function describeScope(scopes: string[]): string {
    const scope = scopes.at(-1) ?? "";
    return scope.startsWith("source.") ? "" : scope.replace(/\.zedex-\w+$/, "");
}
