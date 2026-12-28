// A small replacement for VS Code, in which the whole extension runs.

import { mkdirSync, readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";
import { runInThisContext } from "node:vm";
import { build } from "esbuild";

import { EXTENSION_DIRECTORY } from "./tokenizer.ts";

/** A replacement for the addresses of files in VS Code. */
export class FakeUri {
    readonly path: string;
    readonly scheme = "file";
    constructor(path: string) {
        this.path = path;
    }
    get fsPath(): string {
        return this.path;
    }
    static readonly parse = (text: string): URL => new URL(text);
    static readonly file = (path: string): FakeUri => new FakeUri(path);
    static readonly joinPath = (base: FakeUri, ...parts: string[]): FakeUri => {
        const url = new URL(parts.join("/"), `file://${base.path}/`);
        return new FakeUri(url.pathname.replace(/\/$/, ""));
    };
    readonly toString = (): string => `file://${this.path}`;
}

/** A replacement for the events of VS Code. */
export class FakeEmitter<T> {
    readonly listeners = new Set<(value: T) => void>();
    readonly event = (
        listener: (value: T) => void,
    ): { dispose: () => void } => {
        this.listeners.add(listener);
        return { dispose: () => this.listeners.delete(listener) };
    };
    readonly fire = (value: T): void => {
        for (const listener of this.listeners) {
            listener(value);
        }
    };
    readonly dispose = (): void => {
        this.listeners.clear();
    };
}

/** A replacement for the tasks of VS Code. */
export class FakeTask {
    readonly definition: Record<string, unknown>;
    readonly scope: unknown;
    readonly name: string;
    readonly source: string;
    readonly execution: FakeExecution;
    readonly problemMatchers: string[];
    constructor(
        definition: Record<string, unknown>,
        scope: unknown,
        name: string,
        source: string,
        execution: FakeExecution,
        problemMatchers: string[],
    ) {
        this.definition = definition;
        this.scope = scope;
        this.name = name;
        this.source = source;
        this.execution = execution;
        this.problemMatchers = problemMatchers;
    }
}

/** A terminal that a task has made. */
export interface FakeTerminal {
    open: () => void;
    close: () => void;
    onDidWrite: FakeEmitter<string>["event"];
    onDidClose: FakeEmitter<number>["event"];
}

/** A replacement for what a task does. */
export class FakeExecution {
    readonly start: (definition: unknown) => Promise<FakeTerminal>;
    constructor(start: (definition: unknown) => Promise<FakeTerminal>) {
        this.start = start;
    }
}

/** The functions of the builder that VS Code calls. */
export interface TaskProvider {
    provideTasks: () => FakeTask[];
    resolveTask: (task: object) => FakeTask | undefined;
}

/** The functions that VS Code calls before it starts the debugger. */
export interface ConfigurationProvider {
    resolveDebugConfiguration: (
        folder: undefined,
        configuration: object,
    ) => Record<string, unknown> | undefined;
    resolveDebugConfigurationWithSubstitutedVariables: (
        folder: undefined,
        configuration: object,
    ) => Promise<Record<string, unknown> | undefined>;
}

/** The function that tells VS Code where the debugger is. */
export interface AdapterFactory {
    createDebugAdapterDescriptor: (
        session: object,
    ) => Promise<{ port: number; host: string }>;
}

/** The function that gives each session a logger. */
export interface TrackerFactory {
    createDebugAdapterTracker: (session: object) => {
        onWillReceiveMessage: (message: object) => void;
        onDidSendMessage: (message: object) => void;
    };
}

/** The function that finds what is under the mouse. */
export interface ExpressionProvider {
    provideEvaluatableExpression: (
        document: object,
        position: object,
    ) => { range: { places: number[] }; expression: string } | undefined;
}

/** The functions of the viewer that VS Code calls. */
export interface Viewer {
    openCustomDocument: (uri: FakeUri) => Promise<{ dispose: () => void }>;
    resolveCustomEditor: (document: object, panel: object) => Promise<void>;
}

/** A replacement for a tab with a page. */
export class FakePanel {
    readonly webview = { html: "" };
    readonly closing = new FakeEmitter<undefined>();
    readonly onDidDispose = this.closing.event;
    readonly options: unknown;
    revealCount = 0;
    constructor(options: unknown) {
        this.options = options;
    }
    readonly reveal = (): void => {
        this.revealCount += 1;
    };
    readonly dispose = (): void => {
        this.closing.fire(undefined);
    };
}

const EXTENSION_PATH = fileURLToPath(EXTENSION_DIRECTORY).replace(/\/$/, "");

/** What the replacement knows and what the extension did with it. */
export const world = {
    files: new Map<string, Uint8Array>(),
    commands: new Map<string, () => void>(),
    viewers: new Map<string, Viewer>(),
    providers: new Map<string, TaskProvider>(),
    startedTasks: [] as FakeTask[],
    /** True to run each task at once. */
    isRunningTasks: false,
    configurationProviders: new Map<string, ConfigurationProvider>(),
    adapterFactories: new Map<string, AdapterFactory>(),
    expressionProviders: new Map<string, ExpressionProvider>(),
    /** The session that the user looks at. */
    activeSession: undefined as object | undefined,
    endedSessions: new FakeEmitter<object>(),
    sessionEvents: new FakeEmitter<object>(),
    /** The buttons that the user presses in the next messages. */
    pressedButtons: [] as string[],
    /** What the user chooses in the next windows for files. */
    chosenFiles: [] as (string | undefined)[],
    /** The windows for files, and with which options they were opened. */
    fileWindows: [] as [string, Record<string, unknown>][],
    /** Text in the output of the extension. */
    output: [] as string[],
    trackerFactories: new Map<string, TrackerFactory>(),
    /** The tabs that the extension has opened itself. */
    panels: [] as FakePanel[],
    errors: [] as string[],
    messages: [] as string[],
    settings: new Map<string, unknown>(),
    /** Directory of the project, and the file in the active tab. */
    projectDirectory: "",
    openFile: "",
    changes: new FakeEmitter<FakeUri>(),
};

const replacement = {
    Uri: FakeUri,
    EventEmitter: FakeEmitter,
    RelativePattern: Object,
    DebugAdapterServer: class {
        readonly port: number;
        readonly host: string;
        constructor(port: number, host: string) {
            this.port = port;
            this.host = host;
        }
    },
    Range: class {
        readonly places: number[];
        constructor(...places: number[]) {
            this.places = places;
        }
    },
    EvaluatableExpression: class {
        readonly range: { places: number[] };
        readonly expression: string;
        constructor(range: { places: number[] }, expression: string) {
            this.range = range;
            this.expression = expression;
        }
    },
    languages: {
        registerEvaluatableExpressionProvider: (
            language: string,
            provider: ExpressionProvider,
        ) => {
            world.expressionProviders.set(language, provider);
        },
    },
    debug: {
        get activeDebugSession() {
            return world.activeSession;
        },
        registerDebugConfigurationProvider: (
            type: string,
            provider: ConfigurationProvider,
        ) => {
            world.configurationProviders.set(type, provider);
        },
        registerDebugAdapterDescriptorFactory: (
            type: string,
            factory: AdapterFactory,
        ) => {
            world.adapterFactories.set(type, factory);
        },
        registerDebugAdapterTrackerFactory: (
            type: string,
            factory: TrackerFactory,
        ) => {
            world.trackerFactories.set(type, factory);
        },
        onDidTerminateDebugSession: world.endedSessions.event,
        onDidReceiveDebugSessionCustomEvent: world.sessionEvents.event,
    },
    env: {
        remoteName: "ssh-remote",
        asExternalUri: (uri: unknown) => Promise.resolve(uri),
    },
    commands: {
        registerCommand: (name: string, action: () => void) => {
            world.commands.set(name, action);
        },
    },
    CustomExecution: FakeExecution,
    Task: FakeTask,
    TaskGroup: { Build: "build" },
    TaskRevealKind: { Always: 1 },
    TaskScope: { Workspace: 2 },
    tasks: {
        registerTaskProvider: (type: string, provider: TaskProvider) => {
            world.providers.set(type, provider);
        },
        executeTask: (task: FakeTask) => {
            world.startedTasks.push(task);
            if (world.isRunningTasks) {
                const terminal = task.execution.start(task.definition);
                void terminal.then((started) => {
                    started.open();
                });
            }
            return Promise.resolve();
        },
    },
    ViewColumn: { Beside: -2 },
    window: {
        createWebviewPanel: (_type: string, _title: string, place: unknown) => {
            const panel = new FakePanel(place);
            world.panels.push(panel);
            return panel;
        },
        get activeTextEditor() {
            const { openFile } = world;
            return openFile === ""
                ? undefined
                : { document: { uri: new FakeUri(openFile) } };
        },
        createOutputChannel: () => ({
            append: () => undefined,
            appendLine: (line: string) => {
                world.output.push(line);
            },
            dispose: () => undefined,
        }),
        showOpenDialog: (options: Record<string, unknown>) => {
            world.fileWindows.push(["open", options]);
            const file = world.chosenFiles.shift();
            return Promise.resolve(file && [new FakeUri(file)]);
        },
        showSaveDialog: (options: Record<string, unknown>) => {
            world.fileWindows.push(["save", options]);
            const file = world.chosenFiles.shift();
            return Promise.resolve(file && new FakeUri(file));
        },
        showErrorMessage: (message: string) => {
            world.errors.push(message);
        },
        showInformationMessage: (message: string, ...buttons: string[]) => {
            world.messages.push([message, ...buttons].join(" | "));
            return Promise.resolve(world.pressedButtons.shift());
        },
        registerCustomEditorProvider: (type: string, viewer: Viewer) => {
            world.viewers.set(type, viewer);
        },
    },
    workspace: {
        createFileSystemWatcher: () => ({
            onDidChange: world.changes.event,
            onDidCreate: () => undefined,
            dispose: () => undefined,
        }),
        getConfiguration: (section: string) => ({
            get: (name: string, standard: unknown) =>
                world.settings.get(`${section}.${name}`) ?? standard,
        }),
        get workspaceFolders() {
            return [{ uri: new FakeUri(world.projectDirectory) }];
        },
        getWorkspaceFolder: (uri: FakeUri) =>
            uri.path.startsWith(`${world.projectDirectory}/`)
                ? { uri: new FakeUri(world.projectDirectory) }
                : undefined,
        saveAll: () => Promise.resolve(true),
        fs: {
            createDirectory: (uri: FakeUri) => {
                mkdirSync(uri.path, { recursive: true });
            },
            readFile: (uri: FakeUri) => {
                const bytes = uri.path.startsWith(EXTENSION_PATH)
                    ? readFileSync(uri.path)
                    : world.files.get(uri.path);
                return bytes
                    ? Promise.resolve(bytes)
                    : Promise.reject(new Error("no such file"));
            },
        },
    },
};

/** Build the extension and start it with the replacement. */
export async function startExtension(): Promise<void> {
    const result = await build({
        entryPoints: [`${EXTENSION_PATH}/src/extension.ts`],
        bundle: true,
        platform: "node",
        format: "cjs",
        external: ["vscode"],
        write: false,
    });
    const memory = new Map<string, unknown>();
    const require = createRequire(import.meta.url);
    const module: { exports: { activate?: (context: unknown) => void } } = {
        exports: {},
    };
    const code = result.outputFiles[0]?.text ?? "";
    const run = runInThisContext(
        `(function (module, exports, require) {${code}\n})`,
    ) as (...values: unknown[]) => void;
    run(module, module.exports, (name: string): unknown =>
        name === "vscode" ? replacement : (require(name) as unknown),
    );
    module.exports.activate?.({
        subscriptions: [],
        workspaceState: {
            get: (key: string) => memory.get(key),
            update: (key: string, value: unknown) => {
                memory.set(key, value);
                return Promise.resolve();
            },
        },
        extensionUri: new FakeUri(EXTENSION_PATH),
        extension: { packageJSON: { version: "1.2.3" } },
    });
}
