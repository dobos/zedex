// Writes into the output what VS Code asks the debugger for, to find out
// later why a program has stopped or started again.

import * as vscode from "vscode";

/** The messages that change what the machine does. */
const LOGGED_NAMES: ReadonlySet<string> = new Set([
    "launch",
    "attach",
    "continue",
    "continued",
    "pause",
    "stopped",
    "restart",
    "terminate",
    "terminated",
    "disconnect",
]);

/** The part of a message that the log needs. */
interface Message {
    type: string;
    command?: string;
    event?: string;
    arguments?: { context?: string; expression?: string };
    body?: { reason?: string };
}

/** A session logger writes the important messages of a session. */
export class SessionLogger implements vscode.DebugAdapterTracker {
    private readonly name: string;
    private readonly output: vscode.OutputChannel;

    /**
     * Create the logger.
     *
     * @param name - Name of the session.
     * @param output - Where to write.
     */
    constructor(name: string, output: vscode.OutputChannel) {
        this.name = name;
        this.output = output;
    }

    /**
     * Log a request. VS Code calls this for each one.
     *
     * @param message - The request.
     */
    onWillReceiveMessage(message: Message): void {
        const { command, arguments: details } = message;
        if (command === "evaluate" && details?.context === "repl") {
            this.writeLine(`command: ${details.expression ?? ""}`);
        } else if (command !== undefined && LOGGED_NAMES.has(command)) {
            this.writeLine(`VS Code: ${command}`);
        }
    }

    /**
     * Log an event. VS Code calls this for each message of the debugger.
     *
     * @param message - The message.
     */
    onDidSendMessage(message: Message): void {
        const { event, body } = message;
        if (event !== undefined && LOGGED_NAMES.has(event)) {
            this.writeLine(`debugger: ${event} ${body?.reason ?? ""}`);
        }
    }

    /**
     * Write a line.
     *
     * @param text - What has happened.
     */
    private writeLine(text: string): void {
        const time = new Date().toLocaleTimeString("en-GB");
        this.output.appendLine(`${time} ${this.name}: ${text.trimEnd()}`);
    }
}
