; All 151 documented opcodes of the NMOS 6502.
; One line per documented opcode, in opcode order, written as the
; emulator's disassembler shows it; the code starts at $1000. Built by
; build.sh; tests/disassembler.rs checks that disassembling the binary
; gives these lines again. ca65 2.19 does not know WAI and STP, so they
; are written as .byte with the expected text in the comment.

.setcpu "6502"
.org $1000

    BRK
    ORA ($44,X)
    ORA $44
    ASL $44
    PHP
    ORA #$44
    ASL A
    ORA $4455
    ASL $4455
    BPL $1023
    ORA ($44),Y
    ORA $44,X
    ASL $44,X
    CLC
    ORA $4455,Y
    ORA $4455,X
    ASL $4455,X
    JSR $4455
    AND ($44,X)
    BIT $44
    AND $44
    ROL $44
    PLP
    AND #$44
    ROL A
    BIT $4455
    AND $4455
    ROL $4455
    BMI $102D
    AND ($44),Y
    AND $44,X
    ROL $44,X
    SEC
    AND $4455,Y
    AND $4455,X
    ROL $4455,X
    RTI
    EOR ($44,X)
    EOR $44
    LSR $44
    PHA
    EOR #$44
    LSR A
    JMP $4455
    EOR $4455
    LSR $4455
    BVC $1073
    EOR ($44),Y
    EOR $44,X
    LSR $44,X
    CLI
    EOR $4455,Y
    EOR $4455,X
    LSR $4455,X
    RTS
    ADC ($44,X)
    ADC $44
    ROR $44
    PLA
    ADC #$44
    ROR A
    JMP ($4455)
    ADC $4455
    ROR $4455
    BVS $1079
    ADC ($44),Y
    ADC $44,X
    ROR $44,X
    SEI
    ADC $4455,Y
    ADC $4455,X
    ROR $4455,X
    STA ($44,X)
    STY $44
    STA $44
    STX $44
    DEY
    TXA
    STY $4455
    STA $4455
    STX $4455
    BCC $10BE
    STA ($44),Y
    STY $44,X
    STA $44,X
    STX $44,Y
    TYA
    STA $4455,Y
    TXS
    STA $4455,X
    LDY #$44
    LDA ($44,X)
    LDX #$44
    LDY $44
    LDA $44
    LDX $44
    TAY
    LDA #$44
    TAX
    LDY $4455
    LDA $4455
    LDX $4455
    BCS $10C9
    LDA ($44),Y
    LDY $44,X
    LDA $44,X
    LDX $44,Y
    CLV
    LDA $4455,Y
    TSX
    LDY $4455,X
    LDA $4455,X
    LDX $4455,Y
    CPY #$44
    CMP ($44,X)
    CPY $44
    CMP $44
    DEC $44
    INY
    CMP #$44
    DEX
    CPY $4455
    CMP $4455
    DEC $4455
    BNE $1118
    CMP ($44),Y
    CMP $44,X
    DEC $44,X
    CLD
    CMP $4455,Y
    CMP $4455,X
    DEC $4455,X
    CPX #$44
    SBC ($44,X)
    CPX $44
    SBC $44
    INC $44
    INX
    SBC #$44
    NOP
    CPX $4455
    SBC $4455
    INC $4455
    BEQ $1121
    SBC ($44),Y
    SBC $44,X
    INC $44,X
    SED
    SBC $4455,Y
    SBC $4455,X
    INC $4455,X
