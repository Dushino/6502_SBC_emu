; Test ROM for the serial link tests (crates/sbc-host/tests/esp32.rs).
; Through the ACIA (19200 baud, 8N1, as the BIOS sets it) it sends two
; read-only queries of the ESP32 peripheral's system plane
; (~/src/Ex65C02SBC_G3/ESP32/comm_protocol.md), each after the previous
; answer, and stores every received byte in ANSWER:
;
;   1??S    -> SR                      (alive)
;   1??XRv  -> Xv<len><version>        (firmware version)
;
; Built by build.sh into a 4 KiB image for $F000-$FFFF.

.setcpu "65C02"

ACIA_DATA    = $8100
ACIA_STATUS  = $8101
ACIA_COMMAND = $8102
ACIA_CONTROL = $8103

.segment "BSS"
COUNT:  .res 1                          ; bytes received
WANTED: .res 1
ANSWER: .res 256                        ; the received bytes

.segment "CODE"

reset:  sei
        cld
        ldx     #$FF
        txs
        stz     COUNT
        sta     ACIA_STATUS             ; programmed reset
        lda     #$1F                    ; 19200 baud, 8N1
        sta     ACIA_CONTROL
        lda     #$0B                    ; DTR on, no receiver interrupt,
        sta     ACIA_COMMAND            ; transmitter on

        ldx     #0
        jsr     send                    ; 1??S
        lda     #2
        jsr     receive_until           ; SR
        jsr     send                    ; 1??XRv
@more:  jsr     poll                    ; Xv<len><version>
        bra     @more

; Sends the zero-terminated string at queries + X; X ends after the zero.
send:   lda     queries,x
        inx
        cmp     #0
        beq     @end
        jsr     acia_write
        bra     send
@end:   rts

; Stores received bytes until COUNT reaches A.
receive_until:
        sta     WANTED
@wait:  jsr     poll
        lda     COUNT
        cmp     WANTED
        bcc     @wait
        rts

; Stores a received byte, if there is one.
poll:   lda     ACIA_STATUS
        and     #$08                    ; receiver data register full
        beq     @none
        lda     ACIA_DATA
        phx
        ldx     COUNT
        sta     ANSWER,x
        inc     COUNT
        plx
@none:  rts

; Sends A, then waits longer than one frame (the W65C51N's transmitter
; empty bit is always 1).
acia_write:
        sta     ACIA_DATA
        phx
        ldx     #5
@outer: ldy     #0
@inner: dey
        bne     @inner
        dex
        bne     @outer
        plx
        rts

nmi:
irq:    rti

queries:
        .byte   "1??S", 0
        .byte   "1??XRv", 0

.segment "VECTORS"
        .word   nmi, reset, irq
