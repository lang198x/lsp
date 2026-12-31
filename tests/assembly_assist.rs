//! Completion in Z80 and ca65 source from Rust, with `|` for the caret.
use lang198x_analysis::*;

const PASMO: Profile = Profile::PasmoNext013;
const SJASM: Profile = Profile::SjasmPlus124;
const CA65: Profile = Profile::Ca65(Cpu::Mos6502);

fn complete(profile: Profile, marked: &str) -> Vec<Completion> {
    let caret = marked.find('|').expect("a caret");
    let text = marked.replacen('|', "", 1);
    let source = Source {
        uri: "file:///a.asm",
        text: &text,
        revision: 4,
        language: "asm",
    };
    inspect_with_outline(&source, profile, &[]).completions(&source, caret)
}
fn labels(profile: Profile, marked: &str) -> Vec<String> {
    complete(profile, marked)
        .into_iter()
        .map(|c| c.label)
        .collect()
}
fn of(profile: Profile, kind: CompletionKind, marked: &str) -> Vec<String> {
    let found = complete(profile, marked).into_iter();
    found.filter(|c| c.kind == kind).map(|c| c.label).collect()
}
/// The text after choosing `label`.
fn accept(profile: Profile, marked: &str, label: &str) -> String {
    let found = complete(profile, marked);
    let item = found
        .iter()
        .find(|c| c.label == label)
        .unwrap_or_else(|| panic!("no {label} in {marked:?}"));
    let mut text = marked.replacen('|', "", 1);
    text.replace_range(item.replace.clone(), &item.label);
    text
}

#[test]
fn accepted_text_replaces_what_was_typed() {
    for (profile, before, label, after) in [
        (PASMO, "  ldi|", "ldir", "  ldir"),
        (PASMO, "go: LDI|", "LDIR", "go: LDIR"),
        (PASMO, "  ld|i ; é🦀", "ldir", "  ldir ; é🦀"),
        (
            PASMO,
            "score equ 5\n ld a,(Sc|)",
            "score",
            "score equ 5\n ld a,(score)",
        ),
        (SJASM, "  xor a : inc|", "incbin", "  xor a : incbin"),
        (SJASM, "  .inc|", ".incbin", "  .incbin"),
        (CA65, "  .by|", ".byte", "  .byte"),
        (CA65, "\r\n  LD|\r\n", "LDA", "\r\n  LDA\r\n"),
        (
            CA65,
            "@next: inx\n  bne @|",
            "@next",
            "@next: inx\n  bne @next",
        ),
        (
            CA65,
            "ptr = 2\n  lda (pt|),y",
            "ptr",
            "ptr = 2\n  lda (ptr),y",
        ),
        (CA65, "ptr = 2\n  lda #<p|", "ptr", "ptr = 2\n  lda #<ptr"),
        (CA65, "  .word .siz|", ".sizeof", "  .word .sizeof"),
    ] {
        assert_eq!(accept(profile, before, label), after, "{before}");
    }
}

#[test]
fn only_what_the_dialect_knows() {
    let has =
        |profile, marked: &str, label: &str| labels(profile, marked).iter().any(|l| l == label);
    assert!(has(SJASM, "  save|", "savetap"));
    assert!(!has(PASMO, "  save|", "savetap"));
    // PasmoNext takes an instruction in the first column. SjASMPlus reads a label.
    assert!(has(PASMO, "ld|", "ld"));
    assert_eq!(labels(SJASM, "ld|"), [""; 0]);
    // PasmoNext has one statement on a line.
    assert_eq!(labels(PASMO, "  xor a : in|"), [""; 0]);
    assert!(!has(CA65, "  js|", "jsl"));
    assert!(has(Profile::Ca65(Cpu::Wdc65816), "  js|", "jsl"));
    // Words that ca65 has only inside a value.
    assert!(!has(CA65, "  .siz|", ".sizeof"));
    assert!(!has(CA65, "  .word .by|", ".byte"));
}

#[test]
fn nothing_where_a_word_does_not_fit() {
    for quiet in [
        "  ; l|",
        "  db \"l|",
        "  db \"l|\"",
        "  ld a,12|",
        "  ld a,#f|",
        "  ld a,$f|",
        "  ld a,5 |",
        "  macro l|",
    ] {
        assert_eq!(labels(PASMO, quiet), [""; 0], "{quiet}");
        assert_eq!(labels(SJASM, quiet), [""; 0], "{quiet}");
    }
    for quiet in [
        "  ; l|",
        "  .byte \"l|",
        "  lda #12|",
        "  lda #$f|",
        "  .proc l|",
        "  lda #5 |",
    ] {
        assert_eq!(labels(CA65, quiet), [""; 0], "{quiet}");
    }
}

