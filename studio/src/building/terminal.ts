// Runs a tool and shows its output in the terminal panel.

import { type ChildProcess, spawn } from "node:child_process";
import * as vscode from "vscode";

import type { BuildJob } from "./job.ts";

/** A build that is ready to start. */
export interface PreparedBuild {
    /** Path of the program that builds. */
    command: string;
    job: BuildJob;
}

/**
 * A build listener receives the job after a build, or nothing if it failed.
 */
export type BuildListener = (job: BuildJob | undefined) => void;

/** The exit status if the tool could not be started. */
const START_FAILURE = 127;

/**
 * A build terminal runs one build.
 *
 * VS Code reads the messages in its output for the Problems panel.
 */
export class BuildTerminal implements vscode.Pseudoterminal {
    private readonly prepare: () => Promise<PreparedBuild>;
    private readonly notify: BuildListener;
    private job: BuildJob | undefined;
    private readonly output = new vscode.EventEmitter<string>();
    private readonly ending = new vscode.EventEmitter<number>();
    private child: ChildProcess | undefined;
    private isClosed = false;
    private hasEnded = false;

    readonly onDidWrite = this.output.event;
    readonly onDidClose = this.ending.event;

    /**
     * Create the terminal.
     *
     * @param prepare - Finds the tool and its options when the build starts.
     * @param notify - Is called once when the build has ended.
     */
    constructor(prepare: () => Promise<PreparedBuild>, notify: BuildListener) {
        this.prepare = prepare;
        this.notify = notify;
    }

    /** Start the build. VS Code calls this when the terminal is visible. */
    open(): void {
        void this.runBuild();
    }

    /** Stop the build. VS Code calls this when the user ends it. */
    close(): void {
        this.isClosed = true;
        this.child?.kill();
        this.finish(START_FAILURE);
    }

    /** Run the tool until it ends. */
    private async runBuild(): Promise<void> {
        try {
            const { command, job } = await this.prepare();
            this.job = job;
            await vscode.workspace.fs.createDirectory(
                vscode.Uri.file(job.outputDirectory),
            );
            if (!this.isClosed) {
                this.startTool(command, job);
            }
        } catch (error) {
            this.reportFailure(error);
        }
    }

    /**
     * Start the tool and pass on what it writes.
     *
     * @param command - Path of the program.
     * @param job - Its options.
     */
    private startTool(command: string, job: BuildJob): void {
        this.writeText(`> ${[command, ...job.arguments].join(" ")}\n`);
        const child = spawn(command, job.arguments, {
            cwd: job.workingDirectory,
            stdio: ["ignore", "pipe", "pipe"],
        });
        this.child = child;
        for (const stream of [child.stdout, child.stderr]) {
            stream.setEncoding("utf8");
            stream.on("data", (text: string) => {
                this.writeText(text);
            });
        }
        child.on("error", (error) => {
            this.reportFailure(error);
        });
        child.on("close", (status) => {
            this.finish(status ?? START_FAILURE);
        });
    }

    /**
     * Tell why there was no build.
     *
     * @param error - The reason.
     */
    private reportFailure(error: unknown): void {
        const reason = error instanceof Error ? error.message : String(error);
        this.writeText(`${reason}\n`);
        this.finish(START_FAILURE);
    }

    /**
     * Tell VS Code once that the build has ended.
     *
     * @param status - The exit status of the tool, 0 for success.
     */
    private finish(status: number): void {
        if (!this.hasEnded) {
            this.hasEnded = true;
            this.ending.fire(status);
            this.notify(status === 0 ? this.job : undefined);
        }
    }

    /**
     * Write a text with the line ends of a terminal.
     *
     * @param text - The text.
     */
    private writeText(text: string): void {
        this.output.fire(text.replace(/\r?\n/g, "\r\n"));
    }
}
