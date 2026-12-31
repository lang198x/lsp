//! Signature help in Z80 and ca65 source from Rust, with `|` for the caret.
use lang198x_analysis::*;

const PASMO: Profile = Profile::PasmoNext013;
const SJASM: Profile = Profile::SjasmPlus124;
const CA65: Profile = Profile::Ca65(Cpu::Mos6502);
const WIDE: Profile = Profile::Ca65(Cpu::Wdc65816);

fn at(profile: Profile, text: &str, caret: usize) -> Option<SignatureHelp> {
    let source = Source {
        uri: "file:///a.asm",
        text,
        revision: 4,
        language: "asm",
    };
    inspect_with_outline(&source, profile, &[]).signature_help(&source, caret)
}
/// The active form, with its active operand in angle brackets.
fn help(profile: Profile, marked: &str) -> Option<String> {
    let caret = marked.find('¦').expect("a caret");
    let help = at(profile, &marked.replacen('¦', "", 1), caret)?;
    let form = &help.signatures[help.active_signature];
    let value = form.parameters[help.active_parameter].clone();
    let mut label = form.label.clone();
    label.insert(value.end, '>');
    label.insert(value.start, '<');
    Some(label)
}

#[test]
fn z80_help_follows_the_operands() {
    const LOTS: &str =
        "register | IXH | IXL | IYH | IYL | (HL) | (IX+offset) | (IY+offset) | value";
    for (marked, expected) in [
        (" jr ¦", "JR <address>"),
        (" jr nz¦", "JR <NZ | Z | NC | C>, address"),
        (" jr nz,¦", "JR NZ | Z | NC | C, <address>"),
        (" jr ¦nz,loop", "JR <NZ | Z | NC | C>, address"),
        ("go: call loop¦", "CALL <address>"),
        (
            " bit 7,(iy-3¦",
            "BIT bit, <register | (HL) | (IX+offset) | (IY+offset)>",
        ),
        (
            " ld (hl),¦",
            "LD (HL) | (IX+offset) | (IY+offset), <register | value>",
        ),
        (
            " ld (score),¦",
            "LD (address), <A | BC | DE | HL | IX | IY | SP>",
        ),
        (
            " ld h,¦",
            "LD H | L, <register | (HL) | (IX+offset) | (IY+offset) | value>",
        ),
        (
            " ld  SP , ¦ ; top",
            "LD SP, <HL | IX | IY | (address) | value>",
        ),
        (" ex af,¦", "EX AF, <AF'>"),
        (" jp (ix)¦", "JP <(HL) | (IX) | (IY) | address>"),
        (" out (c),¦", "OUT (C), <register>"),
        (
            " rst ¦",
            "RST <$00 | $08 | $10 | $18 | $20 | $28 | $30 | $38>",
        ),
        // Brackets around part of a value do not make it an address.
        (" cp (1+2)*3¦", &format!("CP <{LOTS}>")),
        (" cp \",\"¦", &format!("CP <{LOTS}>")),
    ] {
        for profile in [PASMO, SJASM] {
            assert_eq!(help(profile, marked).as_deref(), Some(expected), "{marked}");
        }
    }
    // SjASMPlus has its own spellings, and a second statement on a line.
    for (marked, expected) in [
        (" ld a,1 : out (c),¦", "OUT (C), <register>"),
        (
            " ld hx,¦",
            "LD IXH | IXL, <A | B | C | D | E | IXH | IXL | value>",
        ),
        (" ex [sp],¦", "EX (SP), <HL | IX | IY>"),
    ] {
        assert_eq!(help(SJASM, marked).as_deref(), Some(expected), "{marked}");
    }
    assert_eq!(
        help(PASMO, " nextreg 7,¦").as_deref(),
        Some("NEXTREG value, <A | value>")
    );
}

#[test]
fn ca65_help_follows_the_cpu() {
    for (profile, marked, expected) in [
        (CA65, " lda ¦", "LDA #<value>"),
        (CA65, " lda #¦", "LDA #<value>"),
        (CA65, " lda screen¦", "LDA <address>"),
        (CA65, " lda screen,¦", "LDA address, <X>"),
        (CA65, " lda screen,y¦", "LDA address, <Y>"),
        (CA65, " lda ¦screen,y", "LDA <address>, Y"),
        (CA65, " lda z:4,x¦", "LDA address, <X>"),
        (CA65, " lda (ptr,¦", "LDA (address, <X>)"),
        (CA65, " lda (ptr),¦", "LDA (address), <Y>"),
        (CA65, " lda (¦ptr),y", "LDA (<address>), Y"),
        (CA65, " jmp (vector¦", "JMP (<address>)"),
        (CA65, "loop: bne ¦", "BNE <address>"),
        // The comma is part of the value.
        (CA65, " lda #.max(1,¦", "LDA #<value>"),
        (WIDE, " lda (3,s),¦", "LDA (offset, S), <Y>"),
        (WIDE, " mvn 1,¦", "MVN source, <destination>"),
        (
            CA65,
            ".setcpu \"65816\"\n lda [ptr],¦",
            "LDA [address], <Y>",
        ),
        (
            Profile::Ca65(Cpu::Sweet16),
            " set r3,¦",
            "SET register, <value>",
        ),
        (
            Profile::Ca65(Cpu::M740),
            " ldm 4,¦",
            "LDM address, #<value>",
        ),
    ] {
        assert_eq!(help(profile, marked).as_deref(), Some(expected), "{marked}");
    }
    assert_eq!(help(CA65, " lda [ptr],¦"), None);
    assert_eq!(
        help(CA65, ".setcpu \"65816\"\n.setcpu \"6502\"\n lda (3,s¦"),
        None
    );
}

#[test]
fn there_is_no_help_when_nothing_fits() {
    for marked in [
        " l¦d a,1",
        " ld¦",
        "¦ ld a,1",
        " ldir ¦",
        " ld a,1 ; x,¦",
        " ld a,1\n¦",
        " push bc,¦",
        " ld ix,hl,¦",
        " ex hl,¦",
        " db 1,¦",
        "; ld a,¦",
        " wipe a,¦",
    ] {
        for profile in [PASMO, SJASM] {
            assert_eq!(help(profile, marked), None, "{marked}");
        }
    }
    for marked in [
        " rts ¦",
        " lda #1,¦",
        " lda 1 ; x,¦",
        " sta #¦",
        ".byte 1,¦",
        " ldx 4,x¦",
    ] {
        assert_eq!(help(CA65, marked), None, "{marked}");
    }
}

#[test]
fn help_has_the_same_text_as_hover() {
    let text = " cp 5";
    let found = at(PASMO, text, 4).unwrap();
    assert!(
        found
            .documentation
            .unwrap()
            .summary
            .starts_with("Compare A")
    );
}

#[test]
fn any_caret_in_broken_source_is_safe() {
    let text =
        " ld é🦀,(((\n lda ((,),#,x\r\n ld ,,,\n jr nz,\"é\n set r,r @r99 # [\n ld (ix+é),) : ld";
    for profile in [PASMO, SJASM, CA65, WIDE, Profile::Ca65(Cpu::Sweet16)] {
        for caret in 0..=text.len() + 1 {
            if let Some(found) = at(profile, text, caret) {
                let form = &found.signatures[found.active_signature];
                assert!(
                    form.label
                        .get(form.parameters[found.active_parameter].clone())
                        .is_some()
                );
            }
        }
    }
}