#[test]
fn operands_suit_the_instruction() {
    use CompletionKind::{Condition, Label, Register};
    let text = |line: &str| format!("near:\n {line}\n");
    assert_eq!(of(PASMO, Condition, &text("jr n|")), ["nz", "nc"]);
    assert_eq!(of(PASMO, Label, &text("jr n|")), ["near"]);
    assert_eq!(of(PASMO, Register, &text("jp h|")), [""; 0]);
    assert_eq!(of(PASMO, Condition, &text("jp nz,n|")), [""; 0]);
    assert_eq!(of(PASMO, Label, &text("ret n|")), [""; 0]);
    assert_eq!(of(PASMO, Register, &text("ld h|")), ["h", "hl"]);
    assert_eq!(of(PASMO, Register, &text("db h|")), [""; 0]);
    assert_eq!(of(CA65, Register, &text("lda near,|")), ["x", "y"]);
    assert_eq!(of(CA65, Register, &text("lda |")), [""; 0]);
    assert_eq!(of(CA65, Register, &text("lda (near),|")), ["y"]);
    assert_eq!(of(CA65, Register, &text(".byte 1,|")), [""; 0]);
}

#[test]
fn names_follow_their_scope() {
    use CompletionKind::{Label, Macro};
    // SjASMPlus's local labels belong to the label before them.
    let text = |a: &str, b: &str| {
        format!(
            "one:\n.go:\n {a}\ntwo:\n.stop:\n {b}\n module m\nthree:\n endmodule\n macro fill\nfour:\n endm\n"
        )
    };
    assert_eq!(of(SJASM, Label, &text("jr |", "")), [".go", "one", "two"]);
    assert_eq!(of(SJASM, Label, &text("", "jr |")), [".stop", "one", "two"]);
    assert_eq!(of(SJASM, Macro, &text("fi|", "")), ["fill"]);
    assert_eq!(of(PASMO, Macro, "fill macro a\n endm\n fi|"), ["fill"]);
    assert_eq!(
        of(SJASM, Label, "one:\n module m\nthree:\n jr |\n endmodule\n"),
        ["one", "three"]
    );
    assert_eq!(
        of(PASMO, Label, " proc\ninner:\n endp\nouter:\n jr |"),
        ["outer"]
    );

    let text = |a: &str, b: &str| {
        format!(
            ".import gone, zed:zp\n.proc main\n@go: nop\nin: {a}\n.endproc\n@on: {b}\n.macro fill p\n.endmacro\n"
        )
    };
    assert_eq!(
        of(CA65, Label, &text("jmp |", "")),
        ["gone", "in", "main", "zed"]
    );
    assert_eq!(
        of(CA65, Label, &text("", "jmp |")),
        ["@on", "gone", "main", "zed"]
    );
    assert_eq!(
        of(
            CA65,
            Label,
            "in: nop\n.scope\n@go: nop\nup: nop\n jmp |\n.endscope"
        ),
        ["in", "up"]
    );
    assert_eq!(of(CA65, Macro, &text("", "fi|")), ["fill"]);
    // An enum's names are only out in the open if it has no name of its own.
    let text = ".enum\nred\n.endenum\n.enum paint\nblue\n.endenum\n@go: nop\nsize = 5\n lda |";
    assert_eq!(of(CA65, Label, text), ["@go", "red", "size"]);
    // The word at the caret does not suggest itself, and a rename shows at once.
    assert_eq!(
        of(CA65, Label, "loot: jmp lo|\nloot2: nop"),
        ["loot", "loot2"]
    );
    assert_eq!(labels(CA65, "loot|:"), [""; 0]);
}

#[test]
fn the_ca65_cpu_in_force_decides() {
    let has = |marked: &str| labels(CA65, marked).iter().any(|l| l == "jsl");
    assert!(has(".setcpu \"65816\"\n js|"));
    assert!(has(".pushcpu\n.p816\n js|\n.popcpu"));
    assert!(!has(".pushcpu\n.p816\n.popcpu\n js|"));
    // The expander stops at an include that it cannot read.
    assert!(has(".include \"snes.inc\"\n.p816\n nop\n js|"));
    assert!(!has(".include \"nes.inc\"\n nop\n js|"));
}

#[test]
fn any_caret_in_broken_source_is_safe() {
    let text = ".proc É\n lda #\"🦀\n.macro (,,\n@x: : ld a,('\r\n.endproc .endproc\n db \"\n.setcpu\n 'x\n.";
    for profile in [PASMO, SJASM, CA65] {
        let source = Source {
            uri: "a",
            text,
            revision: 1,
            language: "asm",
        };
        let analysis = inspect_with_outline(&source, profile, &[]);
        for at in 0..=text.len() + 1 {
            for item in analysis.completions(&source, at) {
                assert!(item.replace.start <= at && at <= item.replace.end);
                assert!(!text[item.replace].contains(['\r', '\n']));
            }
        }
    }
}
