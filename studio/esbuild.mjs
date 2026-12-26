// Makes one file for the extension, and one for each of its pages.

import { build } from "esbuild";

await Promise.all([
    build({
        entryPoints: ["src/extension.ts"],
        outfile: "build/extension.cjs",
        bundle: true,
        platform: "node",
        format: "cjs",
        target: "node20",
        external: ["vscode"],
        logLevel: "info",
    }),
    build({
        entryPoints: ["src/screen/page/main.ts"],
        outfile: "build/screen.js",
        bundle: true,
        platform: "browser",
        format: "iife",
        target: "es2022",
        logLevel: "info",
    }),
]);
