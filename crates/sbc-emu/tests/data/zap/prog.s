; Written by hand in the manner of zapc for the tests of the .zap level
; (crates/sbc-emu/tests/data/zap/README.md): before the code of each line
; of prog.zap a comment with its path and line. The path does not exist:
; the emulator then finds prog.zap by its name next to this file.
.setcpu "65C02"
.FEATURE dollar_in_identifiers

.segment "ZEROPAGE"
_COUNTER:       .res 1
_COPY:          .res 1
_VAL:           .res 1

.segment "CODE"

; ---------------------------------------------------------------------------
; -- Procedure INIT --
_INIT:
; /nowhere/zap/prog.zap 5:     counter = 0
	STZ _COUNTER
	RTS

; ---------------------------------------------------------------------------
; -- Procedure MAIN --
_MAIN:
	LDX #$FF
	TXS
; /nowhere/zap/prog.zap 9:     Init()
	JSR _INIT
; /nowhere/zap/prog.zap 10:     while 1
__ZAP_while_body_1:
; /nowhere/zap/prog.zap 11:         counter += 1
	INC _COUNTER
; /nowhere/zap/prog.zap 12:         Twice()
	JSR _TWICE
	BRA __ZAP_while_body_1

; ---------------------------------------------------------------------------
; -- Procedure TWICE --
_TWICE:
; /nowhere/zap/prog.zap 16:     counter += 2
	INC _COUNTER
	INC _COUNTER
; /nowhere/zap/prog.zap 17:     Store(counter)
	LDA _COUNTER
	JMP _STORE

; ---------------------------------------------------------------------------
; /nowhere/zap/prog.zap 22: proc Store(byte val)
; -- Procedure STORE --
_STORE:
_STORE$VAL      = _VAL
	STA _STORE$VAL
; /nowhere/zap/prog.zap 23:     copy = val
	LDA _STORE$VAL
	STA _COPY
; ASM_BLOCK_BEGIN
	lda #$55
	jsr $E000
; ASM_BLOCK_END
	.segment "CODE"
	RTS

.segment "VECTORS"
	.word _MAIN, _MAIN, _MAIN
