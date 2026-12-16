; Test program of the 6530 RRIOT (manual check UI-16): the mask ROM of the
; chip "A" at $1C00-$1FFF; the CPU finds its vectors at $FFFA-$FFFF
; through the MIRROR of the configuration.
;
; The timer interrupts four times a second (244 x 1024 cycles at 1 MHz;
; PB7 is wired to IRQ); the handler counts in the RAM of the chip ($17C0)
; and shows the count on port A, then starts the timer again (which also
; clears the flag). Port B stays input; PB6 is a chip select.
;
; Built by build.sh into the 1 KB image riot.bin.

PA       = $1740
PADD     = $1741
PB       = $1742
PBDD     = $1743
TIMER    = $174F                ; write: divide by 1024, interrupt enabled
COUNT    = $17C0                ; in the RAM of the 6530
PERIOD   = 244

.segment "CODE"

reset:  sei
        cld
        ldx     #$FF
        txs
        stx     PADD            ; port A: outputs
        lda     #0
        sta     COUNT
        sta     PA
        lda     #PERIOD
        sta     TIMER
        cli
wait:   jmp     wait

irq:    pha
        inc     COUNT
        lda     COUNT
        sta     PA
        lda     #PERIOD         ; again; clears the flag
        sta     TIMER
        pla
nmi:    rti

.segment "VECTORS"
        .word   nmi, reset, irq
