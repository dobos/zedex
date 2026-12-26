// Makes one file from all sources of the extension.

import { build } from "esbuild";

await build({
    entryPoints: ["src/extension.ts"],
    outfile: "build/extension.cjs",
    bundle: true,
    platform: "node",
    format: "cjs",
    target: "node20",
    external: ["vscode"],
    logLevel: "info",
});
