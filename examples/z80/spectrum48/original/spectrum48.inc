; Names in the original ROM of the ZX Spectrum 48K, for programs that use it.
; Only names and addresses, no code of the ROM.
;
; The names come from "The Complete Spectrum ROM Disassembly" by Ian Logan and
; Frank O'Hara (Melbourne House, 1983), in the version by Richard Dymond:
; https://github.com/skoolkid/rom. There you find what each routine does in
; detail. The debugger shows the same names. The book writes - instead of _.
;
; extern NAME = ADDRESS (INPUT) returns RESULT changes OTHER REGISTERS
;
; The registers were checked by calling the routines in the emulator, except
; for those without "changes". Rules for all routines:
; - IY has to be 0x5C3A, as BASIC leaves it.
; - HL' has to be the same again when you return to BASIC. Only DRAW_STEPS
;   changes it: EXX, PUSH HL, EXX before it, and EXX, POP HL, EXX behind it.
;   The other alternate registers can change.
; - After an error, the ROM does not return, but stops the program with a
;   message.
; - F as a result is a flag. The comment tells which one.

; ---- Restarts, for RST -------------------------------------------------

extern START       = 0x0000                     ; the computer starts again
extern ERROR_1     = 0x0008                     ; the next byte is the error, minus 1
extern PRINT_A_1   = 0x0010 (A character) changes AF
extern GET_CHAR    = 0x0018 () returns A character      ; at (CH_ADD)
extern NEXT_CHAR   = 0x0020 () returns A character
extern FP_CALC     = 0x0028                     ; calculator, commands follow as bytes
extern BC_SPACES   = 0x0030 (BC size) returns DE first, HL last

; ---- Printing ----------------------------------------------------------
; PRINT_A_1 prints where CHAN_OPEN decided: stream 1 is the lower screen, 2
; the upper screen, 3 the printer.

extern CHAN_OPEN   = 0x1601 (A stream) changes AF, BC, DE, HL
extern PR_STRING   = 0x203C (DE text, BC length) changes AF, BC, DE
extern OUT_CODE    = 0x15EF (A digit) changes AF, E             ; 0 to 9
extern OUT_NUM_1   = 0x1A1B (BC number) changes AF, BC          ; 0 to 9999
extern PRINT_FP    = 0x2DE3 () changes AF, BC, DE, HL   ; from the calculator stack
extern PO_MSG      = 0x0C0A (A number, DE table) changes AF, BC, DE
extern CL_SET      = 0x0DD9 (B line, C column) changes AF, BC, DE, HL
                                                ; 24 - row and 33 - column

; ---- Screen ------------------------------------------------------------

extern CLS         = 0x0D6B () changes AF, BC, DE, HL   ; whole screen
extern CLS_LOWER   = 0x0D6E () changes AF, BC, DE, HL   ; lower screen
extern CL_ALL      = 0x0DAF () changes AF, BC, DE, HL   ; whole, selects the upper
extern CL_SC_ALL   = 0x0DFE () changes AF, BC, DE, HL   ; scroll everything
extern CL_LINE     = 0x0E44 (B rows) changes AF, BC, DE, HL     ; the lowest rows
extern CL_ADDR     = 0x0E9B (B line) returns HL address changes AF, D
extern TEMPS       = 0x0D4D () changes AF, HL           ; use the permanent colours
extern BORDER      = 0x2294                     ; BASIC: number on the calculator stack
; Our own name for a place in BORDER, behind the part for BASIC.
extern BORDER_COLOUR = BORDER + 7 (A colour) changes AF

; ---- Graphics ----------------------------------------------------------

extern PIXEL_ADD   = 0x22AA (B y, C x) returns HL address, A position changes F, B
extern PLOT_SUB    = 0x22E5 (B y, C x) changes AF, BC, DE, HL
extern DRAW_LINE   = 0x24B7                     ; BASIC: two numbers on the calculator stack
; Our own name for a place in DRAW_LINE, behind the part for BASIC.
extern DRAW_STEPS  = DRAW_LINE + 3 (B height, C width, D up, E right) changes AF, BC, DE, HL
                                                ; directions: 1 or -1

; ---- Sound -------------------------------------------------------------

extern BEEPER      = 0x03B5 (HL pitch, DE cycles) changes AF, BC, DE, HL, IX
                                                ; HL = 437500 / frequency - 30

; ---- Keyboard ----------------------------------------------------------

extern KEY_SCAN    = 0x028E () returns D shift, E key, F valid changes A, BC, HL
                                                ; NZ: too many keys
