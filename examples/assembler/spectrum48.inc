; Routines of the original 48K ROM. Only names and addresses, no code.
; The names are ours; the comments give the traditional ones.
;
; extern NAME = ADDRESS (REGISTER meaning, ...) changes REGISTERS

extern rom_print_character = 0x0010 (A character) changes AF          ; PRINT-A
extern rom_beep = 0x03B5 (HL pitch, DE cycles) changes AF, BC, DE, HL, IX ; BEEPER
extern rom_clear_screen = 0x0D6B () changes AF, BC, DE, HL            ; CLS
extern rom_open_channel = 0x1601 (A channel) changes AF, BC, DE, HL   ; CHAN-OPEN
extern rom_print_number = 0x1A1B (BC number) changes AF, BC           ; OUT-NUM-1, up to 9999
extern rom_set_border = 0x229B (A colour) changes AF                  ; part of BORDER

const DISPLAY    = 0x4000
const ATTRIBUTES = 0x5800
const ULA_PORT   = 0xFE
const CONTROL_AT = 22           ; print this, the row and the column to move
