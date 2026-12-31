# Coding style: TypeScript (VS Code extension)

**Draft, waits for review by the owner.** Applies to `studio/`. The rules of
[Rust](coding-style-rust.md) count here too; this file lists only what differs.

## Naming

- American spelling, also in comments and messages: `color`, not `colour` (D314).
- Functions and variables use `camelCase`, types `PascalCase`, fixed values of a file `UPPER_CASE`.
- Functions start with a verb: `readTokens`. Questions start with `is`, `has` or `can`. The list of verbs and that of
  abbreviations are those of `scripts/check_style.py`.
- Exceptions: `activate` and `deactivate`, and methods of interfaces of VS Code, whose names are given.
- Types are nouns, without `I` in front: `Token`, not `IToken`.
- File names use `camelCase`, like the main thing in them: `screenFile.ts`.

## Documentation comments

Written as `/** ... */` before every function, class, interface and type:

1. **Summary**: one short sentence, as in Rust.
2. **Details**, only if needed, as a second paragraph.
3. `@param name - Meaning.` for each argument.
4. `@returns` if there is a value, `@throws` if errors are expected.

Each file starts with one line that says what it is for.

## Layout

- `prettier` decides: 80 columns, 4 spaces (2 in JSON and Markdown), double quotes, semicolons.

## Code

- Strict types. No `any`; data from outside is `unknown` or gets an interface.
- Functions state the type of their result. Short functions inside of others may leave it out.
- `const` where possible, never `var`; `===`, never `==`.
- Choices are unions of texts, such as `"launch" | "attach"`, not numbers. No `enum` and no `namespace`: Node.js runs the
  tests without translating them, and does not know these.
- `async` and `await`, not chains of `then`. No promise is forgotten: wait for it, or mark it with `void`.
- Files are read through `vscode.workspace.fs`, so that they are found on remote computers.
- What needs no window goes into files that do not import `vscode`, so that it can be tested.
- The finished extension contains no foreign libraries. Ask the owner before adding one.

## Tests

| Directory | What is tested |
|---|---|
| `tests/unit` | one module that does not need VS Code. Same directories as in `src`: `src/building/job.ts` has `tests/unit/building/job.test.ts` |
| `tests/extension` | the whole extension in an imitation of VS Code, one file for each topic. Modules that import `vscode` are tested here |
| `tests/languages` | colors, snippets and indenting, which have no code in `src` |
| `tests/support` | helpers without tests of their own |

- Test files end with `.test.ts`, as usual in TypeScript. The runner only finds these.
- A test can only use what a file exports. Nothing is exported only for a test if the same can be checked from outside.

## Example

    /** A token is a part of a line with one color. */
    interface Token {
        /** The part of the line. */
        text: string;
        /** What it is, such as `keyword.control`. */
        scope: string;
    }

    /**
     * Find the first token with a color.
     *
     * @param tokens - The tokens of one line.
     * @returns The token, or nothing if the line has no colors.
     */
    function findColored(tokens: Token[]): Token | undefined {
        return tokens.find((token) => token.scope !== "");
    }

## Checking

In `studio/`: `npm run check` runs the TypeScript compiler, `eslint` and `prettier`. Our own rules for `eslint` are in
`studio/rules/`: verb first, abbreviations, and complete documentation.
