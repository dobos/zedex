; Demo of the planned assembler. Runs on the original 48K ROM:
;   RANDOMIZE USR 32768
;
; Not assembled yet: the assembler does not exist. This file shows the
; proposed notation, and will be its first big test.

include "spectrum48.inc"        ; ROM routines and constants

; ---- Constants, number formats and expressions -------------------------

const DEBUG      = 0            ; modern form
STAR_COUNT       EQU 24         ; classic form, the same
const STAR_ROW   = 10
const BLUE       = 0b001        ; also: %001
const WHITE      = 7
const TILE_PLACE = DISPLAY + 4 * 32 + 15        ; row 4, column 15
const PULSE_ADDRESS = $9100     ; also: 0x9100, 9100h

; ---- Sections ----------------------------------------------------------

section code, start = 0x8000, size = 0x0400
section variables, start = 0x9000, size = 0x0100, reserve   ; no bytes

section variables
score:      space 2             ; classic: DS 2

section code

; ---- Structures --------------------------------------------------------

struct Note
    pitch:      word
    cycles:     word
end

; Stack frame of draw_row, seen from IX. It starts at offset -1.
struct RowFrame = -1
    left:       byte            ; local variable
    saved_ix:   word
    return:     word
    character:  word            ; fourth argument
end

assert RowFrame.saved_ix == 0
assert sizeof(Note) == 4

; ---- Macros ------------------------------------------------------------

macro print_at row, column
    LD A,CONTROL_AT
    RST rom_print_character
    LD A,row
    RST rom_print_character
    LD A,column
    RST rom_print_character
end

macro wait_frames count
    LD B,count
.wait:                          ; a new label for each use of the macro
    HALT
    DJNZ .wait
end

; Expressions have 32 bits. Only the result has to fit.
macro note frequency, milliseconds
    word 437500 / frequency - 30, frequency * milliseconds / 1000
end

; ---- Main program ------------------------------------------------------

export routine main
    CALL rom_clear_screen
    LD A,2                      ; the upper screen
    CALL rom_open_channel
    LD A,BLUE
    CALL rom_set_border

    print_at 1, 8
    LD HL,title
    CALL print_text
    print_at 20, 4
    LD HL,"Press a key to finish"       ; address of a string literal
    CALL print_text

    CALL draw_ball

    ; draw_row(STAR_ROW, 4, STAR_COUNT, '*')
    LD HL,'*'
    PUSH HL                     ; fourth argument: on the stack
    LD HL,STAR_ROW              ; first
    LD DE,4                     ; second
    LD BC,STAR_COUNT            ; third
    CALL draw_row
    POP HL                      ; the caller removes the fourth argument
    CALL colour_row

    LD HL,0
    LD (score),HL
    LD HL,score                 ; by reference: the address
    LD DE,STAR_COUNT            ; by value
    CALL add_points
    print_at 12, 4
    LD HL,"Stars: "
    CALL print_text
    LD BC,(score)
    CALL rom_print_number

    CALL play_tune

    LD HL,pulse_source          ; copy a routine to RAM and call it there
    LD DE,pulse
    LD BC,PULSE_SIZE
    LDIR
    CALL pulse
    LD A,WHITE
    CALL rom_set_border

if DEBUG
    LD HL,"Debug version"
    CALL print_text
else
    wait_frames 25
end

.wait_key:                      ; belongs to main
    XOR A                       ; all rows of the keyboard
    IN A,(ULA_PORT)
    CPL
    AND 0b00011111
    jump Z,.wait_key            ; JR if it is near enough, otherwise JP
    RET
end

; ---- Routines ----------------------------------------------------------

; Print a text.
;   HL  address of the text, which ends with 0
routine print_text
.next:                          ; not the .next of play_tune
    LD A,(HL)
    OR A
    RET Z
    RST rom_print_character
    INC HL
    JR .next
end

; Print a character several times, as compiled ZC would do it. All arguments
; are words here; the first byte argument would be in A.
;   HL  row
;   DE  column
;   BC  length, 1 to 255
;   on the stack: character
routine draw_row
    PUSH IX
    LD IX,0
    ADD IX,SP
    DEC SP                      ; room for the local variable
    LD (IX+RowFrame.left),C
    print_at L, E
.next:
    LD A,(IX+RowFrame.character)
    RST rom_print_character
    DEC (IX+RowFrame.left)
    JR NZ,.next
    LD SP,IX
    POP IX
    RET
end

; Add points to a number in memory.
;   HL  address of the number (by reference)
;   DE  points (by value)
routine add_points
    line "demo.zc", 12          ; written by the ZC compiler, for debugging
    LD A,(HL)
    ADD A,E
    LD (HL),A
    INC HL
    LD A,(HL)
    ADC A,D
    LD (HL),A
    line "demo.zc", 13
    RET
end

; Copy the ball to the screen.
routine draw_ball
    PUSH IX
    LD HL,ball
    LD DE,TILE_PLACE
    LD IXL,BALL_SIZE            ; undocumented: half of IX
.line:
    LD A,(HL)
    LD (DE),A
    INC HL
    INC D                       ; next line of the same character
    DEC IXL
    JR NZ,.line
    POP IX
    RET
end

; Give the stars their colours.
routine colour_row
    LD HL,colours
    LD DE,ATTRIBUTES + STAR_ROW * 32 + 4
    LD B,STAR_COUNT
.next:
    LD A,(HL)
    LD (DE),A
    INC DE
    INC L
    RES 3,L                     ; back to the start after 8 colours
    DJNZ .next
    RET
end

; Play all notes.
routine play_tune
    PUSH IX                     ; rom_beep changes it
    LD HL,tune
    LD B,NOTE_COUNT
.next:
    PUSH BC,HL                  ; two instructions: PUSH BC and PUSH HL
    LD C,(HL)
    INC HL
    LD B,(HL)
    INC HL
    LD E,(HL)
    INC HL
    LD D,(HL)
    LD H,B
    LD L,C
    CALL rom_beep
    POP HL,BC
    LD DE,sizeof(Note)
    ADD HL,DE
    DJNZ .next
    POP IX
    RET
end

; Left out of the program, because nothing uses it.
optional routine double_number
    ADD HL,HL
    RET
end

; ---- Code that runs at another address ---------------------------------

pulse_source:
relocate PULSE_ADDRESS
routine pulse
    LD B,50
.frame:
    HALT
    LD A,B
    AND 7
    OUT (ULA_PORT),A
    DJNZ .frame
    RET
end
end
const PULSE_SIZE = $ - pulse_source

; ---- Data --------------------------------------------------------------

title:      zero_text "ASSEMBLER DEMO \x7F 2026"    ; © in the Spectrum's set
; Other kinds of text, not used here:
            text "BYTES", 13                ; only the characters; also DB, DM
            counted_text "LENGTH FIRST"     ; the length in a byte before it
            marked_text "BIT 7"             ; the last character has bit 7 set

tune:
    note 440, 150
    note 554, 150
    note 659, 300
const NOTE_COUNT = ($ - tune) / sizeof(Note)

ball:       include_binary "ball.bin"       ; classic: INCBIN
const BALL_SIZE = $ - ball
assert BALL_SIZE == 8

align 16                        ; so that INC L cannot cross a page
colours:
repeat 8, index
    byte 0x40 | (7 - index) << 3 | index        ; bright; paper and ink differ
end
assert low(colours) & 15 == 0

strings                         ; string literals are stored here, each once

pad_to 0x83F0                   ; an address that must never change
version:    DB 1, 0
            DW main
