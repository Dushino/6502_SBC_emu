; Test ROM for the end-to-end test of the Ex65C02SBC_G3 machine
; (crates/sbc-core/tests/g3_machine.rs). It sets the machine up the way the
; BIOS does and exercises every part of it:
;
; - bank switching: a marker in each of the 8 banks, read back;
; - VGA4: the font copied from ROM to itself, the screen cleared, a title;
; - VIA: timer 1 interrupts 100 times per second, counted in TICKS;
; - ACIA: 19200 baud 8N1, received bytes are put on screen row 1 and sent
;   back (echo), with a pause after each byte as the W65C51N needs.
;
; Built by build.sh into a 32 KiB image for $8000-$FFFF, like the BIOS.

.setcpu "65C02"

VIA          = $8000
VIA_T1CL     = VIA + 4
VIA_T1CH     = VIA + 5
VIA_ACR      = VIA + 11
VIA_IFR      = VIA + 13
VIA_IER      = VIA + 14

ACIA_DATA    = $8100
ACIA_STATUS  = $8101
ACIA_COMMAND = $8102
ACIA_CONTROL = $8103

MBANK        = $8200

VGA_TEXT     = $6800
VGA_FG       = $7000
VGA_BG       = $7800
VGA_FONT     = $F000

CPU_FREQ     = 6125000
TIMER        = CPU_FREQ / 100 - 2       ; VIA T1 free-run period is N + 2

SCREEN_FG    = $FE
SCREEN_BG    = $51
TITLE_FG     = $3F                      ; yellow
TITLE_BG     = $C0                      ; blue

; Variables in RAM BANK 0 ($4000-$7FFF), whichever bank is selected; as
; labels, they are in the label file for the test.
.segment "BSS"
TICKS:          .res 2                  ; 100 Hz tick counter
RX_HEAD:        .res 1                  ; written by the interrupt handler
RX_TAIL:        .res 1                  ; read by the main loop
CURSOR:         .res 1                  ; next column on screen row 1
BANK_RESULTS:   .res 9                  ; markers read from banks 0-7, then $4300
RX_BUF:         .res 256                ; received bytes

.segment "CODE"

reset:  sei
        cld
        ldx     #$FF
        txs

; Banks: write $B0 + n to $0300 of every bank n, then read them back.
        ldx     #7
@write: stx     MBANK
        txa
        ora     #$B0
        sta     $0300
        dex
        bpl     @write
        ldx     #0
@read:  stx     MBANK
        lda     $0300
        sta     BANK_RESULTS,x
        inx
        cpx     #8
        bne     @read
        lda     #3
        sta     MBANK
        lda     $4300                   ; RAM BANK 0: bank 0's $0300
        sta     BANK_RESULTS + 8
        stz     MBANK

        stz     TICKS
        stz     TICKS + 1
        stz     RX_HEAD
        stz     RX_TAIL
        stz     CURSOR

; VGA4: copy the font by reading the ROM and writing it back.
        ldx     #0
@font:
.repeat 8, page
        lda     VGA_FONT + page * $100,x
        sta     VGA_FONT + page * $100,x
.endrepeat
        inx
        bne     @font

; Clear the screen (the cells after 1199 are not shown).
        ldx     #0
@clear:
.repeat 5, page
        lda     #' '
        sta     VGA_TEXT + page * $100,x
        lda     #SCREEN_FG
        sta     VGA_FG + page * $100,x
        lda     #SCREEN_BG
        sta     VGA_BG + page * $100,x
.endrepeat
        inx
        bne     @clear

        ldx     #0
@title: lda     title,x
        beq     @titled
        sta     VGA_TEXT,x
        lda     #TITLE_FG
        sta     VGA_FG,x
        lda     #TITLE_BG
        sta     VGA_BG,x
        inx
        bra     @title
@titled:

; ACIA: 19200 baud, 8N1; DTR on, receiver interrupt on, transmitter on.
        sta     ACIA_STATUS             ; programmed reset
        lda     #$1F
        sta     ACIA_CONTROL
        lda     #$09
        sta     ACIA_COMMAND

; VIA: timer 1 free-run, 100 Hz interrupt.
        lda     #%01000000
        sta     VIA_ACR
        lda     #%11000000
        sta     VIA_IER
        lda     #<TIMER
        sta     VIA_T1CL
        lda     #>TIMER
        sta     VIA_T1CH
        cli

main:   .byte   $CB                     ; WAI (ca65 2.19 does not know it)
check:  ldx     RX_TAIL
        cpx     RX_HEAD
        beq     main
        lda     RX_BUF,x
        inc     RX_TAIL
        jsr     put_char
        jsr     acia_write
        bra     check

; Puts A on screen row 1 at the cursor.
put_char:
        ldx     CURSOR
        sta     VGA_TEXT + 40,x
        inc     CURSOR
        rts

; Sends A. The W65C51N's transmitter empty bit is always 1, so wait longer
; than one frame (3191 cycles at 19200 baud and 6.125 MHz) afterwards.
acia_write:
        sta     ACIA_DATA
        ldx     #5
@outer: ldy     #0
@inner: dey
        bne     @inner
        dex
        bne     @outer
        rts

irq:    pha
        phx
        lda     VIA_IFR
        bpl     @acia                   ; bit 7: the VIA requests
        lda     VIA_T1CL                ; acknowledge timer 1
        inc     TICKS
        bne     @acia
        inc     TICKS + 1
@acia:  lda     ACIA_STATUS             ; reading clears the interrupt bit
        and     #$08                    ; receiver data register full
        beq     @done
        lda     ACIA_DATA
        ldx     RX_HEAD
        sta     RX_BUF,x
        inc     RX_HEAD
@done:  plx
        pla
        rti

nmi:    rti

title:  .byte   "G3 TEST", 0

; A font that is easy to compute in the test: byte i is (i * 37 + 11) & $FF.
.segment "FONT"
.repeat 2048, index
        .byte   <(index * 37 + 11)
.endrepeat

.segment "VECTORS"
        .word   nmi, reset, irq
