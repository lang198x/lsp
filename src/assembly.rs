//! Completion for Z80 and ca65 source, from a position in one snapshot.
//!
//! The front ends decide what fits. The text before the word that is being typed
//! goes to the parser again with a known instruction or name in the word's place,
//! and the tree says whether it was read as one.
use crate::adapters::bytes;
use crate::assist::{Completion, CompletionKind};
use crate::{Analysis, Profile};
use lang198x_amos::syntax::{SyntaxElement, SyntaxKind, SyntaxNode, SyntaxToken};
use lang198x_ca65::{self as ca, Cpu};
use lang198x_z80_asm as z80;
use std::collections::HashSet;
use std::ops::Range;
use std::sync::LazyLock;

/// Not a word of any dialect.
const NAME: &str = "zq";

/// ca65's commands that can start a statement, and those that can start a value.
static CONTROL: LazyLock<(Vec<&str>, Vec<&str>)> = LazyLock::new(|| {
    let is_clean = |text: String| {
        ca::parse(&text, ca::Profile::CA65_2_19_6502)
            .is_ok_and(|parsed| parsed.diagnostics().is_empty())
    };
    let starts = |word: &str| {
        let text = format!(" {word}");
        ca::parse(&text, ca::Profile::CA65_2_19_6502).is_ok_and(|parsed| {
            let mut elements = parsed.tree().root().descendants();
            elements.any(|e| {
                e.into_node()
                    .is_some_and(|n| n.kind() == ca::kinds::COMMAND)
            })
        })
    };
    let (statements, others): (Vec<_>, Vec<_>) = ca::CONTROL_COMMANDS
        .iter()
        .copied()
        .partition(|word| starts(word));
    let values = others
        .into_iter()
        .filter(|word| {
            [
                "",
                "(1)",
                "(zq)",
                "(1,1)",
                "({zq},{zq})",
                "(\"a\")",
                "(\"a\",0)",
            ]
            .iter()
            .any(|rest| is_clean(format!(" .word {word}{rest}")))
        })
        .collect();
    (statements, values)
});

#[derive(Clone, Copy)]
pub(crate) enum Language {
    Z80(&'static z80::Profile),
    Ca65(Cpu),
}

#[derive(Debug, PartialEq, Eq)]
enum Place {
    Statement,
    /// A value, or an operand of the instruction, counted from 0.
    Operand(Option<(String, usize)>),
}

impl Language {
    pub(crate) fn root(self, text: &str) -> Option<SyntaxNode> {
        match self {
            Self::Z80(profile) => Some(z80::parse(text, *profile).ok()?.tree().root()),
            Self::Ca65(cpu) => {
                let profile = ca::Profile::CA65_2_19_6502.with_cpu(cpu);
                Some(ca::parse(text, profile).ok()?.tree().root())
            }
        }
    }

    /// The token that `word` becomes after `before`.
    fn probe(self, before: &str, word: &str) -> Option<SyntaxToken> {
        self.root(&format!("{before}{word}"))?
            .descendants()
            .filter_map(SyntaxElement::into_token)
            .find(|t| bytes(t.text_range()).start == before.len() && t.text() == word)
    }

