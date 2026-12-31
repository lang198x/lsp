//! What each Z80 instruction and common directive does, in our own words.

const ZILOG: &str = "Zilog Z80 CPU User Manual, UM0080, instruction set";
const CALL: &str = "Zilog Z80 CPU User Manual, CALL nn and CALL cc, nn: https://www.zilog.com/docs/z80/um0080.pdf#page=294";
const YOUNG: &str = "The Undocumented Z80 Documented, Sean Young";
const PROFILES: &str = "Lang198x Z80 dialect profiles: https://github.com/lang198x/z80-asm/blob/aa6e760becddf1ff5a758f0b2cdc89a11f57b185/crates/z80-asm/src/profile.rs";

/// The form, what it does and where that comes from, for a word in capitals.
/// The Z80N's own instructions have no entries.
pub(crate) fn entry(word: &str) -> Option<(&'static str, &'static str, &'static str)> {
    let (syntax, summary) = match word {
        "ADC" => (
            "ADC destination, source",
            "Add the source and the carry flag to A or HL.",
        ),
        "ADD" => (
            "ADD destination, source",
            "Add the source to A, HL, IX or IY.",
        ),
        "AND" => (
            "AND value",
            "Keep only the bits of A that are also set in the value. Clears carry.",
        ),
        "BIT" => (
            "BIT bit, source",
            "Test one bit, from 0 to 7. The zero flag is set if the bit is 0.",
        ),
        "CCF" => ("CCF", "Invert the carry flag."),
        "CP" => (
            "CP value",
            "Compare A with the value by subtracting, without changing A. Zero is set if they are equal, and carry if A is smaller, taking both as unsigned.",
        ),
        "CPD" => (
            "CPD",
            "Compare A with the byte at HL, then decrement HL and BC. Zero is set on a match.",
        ),
        "CPDR" => ("CPDR", "Repeat CPD until it finds a match or BC reaches 0."),
        "CPI" => (
            "CPI",
            "Compare A with the byte at HL, then increment HL and decrement BC. Zero is set on a match.",
        ),
        "CPIR" => ("CPIR", "Repeat CPI until it finds a match or BC reaches 0."),
        "CPL" => ("CPL", "Invert every bit of A."),
        "DAA" => (
            "DAA",
            "Correct A after adding or subtracting binary-coded decimal numbers.",
        ),
        "DEC" => (
            "DEC destination",
            "Subtract 1. Carry never changes, and a register pair changes no flags at all.",
        ),
        "DI" => ("DI", "Disable maskable interrupts."),
        "DJNZ" => (
            "DJNZ address",
            "Decrement B, and jump if it is not 0. The address must be in relative range, from 126 bytes before to 129 after. No flags change.",
        ),
        "EI" => (
            "EI",
            "Enable maskable interrupts. None is accepted until the next instruction has finished.",
        ),
        "EX" => (
            "EX first, second",
            "Swap two values: DE and HL, AF and AF', or HL, IX or IY and the word at SP.",
        ),
        "EXX" => (
            "EXX",
            "Swap BC, DE and HL with the alternate registers BC', DE' and HL'.",
        ),
        "HALT" => ("HALT", "Wait for an interrupt or a reset."),
        "IM" => (
            "IM mode",
            "Choose interrupt mode 0, 1 or 2. Mode 1 calls $0038. Mode 2 calls an address from a table, whose high byte is in I.",
        ),
        "IN" => (
            "IN register, (port)",
            "Read a byte from a port. IN A,(n) changes no flags, and IN r,(C) updates sign, zero and parity.",
        ),
        "INC" => (
            "INC destination",
            "Add 1. Carry never changes, and a register pair changes no flags at all.",
        ),
        "IND" => (
            "IND",
            "Read a byte from port C into the byte at HL, then decrement HL and B.",
        ),
        "INDR" => ("INDR", "Repeat IND until B reaches 0."),
        "INI" => (
            "INI",
            "Read a byte from port C into the byte at HL, then increment HL and decrement B.",
        ),
        "INIR" => ("INIR", "Repeat INI until B reaches 0."),
        "JP" => (
            "JP [condition,] address",
            "Jump to an address, optionally when a flag condition holds.",
        ),
        "JR" => (
            "JR [condition,] address",
            "Jump to an address in relative range, from 126 bytes before to 129 after. The condition can be NZ, Z, NC or C.",
        ),
        "LD" => (
            "LD destination, source",
            "Copy the source value to the destination. Legal pairs depend on the addressing modes.",
        ),
        "LDD" => (
            "LDD",
            "Copy the byte at HL to DE, then decrement HL, DE and BC.",
        ),
        "LDDR" => (
            "LDDR",
            "Repeat LDD until BC reaches 0. If BC starts at 0, it copies 65,536 bytes.",
        ),
        "LDI" => (
            "LDI",
            "Copy the byte at HL to DE, then increment HL and DE, and decrement BC.",
        ),
        "LDIR" => (
            "LDIR",
            "Repeat LDI until BC reaches 0. If BC starts at 0, it copies 65,536 bytes.",
        ),
        "NEG" => ("NEG", "Subtract A from 0, which changes its sign."),
        "NOP" => (
            "NOP",
            "Advance to the next instruction without changing the flags.",
        ),
        "OR" => (
            "OR value",
            "Set the bits of A that are set in the value. Clears carry. OR A tests whether A is 0.",
        ),
        "OTDR" => ("OTDR", "Repeat OUTD until B reaches 0."),
        "OTIR" => ("OTIR", "Repeat OUTI until B reaches 0."),
        "OUT" => (
            "OUT (port), register",
            "Write a byte to a port. No flags change.",
        ),
        "OUTD" => (
            "OUTD",
            "Decrement B, write the byte at HL to port C, then decrement HL.",
        ),
        "OUTI" => (
            "OUTI",
            "Decrement B, write the byte at HL to port C, then increment HL.",
        ),
        "POP" => (
            "POP pair",
            "Take a register pair from the stack, and add 2 to SP.",
        ),
        "PUSH" => (
            "PUSH pair",
            "Subtract 2 from SP, and store a register pair there.",
        ),
        "RES" => (
            "RES bit, destination",
            "Clear one bit, from 0 to 7. No flags change.",
        ),
        "RET" => (
            "RET [condition]",
            "Return from a subroutine, optionally when a flag condition holds.",
        ),
        "RETI" => (
            "RETI",
            "Return from a maskable interrupt, and tell Z80 family devices that it is done. It does not enable interrupts.",
        ),
        "RETN" => (
            "RETN",
            "Return from a non-maskable interrupt, and restore whether interrupts were enabled before it.",
        ),
        "RL" => (
            "RL destination",
            "Rotate left through carry: carry goes into bit 0, and bit 7 into carry.",
        ),
        "RLA" => (
            "RLA",
            "Rotate A left through carry. Sign, zero and parity do not change.",
        ),
        "RLC" => (
            "RLC destination",
            "Rotate left: bit 7 goes into both bit 0 and carry.",
        ),
        "RLCA" => (
            "RLCA",
            "Rotate A left: bit 7 goes into both bit 0 and carry. Sign, zero and parity do not change.",
        ),
        "RLD" => (
            "RLD",
            "Rotate three hex digits left: the low digit of the byte at HL moves to its high digit, that one to the low digit of A, and that one to the low digit at HL.",
        ),
        "RR" => (
            "RR destination",
            "Rotate right through carry: carry goes into bit 7, and bit 0 into carry.",
        ),
        "RRA" => (
            "RRA",
            "Rotate A right through carry. Sign, zero and parity do not change.",
        ),
        "RRC" => (
            "RRC destination",
            "Rotate right: bit 0 goes into both bit 7 and carry.",
        ),
        "RRCA" => (
            "RRCA",
            "Rotate A right: bit 0 goes into both bit 7 and carry. Sign, zero and parity do not change.",
        ),
        "RRD" => (
            "RRD",
            "Rotate three hex digits right: the high digit of the byte at HL moves to its low digit, that one to the low digit of A, and that one to the high digit at HL.",
        ),
        "RST" => (
            "RST address",
            "Call $00, $08, $10, $18, $20, $28, $30 or $38 with a one-byte instruction.",
        ),
        "SBC" => (
            "SBC destination, source",
            "Subtract the source and the carry flag from A or HL.",
        ),
        "SCF" => ("SCF", "Set the carry flag."),
        "SET" => (
            "SET bit, destination",
            "Set one bit, from 0 to 7. No flags change.",
        ),
        "SLA" => (
            "SLA destination",
            "Shift left, which doubles the value: bit 0 becomes 0, and bit 7 goes into carry.",
        ),
        "SRA" => (
            "SRA destination",
            "Shift right and keep bit 7, which halves a signed value. Bit 0 goes into carry.",
        ),
        "SRL" => (
            "SRL destination",
            "Shift right, which halves an unsigned value: bit 7 becomes 0, and bit 0 goes into carry.",
        ),
        "SUB" => (
            "SUB value",
            "Subtract the value from A. Carry is set if A was smaller, taking both as unsigned.",
        ),
        "XOR" => (
            "XOR value",
            "Invert the bits of A that are set in the value. Clears carry. XOR A sets A to 0.",
        ),
        "CALL" => {
            return Some((
                "CALL [condition,] address",
                "Push the return address and jump to the subroutine. A conditional call does this only when its flag condition holds.",
                CALL,
            ));
        }
        "SLL" | "SLI" => {
            return Some((
                if word == "SLL" {
                    "SLL destination"
                } else {
                    "SLI destination"
                },
                "Shift left and set bit 0. Bit 7 goes into carry. Zilog does not document this instruction.",
                YOUNG,
            ));
        }
        _ => {
            let (syntax, summary) = match word {
                "ORG" => ("ORG address", "Set the assembly origin for following code."),
                "EQU" => ("name EQU value", "Give a name to a value."),
                "DB" => (
                    "DB value [, value ...]",
                    "Put bytes or text into the program.",
                ),
                "DEFB" => (
                    "DEFB value [, value ...]",
                    "Put bytes or text into the program.",
                ),
                "DEFM" => (
                    "DEFM text [, value ...]",
                    "Put text or bytes into the program.",
                ),
                "DW" => (
                    "DW value [, value ...]",
                    "Put 16-bit values into the program, low byte first.",
                ),
                "DEFW" => (
                    "DEFW value [, value ...]",
                    "Put 16-bit values into the program, low byte first.",
                ),
                "DS" => (
                    "DS count [, value]",
                    "Reserve a number of bytes, filled with 0 or a value.",
                ),
                "DEFS" => (
                    "DEFS count [, value]",
                    "Reserve a number of bytes, filled with 0 or a value.",
                ),
                "INCLUDE" => ("INCLUDE file", "Assemble another source file here."),
                "INCBIN" => (
                    "INCBIN file",
                    "Put the bytes of a file into the program unchanged.",
                ),
                _ => return None,
            };
            return Some((syntax, summary, PROFILES));
        }
    };
    Some((syntax, summary, ZILOG))
}

