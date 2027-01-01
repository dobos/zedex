// Works out how the emulator has to be started, and reads what it says.

/** What a launch needs to know. All paths are complete. */
export interface LaunchSettings {
    /** The ROMs in their order. */
    roms: readonly string[];
    /** ROM of an Interface 1, if one is plugged in. */
    interface1?: string | undefined;
    /** A ROM cartridge, if one is plugged in. */
    cartridge?: string | undefined;
    /** TCP port of the display, or nothing for none. */
    displayPort: number | undefined;
    /** False if the CPU never waits for the ULA. */
    hasContention: boolean;
    /** More options of the user. */
    arguments: readonly string[];
}

/**
 * List the options of the emulator.
 *
 * It waits for the debugger, at a port that it chooses itself.
 *
 * @param settings - What the user wants.
 * @returns The options.
 */
export function listEmulatorOptions(settings: LaunchSettings): string[] {
    const { displayPort } = settings;
    const display =
        displayPort === undefined
            ? []
            : ["--display", "web", "--display-port", String(displayPort)];
    const { roms, interface1, cartridge } = settings;
    return [
        ...(roms.length === 0 ? [] : ["--rom", ...roms]),
        ...(interface1 === undefined ? [] : ["--interface1", interface1]),
        ...(cartridge === undefined ? [] : ["--cartridge", cartridge]),
        "--debug",
        "wait",
        "--debug-port",
        "0",
        ...display,
        ...(settings.hasContention ? [] : ["--contention", "off"]),
        ...settings.arguments,
    ];
}

/**
 * Find the port of the debugger in the output of the emulator.
 *
 * @param output - What it has written so far.
 * @returns The port, or nothing if it is not ready.
 */
export function findDebuggerPort(output: string): number | undefined {
    const match = /^debugger listens on \S*:(\d+)\r?\n/m.exec(output);
    return match ? Number(match[1]) : undefined;
}