    fn place(self, before: &str) -> Option<Place> {
        let (instruction, instructions, name, comma) = match self {
            Self::Z80(_) => (
                "ld",
                z80::kinds::INSTRUCTION,
                z80::kinds::NAME_REF,
                z80::kinds::COMMA,
            ),
            Self::Ca65(cpu) => (
                cpu.mnemonics()[0],
                ca::kinds::INSTRUCTION,
                ca::kinds::NAME_REF,
                ca::kinds::COMMA,
            ),
        };
        if let Some(token) = self.probe(before, instruction)
            && token.parent().kind() == instructions
        {
            return Some(Place::Statement);
        }
        let token = self.probe(before, NAME)?;
        if token.parent().kind() != name {
            return None;
        }
        let statement = token.ancestors().find(|node| node.kind() == instructions);
        if let Some(statement) = statement {
            let mut tokens = statement
                .children()
                .filter_map(SyntaxElement::into_token)
                .filter(|t| bytes(t.text_range()).start < before.len());
            let mnemonic = tokens.next()?.text().to_ascii_lowercase();
            let commas = tokens.filter(|t| t.kind() == comma).count();
            return Some(Place::Operand(Some((mnemonic, commas))));
        }
        let defines = matches!(self, Self::Z80(_))
            && token.ancestors().any(|node| {
                node.kind() == z80::kinds::DIRECTIVE
                    && node
                        .children()
                        .find_map(SyntaxElement::into_token)
                        .is_some_and(|word| {
                            ["MACRO", "MODULE", "STRUCT", "DEFINE", "UNDEFINE"]
                                .contains(&keyword(word.text()).as_str())
                        })
            });
        (!defines).then_some(Place::Operand(None))
    }
}

/// A directive's name, in upper case and without the dot that SjASMPlus allows.
fn keyword(word: &str) -> String {
    word.trim_start_matches('.').to_ascii_uppercase()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LabelKind {
    Label,
    Macro,
}

struct Label {
    text: String,
    bytes: Range<usize>,
    kind: LabelKind,
    /// The macros, modules, procedures and scopes around it, from the outside in.
    regions: Vec<usize>,
    /// For a local label, how many ordinary labels come before it.
    local: Option<usize>,
}

/// One statement, and the label before it.
struct Line {
    start: usize,
    label: Option<(String, Range<usize>)>,
    /// The name that it gives a value to, without being a label.
    value: Option<(String, Range<usize>)>,
    keyword: String,
    /// The names after the keyword.
    names: Vec<(String, Range<usize>)>,
}

fn names_after(
    node: &SyntaxNode,
    name: impl Fn(&SyntaxToken) -> bool,
) -> Vec<(String, Range<usize>)> {
    let mut before = None;
    let mut found = Vec::new();
    for token in node.descendants().filter_map(SyntaxElement::into_token) {
        let text = token.text().to_owned();
        // `zp` in `.import counter:zp` is a size.
        if name(&token) && before.is_some() && before.as_deref() != Some(":") {
            found.push((text.clone(), bytes(token.text_range())));
        }
        before = Some(text);
    }
    found
}

fn lines(language: Language, text: &str) -> Vec<Line> {
    let Some(root) = language.root(text) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    match language {
        Language::Z80(_) => {
            use z80::ast::{SourceFile, Statement, View};
            let Some(file) = SourceFile::cast(root) else {
                return found;
            };
            for line in file.lines() {
                let start = bytes(line.syntax().text_range()).start;
                let label = line.label().and_then(|label| label.name());
                let mut label = label.map(|t| (t.text().to_owned(), bytes(t.text_range())));
                for statement in line.statements() {
                    if let Statement::Directive(directive) = statement {
                        found.push(Line {
                            start,
                            label: label.take(),
                            value: None,
                            keyword: directive
                                .keyword()
                                .map_or(String::new(), |t| keyword(t.text())),
                            names: names_after(directive.syntax(), |t| {
                                t.kind() == z80::kinds::IDENT
                            }),
                        });
                    }
                }
                found.push(Line {
                    start,
                    label,
                    value: None,
                    keyword: String::new(),
                    names: Vec::new(),
                });
            }
        }
        Language::Ca65(_) => {
            use ca::ast::{SourceFile, Statement, View};
            let Some(file) = SourceFile::cast(root) else {
                return found;
            };
            for line in file.lines() {
                let label = line.label().and_then(|label| label.name());
                let named = |n: ca::ast::Name| (n.text(), bytes(n.syntax().text_range()));
                let label = label.map(named);
                let mut value = None;
                let (keyword, names) = match line.statement() {
                    Some(Statement::Assignment(assignment)) => {
                        value = assignment.name().map(named);
                        (String::new(), Vec::new())
                    }
                    Some(Statement::Member(member)) => {
                        value = member.name().map(named);
                        (String::new(), Vec::new())
                    }
                    Some(Statement::Command(command)) => (
                        command.word().map_or(String::new(), |t| keyword(t.text())),
                        names_after(command.syntax(), |t| t.kind() == ca::kinds::IDENT),
                    ),
                    _ => (String::new(), Vec::new()),
                };
                found.push(Line {
                    start: bytes(line.syntax().text_range()).start,
                    label,
                    value,
                    keyword,
                    names,
                });
            }
        }
    }
    found
}

/// Stands for a region whose names can be used from outside.
const OPEN: usize = 0;

/// Finds the labels and macros that a statement at `at` can use.
///
/// A name from inside a macro, module, procedure or scope is only for the rest of
/// it. Some of those can be reached from outside, but not by their name alone.
fn visible(language: Language, text: &str, at: usize) -> Vec<Label> {
    let (local, opens, closes): (_, &[&str], &[&str]) = match language {
        Language::Z80(dialect) if *dialect == z80::Profile::SJASMPLUS_1_24_0 => (
            Some('.'),
            &["MACRO", "MODULE", "STRUCT", "DUP", "REPT"],
            &["ENDM", "ENDMODULE", "ENDS", "EDUP", "ENDR"],
        ),
        Language::Z80(_) => (
            None,
            &["MACRO", "PROC", "REPT", "IRP", "IRPC"],
            &["ENDM", "ENDP"],
        ),
        Language::Ca65(_) => (
            Some('@'),
            &[
                "MAC", "MACRO", "PROC", "SCOPE", "STRUCT", "UNION", "ENUM", "REPEAT",
            ],
            &[
                "ENDMAC",
                "ENDMACRO",
                "ENDPROC",
                "ENDSCOPE",
                "ENDSTRUCT",
                "ENDUNION",
                "ENDENUM",
                "ENDREP",
                "ENDREPEAT",
            ],
        ),
    };
    let is_z80 = matches!(language, Language::Z80(_));
    let mut labels: Vec<Label> = Vec::new();
    let mut regions = Vec::new();
    let mut here = Vec::new();
    let (mut opened, mut ordinary, mut ordinary_here) = (0, 0, 0);
    for line in lines(language, text) {
        let is_macro = matches!(line.keyword.as_str(), "MACRO" | "MAC");
        if line.start <= at {
            here.clone_from(&regions);
        }
        let is_unnamed_enum = line.keyword == "ENUM" && line.names.is_empty();
        let mut names = line.names.into_iter();
        // Only a label ends the reach of the local labels before it.
        let is_ordinary = |name: &str| !local.is_some_and(|mark| name.starts_with(mark));
        if let Some((name, bytes)) = &line.label
            && is_ordinary(name)
        {
            ordinary += 1;
            ordinary_here += usize::from(bytes.start < at);
        }
        let mut found = Vec::new();
        if is_macro && is_z80 && line.label.is_some() {
            found.extend(line.label.map(|name| (name, LabelKind::Macro)));
        } else {
            found.extend(line.label.map(|name| (name, LabelKind::Label)));
            found.extend(line.value.map(|name| (name, LabelKind::Label)));
            match line.keyword.as_str() {
                _ if is_macro => found.extend(names.next().map(|name| (name, LabelKind::Macro))),
                "PROC" if !is_z80 => {
                    found.extend(names.next().map(|name| (name, LabelKind::Label)));
                }
                "IMPORT" | "IMPORTZP" | "GLOBAL" | "GLOBALZP" if !is_z80 => {
                    found.extend(names.map(|name| (name, LabelKind::Label)));
                }
                _ => {}
            }
        }
        // The names in an enum without a name belong to what is around it.
        let around: Vec<_> = regions.iter().copied().filter(|id| *id != OPEN).collect();
        labels.extend(found.into_iter().map(|((text, bytes), kind)| Label {
            local: (!is_ordinary(&text)).then_some(ordinary),
            text,
            bytes,
            kind,
            regions: around.clone(),
        }));
        if opens.contains(&line.keyword.as_str()) {
            opened += 1;
            regions.push(if is_unnamed_enum { OPEN } else { opened });
        } else if closes.contains(&line.keyword.as_str()) {
            regions.pop();
        }
    }
    here.retain(|id| *id != OPEN);
    labels.retain(|label| {
        here.starts_with(&label.regions)
            && label
                .local
                .is_none_or(|before| before == ordinary_here && label.regions == here)
            && !(label.bytes.start <= at && at <= label.bytes.end)
    });
    labels
}

/// The CPU that ca65 has at `at`. The expander says, up to where it had to stop.
/// From there on, the commands that change it are read as they come.
fn cpu_at(analysis: &Analysis, profile: Cpu, text: &str, at: usize) -> Cpu {
    let known = &analysis.findings.active_cpus;
    if let Some(cpu) = analysis.cpu_at(at) {
        return cpu;
    }
    let last = known.iter().rfind(|line| line.bytes.start <= at);
    let (from, mut cpu) = last.map_or((0, profile), |line| (line.bytes.start, line.value));
    let mut saved = Vec::new();
    for line in text[from..at].lines() {
        let line = line.split(';').next().unwrap_or_default().trim();
        let mut words = line.split_whitespace();
        let word = words.next().unwrap_or_default().to_ascii_lowercase();
        match word.as_str() {
            ".pushcpu" => saved.push(cpu),
            ".popcpu" => cpu = saved.pop().unwrap_or(cpu),
            ".setcpu" => {
                let name = words.next().unwrap_or_default().trim_matches('"');
                cpu = Cpu::named(&name.to_ascii_lowercase()).unwrap_or(cpu);
            }
            _ => cpu = Cpu::chosen_by(&word).unwrap_or(cpu),
        }
    }
    cpu
}

fn in_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '@' | '\'')
}