#[cfg(test)]
mod tests {
    use lang198x_z80_asm::Profile;

    /// SjASMPlus's own spellings and pseudo-instructions, and the Z80N's.
    const WITHOUT: &[&str] = &[
        "exa",
        "exd",
        "inf",
        "mulub",
        "muluw",
        "brlc",
        "bsla",
        "bsra",
        "bsrf",
        "bsrl",
        "ldirx",
        "ldix",
        "lddrx",
        "lddx",
        "ldpirx",
        "ldws",
        "mirror",
        "mul",
        "nextreg",
        "outinb",
        "pixelad",
        "pixeldn",
        "setae",
        "swapnib",
        "test",
        "ldirscale",
        "popx",
        "fillde",
        "exit",
        "break",
        "setbrk",
        "clrbrk",
    ];

    #[test]
    fn every_standard_instruction_has_help() {
        for profile in [Profile::PASMONEXT_0_1_3, Profile::SJASMPLUS_1_24_0] {
            let words: Vec<_> = profile.mnemonics().collect();
            assert!(words.len() > 60);
            for word in words {
                let entry = super::entry(&word.to_ascii_uppercase());
                assert_eq!(entry.is_none(), WITHOUT.contains(&word), "{word}");
                if let Some((syntax, summary, _)) = entry {
                    assert!(
                        syntax.to_ascii_lowercase().starts_with(word),
                        "{word}: {syntax}"
                    );
                    assert!(summary.ends_with('.'), "{word}");
                }
            }
        }
    }
}
