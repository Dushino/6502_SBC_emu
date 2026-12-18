; A test program in Zap, the language of zapc: prog.s is written by hand
; as zapc writes it (crates/sbc-emu/tests/data/zap/README.md).

proc Init()
    counter = 0
end

proc main()
    Init()
    while 1
        counter += 1
        Twice()
end

proc Twice()
    counter += 2
    Store(counter)
end

; Its parameter is stored before its first line; the block asm has no
; comments of zapc and calls a routine without a source (nosrc.bin).
proc Store(byte val)
    copy = val
    asm
        lda #$55
        jsr $E000
    end
end
