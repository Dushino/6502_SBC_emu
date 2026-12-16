; All 212 opcodes of the WDC 65C02.
; One line per documented opcode, in opcode order, written as the
; emulator's disassembler shows it; the code starts at $1000. Built by
; build.sh; tests/disassembler.rs checks that disassembling the binary
; gives these lines again. ca65 2.19 does not know WAI and STP, so they
; are written as .byte with the expected text in the comment.

.setcpu "65C02"
.org $1000

    BRK
    ORA ($44,X)
    TSB $44
    ORA $44
    ASL $44
    RMB0 $44
    PHP
    ORA #$44
    ASL A
    TSB $4455
    ORA $4455
    ASL $4455
    BBR0 $44,$100B
    BPL $102D
    ORA ($44),Y
    ORA ($44)
    TRB $44
    ORA $44,X
    ASL $44,X
    RMB1 $44
    CLC
    ORA $4455,Y
    INC A
    TRB $4455
    ORA $4455,X
    ASL $4455,X
    BBR1 $44,$102A
    JSR $4455
    AND ($44,X)
    BIT $44
    AND $44
    ROL $44
    RMB2 $44
    PLP
    AND #$44
    ROL A
    BIT $4455
    AND $4455
    ROL $4455
    BBR2 $44,$1047
    BMI $1049
    AND ($44),Y
    AND ($44)
    BIT $44,X
    AND $44,X
    ROL $44,X
    RMB3 $44
    SEC
    AND $4455,Y
    DEC A
    BIT $4455,X
    AND $4455,X
    ROL $4455,X
    BBR3 $44,$1066
    RTI
    EOR ($44,X)
    EOR $44
    LSR $44
    RMB4 $44
    PHA
    EOR #$44
    LSR A
    JMP $4455
    EOR $4455
    LSR $4455
    BBR4 $44,$107F
    BVC $10A1
    EOR ($44),Y
    EOR ($44)
    EOR $44,X
    LSR $44,X
    RMB5 $44
    CLI
    EOR $4455,Y
    PHY
    EOR $4455,X
    LSR $4455,X
    BBR5 $44,$1099
    RTS
    ADC ($44,X)
    STZ $44
    ADC $44
    ROR $44
    RMB6 $44
    PLA
    ADC #$44
    ROR A
    JMP ($4455)
    ADC $4455
    ROR $4455
    BBR6 $44,$10B4
    BVS $10B6
    ADC ($44),Y
    ADC ($44)
    STZ $44,X
    ADC $44,X
    ROR $44,X
    RMB7 $44
    SEI
    ADC $4455,Y
    PLY
    JMP ($4455,X)
    ADC $4455,X
    ROR $4455,X
    BBR7 $44,$10D3
    BRA $10F5
    STA ($44,X)
    STY $44
    STA $44
    STX $44
    SMB0 $44
    DEY
    BIT #$44
    TXA
    STY $4455
    STA $4455
    STX $4455
    BBS0 $44,$110F
    BCC $1111
    STA ($44),Y
    STA ($44)
    STY $44,X
    STA $44,X
    STX $44,Y
    SMB1 $44
    TYA
    STA $4455,Y
    TXS
    STZ $4455
    STA $4455,X
    STZ $4455,X
    BBS1 $44,$112E
    LDY #$44
    LDA ($44,X)
    LDX #$44
    LDY $44
    LDA $44
    LDX $44
    SMB2 $44
    TAY
    LDA #$44
    TAX
    LDY $4455
    LDA $4455
    LDX $4455
    BBS2 $44,$114C
    BCS $112E
    LDA ($44),Y
    LDA ($44)
    LDY $44,X
    LDA $44,X
    LDX $44,Y
    SMB3 $44
    CLV
    LDA $4455,Y
    TSX
    LDY $4455,X
    LDA $4455,X
    LDX $4455,Y
    BBS3 $44,$116B
    CPY #$44
    CMP ($44,X)
    CPY $44
    CMP $44
    DEC $44
    SMB4 $44
    INY
    CMP #$44
    DEX
    .byte $CB          ; WAI
    CPY $4455
    CMP $4455
    DEC $4455
    BBS4 $44,$1188
    BNE $118A
    CMP ($44),Y
    CMP ($44)
    CMP $44,X
    DEC $44,X
    SMB5 $44
    CLD
    CMP $4455,Y
    PHX
    .byte $DB          ; STP
    CMP $4455,X
    DEC $4455,X
    BBS5 $44,$11A3
    CPX #$44
    SBC ($44,X)
    CPX $44
    SBC $44
    INC $44
    SMB6 $44
    INX
    SBC #$44
    NOP
    CPX $4455
    SBC $4455
    INC $4455
    BBS6 $44,$11BF
    BEQ $11A1
    SBC ($44),Y
    SBC ($44)
    SBC $44,X
    INC $44,X
    SMB7 $44
    SED
    SBC $4455,Y
    PLX
    SBC $4455,X
    INC $4455,X
    BBS7 $44,$11D9
