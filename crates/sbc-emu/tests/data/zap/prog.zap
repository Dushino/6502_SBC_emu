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
end
