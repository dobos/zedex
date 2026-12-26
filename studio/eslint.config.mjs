// Rules for the code of the extension.

import eslint from "@eslint/js";
import { defineConfig, globalIgnores } from "eslint/config";
import typescript from "typescript-eslint";

import zedex from "./rules/names.mjs";

export default defineConfig(
    globalIgnores(["build/", "node_modules/", ".npm-cache/"]),
    {
        files: ["**/*.mjs", "**/*.ts"],
        extends: [eslint.configs.recommended],
        plugins: { zedex },
        languageOptions: { globals: { URL: "readonly" } },
        rules: {
            eqeqeq: "error",
            "zedex/names": "error",
            "zedex/documentation": "error",
        },
    },
    {
        files: ["**/*.ts"],
        extends: [typescript.configs.strictTypeChecked],
        languageOptions: { parserOptions: { projectService: true } },
        rules: {
            "@typescript-eslint/explicit-function-return-type": [
                "error",
                { allowExpressions: true },
            ],
            // The runner of the tests waits for them by itself.
            "@typescript-eslint/no-floating-promises": [
                "error",
                {
                    allowForKnownSafeCalls: [
                        { from: "package", name: "test", package: "node:test" },
                    ],
                },
            ],
        },
    },
);
