// Checks names and documentation, like scripts/check_style.py does for Rust.

import { readFileSync } from "node:fs";

const checker = readFileSync(
    new URL("../../scripts/check_style.py", import.meta.url),
    "utf8",
);

/**
 * Read a list of words from the style checker of the project.
 *
 * @param {string} name - Name of the list there.
 * @returns {Set<string>} The words.
 */
function readWords(name) {
    const pattern = new RegExp(`^${name} = set\\(\\s*"""([^"]*)"""`, "m");
    const words = pattern.exec(checker)?.[1];
    if (!words) {
        throw new Error(`${name} is not in scripts/check_style.py`);
    }
    return new Set(words.trim().split(/\s+/));
}

const VERBS = readWords("VERBS");
const ABBREVIATIONS = readWords("ABBREVIATIONS");
const QUESTION_WORDS = new Set(["is", "has", "can"]);
const STANDARD_PREFIXES = new Set(["from", "to", "as", "into"]);

/** Names that VS Code asks for. */
const REQUIRED_NAMES = new Set([
    "activate",
    "deactivate",
    "dispose",
    "provideTasks",
    "onWillReceiveMessage",
    "onDidSendMessage",
]);

/**
 * Split a name into its words.
 *
 * @param {string} name - A name such as `readTokens` or `TAB_SIZE`.
 * @returns {string[]} The words in small letters.
 */
function splitName(name) {
    return name
        .replace(/([a-z0-9])([A-Z])/g, "$1_$2")
        .toLowerCase()
        .split("_")
        .filter((word) => word !== "");
}

/** Function names start with a verb, and no name is abbreviated. */
const names = {
    meta: { type: "suggestion", schema: [] },
    create(context) {
        const checkVerb = (node) => {
            const name = node?.name;
            const [first] = splitName(name ?? "");
            const isKnown =
                REQUIRED_NAMES.has(name) ||
                VERBS.has(first) ||
                QUESTION_WORDS.has(first) ||
                STANDARD_PREFIXES.has(first);
            if (name && !isKnown) {
                const message = `${name}: does not start with a known verb`;
                context.report({ node, message });
            }
        };
        return {
            FunctionDeclaration: (node) => checkVerb(node.id),
            "MethodDefinition[kind='method']": (node) => checkVerb(node.key),
            "Program:exit": () => {
                const manager = context.sourceCode.scopeManager;
                const variables = manager.scopes.flatMap((scope) =>
                    scope.variables.flatMap((variable) => variable.identifiers),
                );
                for (const node of new Set(variables)) {
                    for (const word of splitName(node.name)) {
                        if (ABBREVIATIONS.has(word)) {
                            const message = `${node.name}: ${word} is short`;
                            context.report({ node, message });
                        }
                    }
                }
            },
        };
    },
};

/** Functions and types are documented, with all arguments and the result. */
const documentation = {
    meta: { type: "suggestion", schema: [] },
    create(context) {
        const readComment = (node) => {
            const isExported = node.parent.type === "ExportNamedDeclaration";
            const comments = context.sourceCode.getCommentsBefore(
                isExported ? node.parent : node,
            );
            const last = comments.at(-1);
            return last?.type === "Block" && last.value.startsWith("*")
                ? last.value
                : undefined;
        };
        const checkType = (node) => {
            if (readComment(node) === undefined) {
                context.report({ node, message: "documentation is missing" });
            }
        };
        const checkFunction = (node) => {
            const comment = readComment(node);
            if (comment === undefined) {
                context.report({ node, message: "documentation is missing" });
                return;
            }
            const method = node.value ?? node;
            const listed = [
                ...comment.matchAll(/@param (?:\{.*\} )?(\w+) - \S/g),
            ].map((match) => match[1]);
            const given = method.params.map((parameter) =>
                context.sourceCode
                    .getText(parameter.left ?? parameter)
                    .replace(/\W.*$/s, ""),
            );
            if (listed.join() !== given.join()) {
                const message = `documents (${listed}), not (${given})`;
                context.report({ node, message });
            }
            const result = method.returnType
                ? context.sourceCode.getText(method.returnType)
                : undefined;
            const hasValue =
                result !== undefined && !/\bvoid\b|\bnever\b/.test(result);
            const isTyped = context.filename.endsWith(".ts");
            if (isTyped && hasValue !== comment.includes("@returns ")) {
                const message = "@returns does not match the signature";
                context.report({ node, message });
            }
        };
        return {
            FunctionDeclaration: checkFunction,
            "MethodDefinition[kind='method']": checkFunction,
            ClassDeclaration: checkType,
            TSInterfaceDeclaration: checkType,
            TSTypeAliasDeclaration: checkType,
        };
    },
};

export default { rules: { names, documentation } };
