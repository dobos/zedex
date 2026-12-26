; Print several texts in different colours, with the original ROM.
; Shows sections, routines, structures, conditions and assertions.

extern rom_open_channel = 0x1601 (A channel) changes AF, BC, DE, HL
extern rom_print = 0x0010 (A character) changes AF

const UPPER_SCREEN = 2
const CONTROL_INK = 16          ; print this, then the number of a colour
const SHOW_COUNT = 1            ; 0 leaves out the last line

section code, start = 0x8000, size = 0x0200
section variables, start = 0x9000, size = 0x0010, reserve

section variables
printed:    space 1             ; how many messages were printed

struct Message
    colour: byte
    text:   word                ; address of a text that ends with 0
end

section code

routine main
    PUSH IX
    LD A,UPPER_SCREEN
    CALL rom_open_channel
    XOR A
    LD (printed),A
    LD IX,messages
    LD B,MESSAGE_COUNT
.next:
    PUSH BC
    CALL print_message
    LD DE,sizeof(Message)
    ADD IX,DE
    POP BC
    DJNZ .next

if SHOW_COUNT
    LD A,(printed)
    ADD A,'0'
    RST rom_print
end
    POP IX
    RET
end

; Print a message in its colour, and count it.
routine print_message (IX message) changes AF, HL
    LD A,CONTROL_INK
    RST rom_print
    LD A,(IX+Message.colour)
    RST rom_print
    LD L,(IX+Message.text)
    LD H,(IX+Message.text+1)
    CALL print_text
    LD HL,printed
    INC (HL)
    RET
end

; Print a text that ends with 0.
routine print_text (HL text) changes AF, HL
.next:
    LD A,(HL)
    OR A
    RET Z
    RST rom_print
    INC HL
    JR .next
end

messages:
    byte 1
    word first
    byte 2
    word second
    byte 4
    word third
const MESSAGE_COUNT = ($ - messages) / sizeof(Message)
assert MESSAGE_COUNT < 10       ; the count is printed as one digit

first:  .asciz "Blue\n"
second: .asciz "Red\n"
third:  .asciz "Green\n"
