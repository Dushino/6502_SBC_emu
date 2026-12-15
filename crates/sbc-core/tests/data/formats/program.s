; Test program for the file format tests (crates/sbc-core/tests/formats.rs).
; An Atari binary file with two segments, a repeated header and a run
; address segment, built like the programs for the reference machine.

        .import __MAIN_START__, __MAIN_LAST__
        .import __TABLE_START__, __TABLE_LAST__
        .export start, message, result, table

        .segment "EXEHDR"
        .word   $FFFF

        .segment "MAINHDR"
        .word   __MAIN_START__
        .word   __MAIN_LAST__ - 1

        .segment "CODE"
start:  lda     #$42
        sta     result
loop:   jmp     loop

        .segment "DATA"
message:
        .byte   "SBC"
result: .byte   0

        .segment "TABLEHDR"             ; second segment, header repeated
        .word   $FFFF
        .word   __TABLE_START__
        .word   __TABLE_LAST__ - 1

        .segment "TABLE"
table:  .byte   1, 2, 3, 4

        .segment "AUTOSTRT"             ; run address: ordinary data here
        .word   $02E0
        .word   $02E1
        .word   start