/// How to read assembly source at a byte, and the profile for its CPU there.
pub(crate) fn language_at(
    analysis: &Analysis,
    text: &str,
    at: usize,
) -> Option<(Language, Profile)> {
    match analysis.profile {
        Profile::AmosPro200 | Profile::AmiBlitz3150 | Profile::BlitzBasic210 => None,
        Profile::PasmoNext013 => Some((
            Language::Z80(&z80::Profile::PASMONEXT_0_1_3),
            analysis.profile,
        )),
        Profile::SjasmPlus124 => Some((
            Language::Z80(&z80::Profile::SJASMPLUS_1_24_0),
            analysis.profile,
        )),
        Profile::Ca65(cpu) => {
            let cpu = cpu_at(analysis, cpu, text, at);
            Some((Language::Ca65(cpu), Profile::Ca65(cpu)))
        }
    }
}

pub(crate) fn completions(analysis: &Analysis, text: &str, at: usize) -> Vec<Completion> {
    let Some((language, profile)) = language_at(analysis, text, at) else {
        return Vec::new();
    };
    let line = text[..at].rfind(['\n', '\r']).map_or(0, |found| found + 1);
    let before = text[line..at].trim_end_matches(in_word);
    let start = line + before.len();
    let typed = &text[start..at];
    let Some(place) = language
        .place(before)
        .filter(|_| !typed.starts_with(|c: char| c.is_ascii_digit() || c == '\''))
    else {
        return Vec::new();
    };
    let more = text[at..].len() - text[at..].trim_start_matches(in_word).len();
    let replace = start..at + if typed.is_empty() { 0 } else { more };
    let shout = typed.contains(|c: char| c.is_ascii_uppercase())
        && !typed.contains(|c: char| c.is_ascii_lowercase());

    let mut found = Vec::new();
    let mut seen = HashSet::new();
    let mut offer = |label: String, kind| {
        let fits = label
            .get(..typed.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(typed));
        if fits && seen.insert(label.clone()) {
            let documentation =
                crate::hover::entry(profile, &label).filter(|_| kind == CompletionKind::Command);
            found.push(Completion {
                label,
                kind,
                replace: replace.clone(),
                detail: None,
                documentation,
            });
        }
    };
    let cased = |word: &str| {
        if shout {
            word.to_ascii_uppercase()
        } else {
            word.to_ascii_lowercase()
        }
    };
    let mut labels = visible(language, text, at);
    labels.sort_by_cached_key(|label| (label.text.to_ascii_uppercase(), label.bytes.start));
    let mut named = |kind, as_kind| {
        for label in labels.iter().filter(|label| label.kind == kind) {
            offer(label.text.clone(), as_kind);
        }
    };
    match place {
        Place::Statement => {
            named(LabelKind::Macro, CompletionKind::Macro);
            let mut words: Vec<String> = match language {
                Language::Z80(dialect) => {
                    let directives = dialect
                        .directives()
                        .filter(|word| word.starts_with(|c: char| c.is_ascii_alphabetic()));
                    // SjASMPlus takes a dot before any directive.
                    let dot = typed.starts_with('.') && analysis.profile == Profile::SjasmPlus124;
                    let directives = directives.map(|word| {
                        if dot {
                            format!(".{word}")
                        } else {
                            word.to_owned()
                        }
                    });
                    dialect
                        .mnemonics()
                        .map(str::to_owned)
                        .chain(directives)
                        .collect()
                }
                Language::Ca65(cpu) => {
                    let words = cpu.mnemonics().iter().chain(&CONTROL.0);
                    words.map(|word| (*word).to_owned()).collect()
                }
            };
            words.sort_by_cached_key(|word| word.to_ascii_uppercase());
            for word in words {
                offer(cased(&word), CompletionKind::Command);
            }
        }
        Place::Operand(instruction) => {
            let (mnemonic, index) = instruction
                .as_ref()
                .map_or(("", 0), |(mnemonic, index)| (mnemonic.as_str(), *index));
            match language {
                Language::Z80(dialect) => {
                    let jumps = matches!(mnemonic, "call" | "jp" | "jr" | "ret");
                    if mnemonic != "ret" {
                        named(LabelKind::Label, CompletionKind::Label);
                    }
                    if jumps && index == 0 {
                        for word in dialect.conditions() {
                            if mnemonic != "jr" || matches!(*word, "nz" | "z" | "nc" | "c") {
                                offer(cased(word), CompletionKind::Condition);
                            }
                        }
                    } else if !jumps && !matches!(mnemonic, "" | "djnz" | "rst") {
                        for word in dialect.registers() {
                            offer(cased(word), CompletionKind::Register);
                        }
                    }
                }
                Language::Ca65(cpu) => {
                    named(LabelKind::Label, CompletionKind::Label);
                    // `a` alone is an operand of its own, and rarely worth offering.
                    for word in cpu.registers().iter().filter(|word| **word != "A") {
                        let token = language.probe(before, word);
                        if token.is_some_and(|t| {
                            t.kind() == ca::kinds::REGISTER
                                && t.parent().kind() != SyntaxKind::ERROR
                        }) {
                            offer(cased(word), CompletionKind::Register);
                        }
                    }
                    for word in &CONTROL.1 {
                        offer(cased(word), CompletionKind::Function);
                    }
                }
            }
        }
    }
    found
}