extern K_TEST      = 0x031E (D shift, E key) returns A code, F valid changes B, DE, HL
                                                ; NC: no key
extern KEY_INPUT   = 0x10A8 () returns A code, F pressed changes BC, DE, HL
                                                ; carry: there is a new key
extern WAIT_KEY    = 0x15D4 () returns A code   ; stream 0 or 1 must be open
extern BREAK_KEY   = 0x1F54 () returns F free changes A         ; NC: BREAK is pressed
extern PAUSE_1     = 0x1F3D (BC frames) changes AF, BC          ; a key ends it

; ---- Tape --------------------------------------------------------------
; Kind of block: 0 for a header, 0xFF for data.

extern SA_BYTES    = 0x04C2 (A kind, IX address, DE size) changes AF, BC, DE, HL, IX
extern LD_BYTES    = 0x0556 (A kind, F load, IX address, DE size) returns F success
                                                ; carry: load, and success

; ---- Numbers -----------------------------------------------------------
; The calculator has a stack of its own for its numbers of 5 bytes.

extern HL_HLxDE    = 0x30A9 (HL first, DE second) returns HL product, F overflow changes A
                                                ; carry: too large
extern STACK_A     = 0x2D28 (A value) changes AF, BC, DE, HL
extern STACK_BC    = 0x2D2B (BC value) changes AF, BC, DE, HL
extern STK_STORE   = 0x2AB6 (A first, E second, D third, C fourth, B fifth) changes AF, HL
extern STK_FETCH   = 0x2BF1 () returns A first, E second, D third, C fourth, B fifth changes F, HL
extern FP_TO_A     = 0x2DD5 () returns A value, F error changes BC, DE, HL
extern FP_TO_BC    = 0x2DA2 () returns BC value, F error changes A, DE, HL
                                                ; carry: too large
extern NUMERIC     = 0x2D1B (A character) returns F other       ; NC: 0 to 9
extern ALPHA       = 0x2C8D (A character) returns F letter      ; carry: a letter
extern ALPHANUM    = 0x2C88 (A character) returns F found       ; carry: letter or digit

; ---- BASIC -------------------------------------------------------------

extern NEW         = 0x11B7
extern MAIN_EXEC   = 0x12A2                     ; the main loop of BASIC
extern LINE_ADDR   = 0x196E (HL number) returns HL line, DE previous, F found changes A, BC
                                                ; Z: there is a line with this number
extern NEXT_ONE    = 0x19B8 (HL line) returns DE next, BC size changes AF
extern MAKE_ROOM   = 0x1655 (HL address, BC size) returns DE last, HL before changes AF, BC
extern RECLAIM_1   = 0x19E5 (DE start, HL end) returns HL start changes AF, BC, DE
extern RECLAIM_2   = 0x19E8 (HL start, BC size) returns HL start changes AF, BC, DE
extern TEST_ROOM   = 0x1F05 (BC size) changes AF, DE, HL        ; error if too large
extern FREE_MEM    = 0x1F1A () returns BC used changes AF, DE, HL       ; 65536 - free bytes

; ---- Tables ------------------------------------------------------------

extern TOKENS      = 0x0095                     ; words of BASIC, bit 7 at their ends
extern KEYTABLE_A  = 0x0205                     ; characters of the keys
extern CHARSET     = 0x3D00                     ; font, 8 bytes each, from space on

; ---- System variables --------------------------------------------------

