//! Original summaries keyed only by front-end-classified tokens.
use super::*;
use lang198x_amos::syntax::SyntaxToken;
use std::borrow::Cow;

#[derive(Debug, PartialEq, Eq)]
pub struct Documentation {
    pub syntax: Cow<'static, str>,
    pub summary: Cow<'static, str>,
    pub applies_to: String,
    pub reference: &'static str,
}

const AMOS: &str = "AMOS Professional User Guide (Lang198x provenance: https://github.com/lang198x/amos/blob/a2f514e04ef7b44c5a5da30ed73fc05f2cbad31f/docs/provenance.md)";
const Z80: &str = "Zilog Z80 CPU User Manual, UM0080, instruction set";
const WDC: &str = "WDC, Programming the 65816, instruction reference";
const CA: &str = "ca65 Users Guide, control commands (https://cc65.github.io/doc/ca65.html)";

pub(crate) fn entry(profile: Profile, word: &str) -> Option<Documentation> {
    let key = word
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_uppercase();
    let (syntax, summary, reference) = match profile {
        Profile::AmosPro200 => match key.as_str() {
            "PRINT" => (
                "Print expression [; expression ...]",
                "Write values at the text cursor. A trailing semicolon keeps the cursor on the same line.",
                AMOS,
            ),
            "WAIT KEY" => ("Wait Key", "Pause until a key is pressed.", AMOS),
            "CLS" => (
                "Cls [colour]",
                "Clear the screen or a specified area.",
                AMOS,
            ),
            "END" => ("End", "Stop the program.", AMOS),
            _ => return None,
        },
        Profile::PasmoNext013 | Profile::SjasmPlus124 => match key.as_str() {
            "CALL" => (
                "CALL [condition,] address",
                "Push the return address and jump to the subroutine. A conditional call does this only when its flag condition holds.",
                "Zilog Z80 CPU User Manual, CALL nn and CALL cc, nn: https://www.zilog.com/docs/z80/um0080.pdf#page=294",
            ),
            "LD" => (
                "LD destination, source",
                "Copy the source value to the destination. Legal pairs depend on the addressing modes.",
                Z80,
            ),
            "JP" => (
                "JP [condition,] address",
                "Jump to an address, optionally when a flag condition holds.",
                Z80,
            ),
            "NOP" => (
                "NOP",
                "Advance to the next instruction without changing the flags.",
                Z80,
            ),
            "ORG" => (
                "ORG address",
                "Set the assembly origin for following code.",
                "Lang198x Z80 dialect profiles: https://github.com/lang198x/z80-asm/blob/aa6e760becddf1ff5a758f0b2cdc89a11f57b185/crates/z80-asm/src/profile.rs",
            ),
            _ => return None,
        },
        // Blitz has entries of its own, from its tables.
        Profile::AmiBlitz3150 | Profile::BlitzBasic210 => return None,
        Profile::Ca65(cpu) => match key.as_str() {
            "LDA" if cpu.is_mnemonic("lda") => (
                "LDA operand",
                "Load the accumulator. On 65816 the accumulator width affects immediate operands.",
                WDC,
            ),
            "STA" if cpu.is_mnemonic("sta") => {
                ("STA address", "Store the accumulator in memory.", WDC)
            }
            "JSL" if cpu == Cpu::Wdc65816 => (
                "JSL address",
                "Call a subroutine using a 24-bit address. Return with RTL.",
                WDC,
            ),
            ".BYTE" => (
                ".byte value [, value ...]",
                "Emit byte data at the current assembly position.",
                CA,
            ),
            ".SETCPU" => (
                ".setcpu \"cpu\"",
                "Select the instruction set for subsequent source.",
                CA,
            ),
            ".PUSHCPU" => (".pushcpu", "Save the current CPU selection.", CA),
            ".POPCPU" => (".popcpu", "Restore the saved CPU selection.", CA),
            _ => return None,
        },
    };
    let applies_to = match profile {
        Profile::AmosPro200 => {
            "AMOS Professional 2.00 (bounded checker, runtime unverified)".into()
        }
        Profile::PasmoNext013 => "PasmoNext 0.1.3".into(),
        Profile::SjasmPlus124 => "SjASMPlus 1.24.0".into(),
        Profile::AmiBlitz3150 => "AmiBlitz 3.15.0".into(),
        Profile::BlitzBasic210 => "Blitz Basic 2.10".into(),
        Profile::Ca65(cpu) => format!("ca65 2.19 / {}", cpu.name()),
    };
    Some(Documentation {
        syntax: syntax.into(),
        summary: summary.into(),
        applies_to,
        reference,
    })
}

pub(crate) fn record(
    out: &mut Findings,
    uri: &str,
    profile: Profile,
    token: &SyntaxToken,
    base: usize,
) {
    let word = token.text().trim_end();
    if let Some(value) = entry(profile, word) {
        let start = base + token.text_range().start().to_usize();
        out.hovers.push(Located {
            uri: uri.into(),
            bytes: start..start + word.len(),
            value,
        });
    }
}
