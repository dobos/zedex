// What the extension and the page with the picture tell each other.
//
// Both sides run on different computers when VS Code is connected to a
// server, so that messages are all they share.

import type { ScreenFile } from "./screenFile.ts";

/** A message from the extension to the page. */
export interface ShowMessage {
    type: "show";
    file: ScreenFile;
    /** Size of a pixel until the user chooses another one. */
    scale: number;
}

/** A message from the page to the extension: it wants the picture. */
export interface ReadyMessage {
    type: "ready";
}