extern KSTATE      = 0x5C00                     ; 8 bytes: keys that are pressed
extern LAST_K      = 0x5C08                     ; the last key
extern REPDEL      = 0x5C09                     ; frames until a key repeats
extern REPPER      = 0x5C0A                     ; frames between repeats
extern DEFADD      = 0x5C0B                     ; word: argument of DEF FN
extern K_DATA      = 0x5C0D                     ; second byte of a colour control
extern TVDATA      = 0x5C0E                     ; word: control codes for the screen
extern STRMS       = 0x5C10                     ; 38 bytes: channels of the streams
extern CHARS       = 0x5C36                     ; word: font - 256
extern RASP        = 0x5C38                     ; length of the warning sound
extern PIP         = 0x5C39                     ; length of the key click
extern ERR_NR      = 0x5C3A                     ; error - 1; IY points here
extern FLAGS       = 0x5C3B                     ; bit 5: a new key in LAST_K
extern TV_FLAG     = 0x5C3C                     ; flags for the screen
extern ERR_SP      = 0x5C3D                     ; word: stack pointer after an error
extern LIST_SP     = 0x5C3F                     ; word: stack pointer after a listing
extern MODE        = 0x5C41                     ; cursor: K, L, C, E or G
extern NEWPPC      = 0x5C42                     ; word: line to jump to
extern NSPPC       = 0x5C44                     ; statement to jump to
extern PPC         = 0x5C45                     ; word: current line
extern SUBPPC      = 0x5C47                     ; current statement
extern BORDCR      = 0x5C48                     ; colours of the lower screen
extern E_PPC       = 0x5C49                     ; word: line with the cursor
extern VARS        = 0x5C4B                     ; word: start of the variables
extern DEST        = 0x5C4D                     ; word: variable to assign
extern CHANS       = 0x5C4F                     ; word: start of the channels
extern CURCHL      = 0x5C51                     ; word: current channel
extern PROG        = 0x5C53                     ; word: start of the BASIC program
extern NXTLIN      = 0x5C55                     ; word: next line
extern DATADD      = 0x5C57                     ; word: next item of DATA
extern E_LINE      = 0x5C59                     ; word: line that is being typed
extern K_CUR       = 0x5C5B                     ; word: cursor
extern CH_ADD      = 0x5C5D                     ; word: next character of BASIC
extern X_PTR       = 0x5C5F                     ; word: place of the error mark
extern WORKSP      = 0x5C61                     ; word: start of the workspace
extern STKBOT      = 0x5C63                     ; word: start of the calculator stack
extern STKEND      = 0x5C65                     ; word: end of the calculator stack
extern BREG        = 0x5C67                     ; counter of the calculator
extern MEM         = 0x5C68                     ; word: memory of the calculator
extern FLAGS2      = 0x5C6A                     ; bit 3: capitals
extern DF_SZ       = 0x5C6B                     ; rows of the lower screen
extern S_TOP       = 0x5C6C                     ; word: first line of the listing
extern OLDPPC      = 0x5C6E                     ; word: line for CONTINUE
extern OSPCC       = 0x5C70                     ; statement for CONTINUE
extern FLAGX       = 0x5C71                     ; flags for INPUT and variables
extern STRLEN      = 0x5C72                     ; word: length of a string
extern T_ADDR      = 0x5C74                     ; word: place in the syntax table
extern SEED        = 0x5C76                     ; word: random number
extern FRAMES      = 0x5C78                     ; 3 bytes: frames since the start
extern UDG         = 0x5C7B                     ; word: user-defined characters
extern COORDS      = 0x5C7D                     ; x and y of the last point
extern P_POSN      = 0x5C7F                     ; column of the printer
extern PR_CC       = 0x5C80                     ; word: place in the printer buffer
extern ECHO_E      = 0x5C82                     ; word: end of the input
extern DF_CC       = 0x5C84                     ; word: where to print, upper screen
extern DF_CCL      = 0x5C86                     ; word: where to print, lower screen
extern S_POSN      = 0x5C88                     ; 33 - column and 24 - row, upper
extern S_POSNL     = 0x5C8A                     ; the same, lower screen
extern SCR_CT      = 0x5C8C                     ; rows until "scroll?", plus 1
extern ATTR_P      = 0x5C8D                     ; permanent colours
extern MASK_P      = 0x5C8E                     ; permanent transparent bits
extern ATTR_T      = 0x5C8F                     ; temporary colours
extern MASK_T      = 0x5C90                     ; temporary transparent bits
extern P_FLAG      = 0x5C91                     ; OVER, INVERSE, INK 9, PAPER 9
extern MEMBOT      = 0x5C92                     ; 30 bytes: calculator memory
extern NMIADD      = 0x5CB0                     ; word: not used
extern RAMTOP      = 0x5CB2                     ; word: last byte for BASIC
extern P_RAMT      = 0x5CB4                     ; word: last byte of the RAM
extern CHINFO      = 0x5CB6                     ; channels; not fixed with extra hardware

; ---- Memory and ports --------------------------------------------------

const DISPLAY    = 0x4000       ; 6144 bytes: pixels
const ATTRIBUTES = 0x5800       ; 768 bytes: colours
const ULA_PORT   = 0xFE         ; border, sound, keyboard and tape

; ---- Control characters for PRINT_A_1 ----------------------------------
; The values follow as characters: a colour, 0 or 1, or a position.

const CONTROL_COMMA   = 6
const CONTROL_LEFT    = 8
const CONTROL_ENTER   = 13
const CONTROL_INK     = 16
const CONTROL_PAPER   = 17
const CONTROL_FLASH   = 18
const CONTROL_BRIGHT  = 19
const CONTROL_INVERSE = 20
const CONTROL_OVER    = 21
const CONTROL_AT      = 22      ; row and column
const CONTROL_TAB     = 23      ; column and 0
