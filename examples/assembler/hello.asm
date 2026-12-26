; Print a text with the original ROM.
org 0x8000

main:
    LD A,2              ; the upper screen
    CALL 0x1601         ; ROM: select where to print
    LD HL,message
.next:
    LD A,(HL)
    OR A                ; is it the 0 at the end?
    RET Z
    RST 0x10            ; ROM: print the character in A
    INC HL
    JR .next

message:
    zero_text "Hello!\n"
