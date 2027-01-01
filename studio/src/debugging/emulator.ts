// Starts the emulator for a debugging session and ends it afterwards.

import { type ChildProcess, spawn } from "node:child_process";
import { dirname } from "node:path";
import * as vscode from "vscode";

import { readSettings } from "../building/builder.ts";
import { locateTool } from "../building/job.ts";
import { type LaunchConfiguration, listRoms } from "./configurations.ts";
import type { DisplayTab } from "./display.ts";
import { findDebuggerPort, listEmulatorOptions } from "./launch.ts";
import { SessionLogger } from "./log.ts";

/** The emulator only listens on its own computer. */
const HOST = "127.0.0.1";
/** Port of the debugger if none is given. */
const DEFAULT_DEBUG_PORT = 4848;
/** Port of the display if none is given. */
const DEFAULT_DISPLAY_PORT = 8048;
/** Milliseconds that an emulator gets to end by itself. */
const ENDING_TIME = 2000;

/** An emulator starter gives each debugging session its emulator. */
export class EmulatorStarter
    implements
        vscode.DebugAdapterDescriptorFactory,
        vscode.DebugAdapterTrackerFactory,
        vscode.Disposable
{
    private readonly output = vscode.window.createOutputChannel("Zedex");
    /** The running emulators with the identifiers of their sessions. */
    private readonly emulators = new Map<string, ChildProcess>();
    /** The emulators that are about to end. */
    private readonly endings = new Set<Promise<void>>();
    private readonly subscription: vscode.Disposable;
    /** Port of the last display. */
    private displayPort = DEFAULT_DISPLAY_PORT;
    private readonly display: DisplayTab;

    /**
     * Create the starter.
     *
     * @param display - Shows the screen of the machine.
     */
    constructor(display: DisplayTab) {
        this.display = display;
        this.subscription = vscode.debug.onDidTerminateDebugSession(
            (session) => {
                this.endEmulator(session.id);
            },
        );
    }

    /** End everything. VS Code calls this when the extension ends. */
    dispose(): void {
        this.subscription.dispose();
        for (const emulator of this.emulators.values()) {
            emulator.kill();
        }
        this.output.dispose();
    }

    /**
     * Tell VS Code where the debugger of a session is.
     *
     * @param session - The session.
     * @returns The address.
     */
    async createDebugAdapterDescriptor(
        session: vscode.DebugSession,
    ): Promise<vscode.DebugAdapterDescriptor> {
        const { configuration } = session;
        const port =
            configuration.request === "attach"
                ? ((configuration["port"] as number | undefined) ??
                  DEFAULT_DEBUG_PORT)
                : await this.startEmulator(session);
        return new vscode.DebugAdapterServer(port, HOST);
    }

    /**
     * Log what VS Code asks for.
     *
     * @param session - The session.
     * @returns The logger.
     */
    createDebugAdapterTracker(
        session: vscode.DebugSession,
    ): vscode.DebugAdapterTracker {
        return new SessionLogger(session.name, this.output);
    }

    /** Open the tab with the screen and select it. */
    async openDisplay(): Promise<void> {
        await this.display.show(this.displayPort);
        this.display.select();
    }

    /**
     * Start the emulator of a session.
     *
     * @param session - The session.
     * @returns The port of its debugger.
     * @throws If it does not start.
     */
    private async startEmulator(session: vscode.DebugSession): Promise<number> {
        const configuration = session.configuration as LaunchConfiguration;
        const folder =
            session.workspaceFolder ?? vscode.workspace.workspaceFolders?.[0];
        const roms = listRoms(configuration.rom);
        const directory =
            folder?.uri.fsPath ??
            dirname(roms[0] ?? configuration.cartridge ?? "");
        const command = await locateTool(
            configuration.machine ?? "spectrum48",
            readSettings(folder).get("toolsDirectory", ""),
            directory,
        );
        const displayPort =
            configuration.display === false
                ? undefined
                : (configuration.displayPort ?? DEFAULT_DISPLAY_PORT);
        const options = listEmulatorOptions({
            roms,
            interface1: configuration.interface1,
            cartridge: configuration.cartridge,
            displayPort,
            hasContention: configuration.contention !== false,
            arguments: configuration.emulatorArguments ?? [],
        });
        // The last one may still use the port of the display.
        await Promise.all(this.endings);
        this.output.appendLine(`> ${[command, ...options].join(" ")}`);
        const emulator = spawn(command, options, {
            cwd: directory,
            stdio: ["ignore", "pipe", "pipe"],
        });
        this.emulators.set(session.id, emulator);
        const port = await this.waitForPort(emulator);
        if (displayPort !== undefined) {
            this.displayPort = displayPort;
            void this.display.show(displayPort);
        }
        return port;
    }

    /**
     * Wait until an emulator is ready, and show what it writes.
     *
     * @param emulator - The emulator.
     * @returns The port of its debugger.
     * @throws If it ends before.
     */
    private waitForPort(emulator: ReturnType<typeof spawn>): Promise<number> {
        return new Promise((resolve, reject) => {
            let text = "";
            let isReady = false;
            for (const stream of [emulator.stdout, emulator.stderr]) {
                stream?.setEncoding("utf8");
                stream?.on("data", (part: string) => {
                    this.output.append(part);
                    if (isReady) {
                        return;
                    }
                    text += part;
                    const port = findDebuggerPort(text);
                    if (port !== undefined) {
                        isReady = true;
                        resolve(port);
                    }
                });
            }
            emulator.on("error", reject);
            emulator.on("close", () => {
                reject(new Error(`The emulator has ended: ${text.trim()}`));
            });
        });
    }

    /**
     * Make sure that the emulator of a session ends.
     *
     * The debugger tells it to end. This is only for the case that it does not
     * listen.
     *
     * @param id - Identifier of the session.
     */
    private endEmulator(id: string): void {
        const emulator = this.emulators.get(id);
        this.emulators.delete(id);
        if (!emulator || emulator.exitCode !== null) {
            return;
        }
        const ending = new Promise<void>((resolve) => {
            const timer = setTimeout(() => emulator.kill(), ENDING_TIME);
            emulator.on("close", () => {
                clearTimeout(timer);
                resolve();
            });
        });
        this.endings.add(ending);
        void ending.then(() => this.endings.delete(ending));
    }
}
