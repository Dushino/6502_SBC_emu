; Test program of the seven-segment display (manual check UI-15): eight
; digits on the VIA at $8000 - segments PA0-PA7 (high = lit), digits
; through a 3-to-8 decoder on PB0-PB2 - show `6502 -SbC.`; one digit on
; PORT_OUT $8301 shows the low four bits of the switches in hex.
;
; The switches of PORT_IN $8300 change the scanning:
;   bit 0: slow - each digit 16 ms instead of 0.25 ms (the display flickers)
;   bit 1: ghosts - the segments of a digit are written while the digit
;          before is still selected
;   bit 2: uneven - digit 0 is selected four times as long as the others
;
; Built by build.sh into a 4 KiB image for $F000-$FFFF (clock 1 MHz).

VIA_ORB  = $8000
VIA_ORA  = $8001
VIA_DDRB = $8002
VIA_DDRA = $8003
PORT_IN  = $8300
PORT_OUT = $8301

COUNT    = $10                  ; quarters of a millisecond per step
LEFT     = $11

.segment "CODE"

reset:  sei
        cld
        ldx     #$FF
        txs
        stx     VIA_DDRA        ; ports A and B are outputs
        stx     VIA_DDRB
scan:   ldx     #0
digit:  lda     PORT_IN
        and     #$02
        beq     @clean
        lda     TEXT,x          ; ghosts: the segments first, then the digit
        sta     VIA_ORA
        stx     VIA_ORB
        jmp     @static
@clean: lda     #0              ; dark, the digit, then its segments
        sta     VIA_ORA
        stx     VIA_ORB
        lda     TEXT,x
        sta     VIA_ORA
@static:
        lda     PORT_IN         ; the digit on PORT_OUT
        and     #$0F
        tay
        lda     HEX,y
        sta     PORT_OUT
        ldy     #1              ; how long: 1, or 4 for digit 0 if uneven
        lda     PORT_IN
        and     #$04
        beq     @wait
        cpx     #0
        bne     @wait
        ldy     #4
@wait:  jsr     delay
        inx
        cpx     #8
        bne     digit
        beq     scan

; Waits Y times 0.25 ms, or Y times 16 ms with switch bit 0.
delay:  lda     #1
        sta     COUNT
        lda     PORT_IN
        and     #$01
        beq     @each
        lda     #64
        sta     COUNT
@each:  lda     COUNT
        sta     LEFT
@quarter:
        jsr     quarter
        dec     LEFT
        bne     @quarter
        dey
        bne     @each
        rts

; About 250 cycles.
quarter:
        lda     #34
@loop:  sec
        sbc     #1
        bne     @loop
        rts

interrupt:
        rti

.segment "RODATA"

; `6502 -SbC.` (bit 0: segment a, bit 7: dp)
TEXT:   .byte   $7D, $6D, $3F, $5B, $40, $6D, $7C, $B9
; 0-9, A-F
HEX:    .byte   $3F, $06, $5B, $4F, $66, $6D, $7D, $07
        .byte   $7F, $6F, $77, $7C, $39, $5E, $79, $71

.segment "VECTORS"
        .word   interrupt, reset, interrupt
