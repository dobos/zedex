; Print a text with the original ROM.
include "basic48.inc"       ; names in the ROM, such as CHAN_OPEN

org 0x8000

main:
    LD A,2              ; the upper screen
    CALL CHAN_OPEN      ; ROM: select where to print
    LD HL,message
.next:
    LD A,(HL)
    OR A                ; is it the 0 at the end?
    RET Z
    RST PRINT_A_1       ; ROM: print the character in A
    INC HL
    JR .next

message:
    zero_text "Hello!\n"
