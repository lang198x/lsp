//! Signature help for Z80 and ca65 instructions.
//!
//! What an instruction accepts comes from `isa198x`, and what is being typed from
//! the front end's tree. If they do not agree, there is no help.
use crate::Analysis;
use crate::adapters::bytes;
use crate::assembly::{Language, language_at};
use crate::assist::{SignatureHelp, SignatureInformation};
use isa198x::InstructionSet;
use lang198x_amos::syntax::{SyntaxElement, SyntaxKind, SyntaxNode};
use lang198x_ca65::{self as ca, Cpu};
use lang198x_z80_asm as z80;

/// One way to write an instruction's operands.
#[derive(Debug)]
struct Form<T> {
    information: SignatureInformation,
    operands: T,
}

pub(crate) fn signature_help(analysis: &Analysis, text: &str, at: usize) -> Option<SignatureHelp> {
    let (language, profile) = language_at(analysis, text, at)?;
    let start = text[..at].rfind(['\n', '\r']).map_or(0, |found| found + 1);
    let end = text[at..]
        .find(['\n', '\r'])
        .map_or(text.len(), |found| at + found);
    let at = at - start;
    let root = language.root(&text[start..end])?;
    let kind = match language {
        Language::Z80(_) => z80::kinds::INSTRUCTION,
        Language::Ca65(_) => ca::kinds::INSTRUCTION,
    };
    let mnemonic = |node: &SyntaxNode| node.children().find_map(SyntaxElement::into_token);
    let instruction = root
        .descendants()
        .filter_map(SyntaxElement::into_node)
        .filter(|node| {
            node.kind() == kind
                && mnemonic(node).is_some_and(|word| bytes(word.text_range()).end < at)
        })
        .last()?;
    // Past a comment, a separator or something that the front end cannot read.
    let is_over = root
        .descendants()
        .filter_map(SyntaxElement::into_token)
        .any(|token| {
            let token_at = bytes(token.text_range()).start;
            token_at >= bytes(instruction.text_range()).end
                && token_at < at
                && !token.text().trim().is_empty()
        });
    if is_over {
        return None;
    }
    let word = mnemonic(&instruction)?.text().to_ascii_uppercase();
    let (signatures, active_signature, active_parameter) = match language {
        Language::Z80(dialect) => z80_help(*dialect, &word, &instruction, at),
        Language::Ca65(cpu) => ca65_help(cpu, &word, &instruction, at),
    }?;
    Some(SignatureHelp {
        signatures,
        active_signature,
        active_parameter,
        documentation: crate::hover::entry(profile, &word),
    })
}

/// The modes of an instruction in some sets, without repeats.
fn modes(sets: &[&'static InstructionSet], word: &str) -> Vec<&'static str> {
    let mut found = Vec::new();
    for instruction in sets.iter().flat_map(|set| set.instructions) {
        if instruction.mnemonic.eq_ignore_ascii_case(word) {
            for form in instruction.forms {
                if !found.contains(&form.mode) {
                    found.push(form.mode);
                }
            }
        }
    }
    found
}

// Z80 ------------------------------------------------------------------------

const BYTES: &[&str] = &["A", "B", "C", "D", "E", "H", "L"];
const BITS: &[&str] = &["0", "1", "2", "3", "4", "5", "6", "7"];

fn z80_forms(profile: z80::Profile, word: &str) -> Vec<Form<Vec<Vec<&'static str>>>> {
    // Not every program is for a Spectrum Next, so its forms of an instruction that
    // the Z80 has too are left out. PasmoNext takes nothing after `mul`.
    let is_next = word != "MUL"
        && !isa198x::z80::SET.has_mnemonic(word)
        && profile
            .mnemonics()
            .any(|one| one.eq_ignore_ascii_case(word));
    let sets: &[_] = if is_next {
        &[&isa198x::z80::NEXT]
    } else {
        &[&isa198x::z80::SET]
    };
    // Put together the first operands that take the same second ones.
    let mut firsts: Vec<(&str, Vec<&str>)> = Vec::new();
    let mut alone = Vec::new();
    for mode in modes(sets, word) {
        match mode.split_once(',') {
            _ if mode.is_empty() => {}
            None => alone.push(mode),
            Some((first, second)) => match firsts.iter_mut().find(|(found, _)| *found == first) {
                Some((_, seconds)) => seconds.push(second),
                None => firsts.push((first, vec![second])),
            },
        }
    }
    let mut groups: Vec<Vec<Vec<&str>>> = Vec::new();
    if !alone.is_empty() {
        groups.push(vec![alone]);
    }
    for (first, mut seconds) in firsts {
        seconds.sort_unstable();
        match groups
            .iter_mut()
            .find(|group| group.get(1) == Some(&seconds))
        {
            Some(group) => group[0].push(first),
            None => groups.push(vec![vec![first], seconds]),
        }
    }
    groups
        .into_iter()
        .map(|operands| {
            let names = operands.iter().map(|operand| z80_operand(word, operand));
            Form {
                information: describe(word, names),
                operands,
            }
        })
        .collect()
}

fn describe(word: &str, names: impl Iterator<Item = String>) -> SignatureInformation {
    let mut label = word.to_owned();
    let mut parameters = Vec::new();
    for (index, name) in names.enumerate() {
        label += if index == 0 { " " } else { ", " };
        let start = label.len();
        label += &name;
        parameters.push(start..label.len());
    }
    SignatureInformation { label, parameters }
}

/// Everything that one operand can be, with the registers first and values last.
fn z80_operand(word: &str, operand: &[&str]) -> String {
    let mut left = operand.to_vec();
    let mut names = Vec::new();
    for (all, name) in [(BYTES, "register"), (BITS, "bit")] {
        if all.iter().all(|one| left.contains(one)) {
            left.retain(|one| !all.contains(one));
            names.push(name.to_owned());
        }
    }
    left.sort_by_key(|one| match *one {
        "n" | "nn" | "e" => 3,
        "(n)" | "(nn)" => 2,
        _ if one.starts_with('(') => 1,
        _ => 0,
    });
    let jumps = matches!(word, "JP" | "CALL");
    names.extend(left.into_iter().map(|one| match one {
        "e" => "address".to_owned(),
        "nn" if jumps => "address".to_owned(),
        "n" | "nn" => "value".to_owned(),
        "(n)" => "(port)".to_owned(),
        "(nn)" => "(address)".to_owned(),
        "(IX+d)" => "(IX+offset)".to_owned(),
        "(IY+d)" => "(IY+offset)".to_owned(),
        _ if word == "RST" => format!("${one}"),
        _ => one.to_owned(),
    }));
    names.dedup();
    names.join(" | ")
}

/// What one typed operand is.
enum Typed {
    Nothing,
    /// A register, a condition, or one of them in brackets, as `isa198x` has it.
    Name(String),
    /// `(ix)`, which can also be `(ix+0)`.
    Index(&'static str),
    Value,
    Address,
}

impl Typed {
    fn read(operand: &SyntaxNode, dialect: z80::Profile) -> Self {
        let text: String = operand.text().split_whitespace().collect();
        let mut name = text
            .replace('[', "(")
            .replace(']', ")")
            .to_ascii_uppercase();
        if name.is_empty() {
            return Self::Nothing;
        }
        let is_indirect = operand
            .children()
            .filter_map(SyntaxElement::into_node)
            .any(|node| node.kind() == z80::kinds::INDIRECT);
        let inside = name.trim_matches(['(', ')']).to_owned();
        let is_known = |name: &str| {
            let words = dialect.registers().iter().chain(dialect.conditions());
            words
                .into_iter()
                .any(|word| word.eq_ignore_ascii_case(name))
        };
        if is_indirect {
            for index in ["IX", "IY"] {
                if inside == index {
                    return Self::Index(if index == "IX" { "(IX+d)" } else { "(IY+d)" });
                }
                if inside
                    .strip_prefix(index)
                    .is_some_and(|rest| rest.starts_with(['+', '-']))
                {
                    return Self::Name(format!("({index}+d)"));
                }
            }
            return if is_known(&inside) {
                Self::Name(format!("({inside})"))
            } else {
                Self::Address
            };
        }
        if !is_known(&name) {
            return Self::Value;
        }
        for (other, usual) in [("XH", "IXH"), ("XL", "IXL"), ("YH", "IYH"), ("YL", "IYL")] {
            let turned = [&other[1..], &other[..1]].concat();
            if name == other || name == turned {
                name = usual.to_owned();
            }
        }
        Self::Name(name)
    }

    fn fits(&self, one: &str) -> bool {
        match self {
            Self::Nothing => true,
            Self::Name(name) => name == one,
            Self::Index(index) => *index == one || index.replace("+d", "") == one,
            Self::Value => {
                matches!(one, "n" | "nn" | "e") || one.starts_with(|c: char| c.is_ascii_digit())
            }
            Self::Address => matches!(one, "(n)" | "(nn)"),
        }
    }
}

type Help = (Vec<SignatureInformation>, usize, usize);

fn z80_help(dialect: z80::Profile, word: &str, node: &SyntaxNode, at: usize) -> Option<Help> {
    let forms = z80_forms(dialect, word);
    let index = node
        .children()
        .filter_map(SyntaxElement::into_token)
        .filter(|token| token.kind() == z80::kinds::COMMA && bytes(token.text_range()).end <= at)
        .count();
    let typed: Vec<_> = node
        .children()
        .filter_map(SyntaxElement::into_node)
        .filter(|node| node.kind() == z80::kinds::OPERAND)
        .map(|operand| Typed::read(&operand, dialect))
        .collect();
    let fits = |form: &Form<Vec<Vec<&str>>>, index: usize| {
        let (Some(typed), Some(operand)) = (typed.get(index), form.operands.get(index)) else {
            return typed.get(index).is_none();
        };
        operand.iter().any(|one| typed.fits(one))
    };
    // What is before the caret must fit. Of those, prefer a form that everything
    // fits, and then one that the operand at the caret does.
    let active = (0..forms.len())
        .filter(|form| {
            let form = &forms[*form];
            form.operands.len() > index && (0..index).all(|before| fits(form, before))
        })
        .min_by_key(|form| {
            let form = &forms[*form];
            let count = typed.len().max(form.operands.len());
            (!(0..count).all(|one| fits(form, one)), !fits(form, index))
        })?;
    let signatures = forms.into_iter().map(|form| form.information).collect();
    Some((signatures, active, index))
}

// ca65 -----------------------------------------------------------------------

/// How ca65 writes each of `isa198x`'s modes, in the order to show them. A name in
/// angle brackets is a value in lower case, and itself in capitals.
const TEMPLATES: &[(&str, &[&str])] = &[
    ("#<value>", &["immediate", "immediate16", "signature"]),
    ("<A>", &["accumulator"]),
    (
        "<address>",
        &["zeropage", "absolute", "long", "relative", "relative16"],
    ),
    ("<address>, <X>", &["zeropage,x", "absolute,x", "long,x"]),
    ("<address>, <Y>", &["zeropage,y", "absolute,y"]),
    ("(<address>)", &["(indirect)", "indirect"]),
    ("(<address>, <X>)", &["(indirect,x)", "(absolute,x)"]),
    ("(<address>), <Y>", &["(indirect),y"]),
    ("(<address>), <Z>", &["(indirect),z"]),
    ("[<address>]", &["[indirect]", "[absolute]"]),
    ("[<address>], <Y>", &["[indirect],y"]),
    ("[<address>], <Z>", &["[indirect],z"]),
    ("<offset>, <S>", &["stack,s"]),
    ("(<offset>, <S>), <Y>", &["(stack,s),y"]),
    ("(<offset>, <SP>), <Y>", &["(stack-indirect),y"]),
    ("<A>, <target>", &["accumulator,relative"]),
    ("<address>, <target>", &["zeropage,relative"]),
    ("<source>, <destination>", &["block-move"]),
    ("<source>, <destination>, <length>", &["block"]),
    (
        "#<value>, <address>",
        &["immediate,zeropage", "immediate,absolute"],
    ),
    (
        "#<value>, <address>, <X>",
        &["immediate,zeropage,x", "immediate,absolute,x"],
    ),
];

/// The instruction sets that a CPU uses.
fn ca65_sets(cpu: Cpu) -> Vec<&'static InstructionSet> {
    let own = match cpu {
        Cpu::Nmos6502X => &isa198x::nmos6502_undocumented::SET,
        Cpu::Dtv6502 => &isa198x::c64dtv2::CA65_SET,
        Cpu::Mos65sc02 => &isa198x::mos65c02::SET,
        Cpu::Mos65c02 => &isa198x::mos65c02::ROCKWELL_SET,
        Cpu::Wdc65c02 => &isa198x::mos65c02::WDC_SET,
        Cpu::Csg65ce02 => &isa198x::csg65ce02::SET,
        Cpu::Csg4510 => &isa198x::csg65ce02::CSG4502_SET,
        Cpu::HuC6280 => &isa198x::huc6280::SET,
        Cpu::Wdc65816 => &isa198x::mos65816::SET,
        Cpu::Mega45gs02 => &isa198x::mega45gs02::SET,
        Cpu::M740 => &isa198x::m740::SET,
        Cpu::Sweet16 => return vec![&isa198x::sweet16::SET],
        _ => return vec![&isa198x::mos6502::SET],
    };
    vec![&isa198x::mos6502::SET, own]
}

/// `r0` to `r15` as one register.
fn ca65_template(mode: &str) -> Option<&'static str> {
    let is_register = |text: &str| {
        text.strip_prefix('r')
            .is_some_and(|number| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
    };
    if is_register(mode) {
        return Some("<register>");
    }
    if mode.strip_prefix('@').is_some_and(is_register) {
        return Some("@<register>");
    }
    if mode.strip_suffix(",immediate").is_some_and(is_register) {
        return Some("<register>, <value>");
    }
    let found = TEMPLATES.iter().find(|(_, modes)| modes.contains(&mode));
    found.map(|(template, _)| *template)
}

/// A piece of an operand: a mark such as `#`, a register's name, or a value.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Piece {
    Mark(char),
    Name(String),
    Value,
}

fn ca65_forms(cpu: Cpu, word: &str) -> Vec<Form<Vec<Piece>>> {
    let mut templates = Vec::new();
    for mode in modes(&ca65_sets(cpu), word) {
        // ca65 has the operands of this one the other way round.
        let template = match word {
            "LDM" => Some("<address>, #<value>"),
            _ => ca65_template(mode),
        };
        if let Some(template) = template
            && !templates.contains(&template)
        {
            templates.push(template);
        }
    }
    templates.sort_by_key(|one| TEMPLATES.iter().position(|(template, _)| template == one));
    templates
        .into_iter()
        .map(|template| {
            let mut label = format!("{word} ");
            let mut parameters = Vec::new();
            let mut operands = Vec::new();
            for (index, part) in template.split(['<', '>']).enumerate() {
                if index % 2 == 0 {
                    operands.extend(part.chars().filter(|c| *c != ' ').map(Piece::Mark));
                } else {
                    parameters.push(label.len()..label.len() + part.len());
                    operands.push(match part {
                        "register" => Piece::Name("R".into()),
                        _ if part.starts_with(|c: char| c.is_ascii_uppercase()) => {
                            Piece::Name(part.into())
                        }
                        _ => Piece::Value,
                    });
                }
                label += part;
            }
            Form {
                information: SignatureInformation { label, parameters },
                operands,
            }
        })
        .collect()
}

/// The pieces of the operands below a node, and where each one is.
fn pieces(node: &SyntaxNode, cpu: Cpu, found: &mut Vec<(Piece, std::ops::Range<usize>)>) {
    for child in node.children() {
        match child {
            SyntaxElement::Token(token) => {
                let text = token.text();
                let mut marks = text.chars();
                let piece = match (marks.next(), marks.next()) {
                    _ if text.trim().is_empty() => continue,
                    // `z:` and `a:` choose a size.
                    _ if text.len() > 1 && text.ends_with(':') => continue,
                    (Some(mark), None) if "#()[],@".contains(mark) => Piece::Mark(mark),
                    _ => {
                        let name = text.to_ascii_uppercase();
                        if cpu == Cpu::Sweet16 && name.starts_with('R') {
                            Piece::Name("R".into())
                        } else if matches!(name.as_str(), "A" | "X" | "Y" | "Z" | "S" | "SP") {
                            Piece::Name(name)
                        } else {
                            Piece::Value
                        }
                    }
                };
                found.push((piece, bytes(token.text_range())));
            }
            SyntaxElement::Node(node) => {
                let is_part = matches!(
                    node.kind(),
                    ca::kinds::OPERAND
                        | ca::kinds::IMMEDIATE
                        | ca::kinds::INDIRECT
                        | ca::kinds::LONG_INDIRECT
                        | ca::kinds::INDEX
                        | SyntaxKind::ERROR
                );
                if is_part {
                    pieces(&node, cpu, found);
                } else {
                    found.push((Piece::Value, bytes(node.text_range())));
                }
            }
            _ => {}
        }
    }
}

fn ca65_help(cpu: Cpu, word: &str, node: &SyntaxNode, at: usize) -> Option<Help> {
    let forms = ca65_forms(cpu, word);
    let mut typed = Vec::new();
    pieces(node, cpu, &mut typed);
    // The first is the instruction itself.
    typed.remove(0);
    let before = typed.iter().filter(|(_, place)| place.start < at).count();
    let starts = |form: &Form<Vec<Piece>>, count: usize| {
        form.operands.len() >= count
            && typed[..count].iter().zip(&form.operands).enumerate().all(
                |(index, (one, wanted))| {
                    // `s` can still become `sp`, or a name such as `score`.
                    let is_unfinished = index + 1 == count && one.1.end == at;
                    one.0 == *wanted
                        || is_unfinished
                            && match (&one.0, wanted) {
                                (Piece::Name(_), Piece::Value) => true,
                                (Piece::Name(typed), Piece::Name(name)) => name.starts_with(typed),
                                _ => false,
                            }
                },
            )
    };
    let active = (0..forms.len())
        .filter(|form| starts(&forms[*form], before))
        .min_by_key(|form| {
            let form = &forms[*form];
            let is_whole = form.operands.len() == typed.len();
            let is_same = typed
                .iter()
                .zip(&form.operands)
                .all(|(one, wanted)| one.0 == *wanted);
            (
                !(is_whole && is_same),
                !(is_same && starts(form, typed.len())),
            )
        })?;
    let index = typed[..before]
        .iter()
        .filter(|(piece, _)| *piece == Piece::Mark(','))
        .count();
    let signatures = forms.into_iter().map(|form| form.information).collect();
    Some((signatures, active, index))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROFILES: [z80::Profile; 2] = [
        z80::Profile::PASMONEXT_0_1_3,
        z80::Profile::SJASMPLUS_1_24_0,
    ];

    fn labels<T>(forms: Vec<Form<T>>) -> Vec<String> {
        forms
            .into_iter()
            .map(|form| form.information.label)
            .collect()
    }

    #[test]
    fn forms_are_short_enough_to_read() {
        let of = |word| labels(z80_forms(z80::Profile::SJASMPLUS_1_24_0, word));
        assert_eq!(of("JR"), ["JR address", "JR NZ | Z | NC | C, address"]);
        assert_eq!(
            of("BIT"),
            ["BIT bit, register | (HL) | (IX+offset) | (IY+offset)"]
        );
        assert_eq!(
            of("EX"),
            ["EX AF, AF'", "EX DE, HL", "EX (SP), HL | IX | IY"]
        );
        assert_eq!(of("IM"), ["IM 0 | 1 | 2"]);
        assert_eq!(of("LDIR"), [""; 0]);
        assert!(of("LD").len() < 20);
        assert_eq!(
            labels(ca65_forms(Cpu::Mos6502, "LDX")),
            ["LDX #value", "LDX address", "LDX address, Y"]
        );
    }

    #[test]
    fn nothing_in_the_instruction_sets_is_left_out() {
        for cpu in Cpu::ALL {
            for word in cpu.mnemonics() {
                for mode in modes(&ca65_sets(cpu), word) {
                    let known = matches!(mode, "implied" | "special-page");
                    assert!(known || ca65_template(mode).is_some(), "{word} {mode}");
                }
            }
        }
        for profile in PROFILES {
            for word in profile.mnemonics() {
                for form in z80_forms(profile, &word.to_ascii_uppercase()) {
                    assert!(matches!(form.operands.len(), 1 | 2), "{word}");
                }
            }
        }
    }

    /// Whether Asm198x takes these lines.
    fn assembles(options: &[&str], source: &str) -> bool {
        let folder = std::env::temp_dir().join(format!("lsp-forms-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let input = folder.join("form.s");
        std::fs::write(&input, source).unwrap();
        let output = std::process::Command::new(std::env::var("ASM_CLI").expect("ASM_CLI"))
            .args(options)
            .arg("--no-save")
            .arg(&input)
            .arg("-o")
            .arg(folder.join("form.bin"))
            .output()
            .unwrap();
        std::fs::remove_dir_all(&folder).unwrap();
        output.status.success()
    }

    /// Every way to choose one from each list.
    fn choices(lists: &[Vec<String>]) -> Vec<Vec<String>> {
        lists.iter().fold(vec![Vec::new()], |found, list| {
            let with = |start: &Vec<String>| {
                let start = start.clone();
                list.iter()
                    .map(move |one| [start.clone(), vec![one.clone()]].concat())
            };
            found.iter().flat_map(with).collect::<Vec<_>>()
        })
    }

    #[test]
    #[ignore = "needs ASM_CLI, the path of an asm198x program"]
    fn every_form_assembles() {
        let strings = |list: &[&str]| list.iter().map(|one| (*one).to_owned()).collect();
        let mut refused = Vec::new();
        for (dialect, profile) in ["pasmonext", "sjasmplus"].iter().zip(PROFILES) {
            for word in profile.mnemonics() {
                let is_next = !isa198x::z80::SET.has_mnemonic(&word.to_ascii_uppercase());
                let cpu = if is_next { "z80n" } else { "z80" };
                for form in z80_forms(profile, &word.to_ascii_uppercase()) {
                    let lists: Vec<Vec<String>> = form
                        .information
                        .parameters
                        .iter()
                        .map(|place| {
                            let names = form.information.label[place.clone()].split(" | ");
                            names
                                .flat_map(|name| match name {
                                    "register" => BYTES.to_vec(),
                                    "bit" => BITS.to_vec(),
                                    "value" => vec!["1"],
                                    "address" => vec!["$+4"],
                                    "(address)" => vec!["(1234)"],
                                    "(port)" => vec!["(5)"],
                                    "(IX+offset)" => vec!["(IX+3)"],
                                    "(IY+offset)" => vec!["(IY-3)"],
                                    name => vec![name],
                                })
                                .map(str::to_owned)
                                .collect()
                        })
                        .collect();
                    let source: String = choices(&lists)
                        .iter()
                        .map(|chosen| format!(" {word} {}\n", chosen.join(",")))
                        .collect();
                    if !assembles(&["--dialect", dialect, "--cpu", cpu], &source) {
                        refused.push(form.information.label);
                    }
                }
            }
        }
        for cpu in Cpu::ALL {
            for word in cpu.mnemonics() {
                for form in ca65_forms(cpu, &word.to_ascii_uppercase()) {
                    let SignatureInformation { label, parameters } = form.information;
                    let lists: Vec<Vec<String>> = parameters
                        .iter()
                        .map(|place| match &label[place.clone()] {
                            "value" => strings(&["1"]),
                            "offset" => strings(&["3"]),
                            "register" => strings(&["r3"]),
                            "target" => strings(&["*+4"]),
                            "length" => strings(&["5"]),
                            "address" | "source" | "destination" => {
                                strings(&["$12", "$1234", "*+4"])
                            }
                            name => strings(&[name]),
                        })
                        .collect();
                    // An address can be too long, or too far away.
                    let is_taken = choices(&lists).iter().any(|chosen| {
                        let mut line = label.clone();
                        for (place, one) in parameters.iter().zip(chosen).rev() {
                            line.replace_range(place.clone(), one);
                        }
                        let source = format!(".org $1000\n.setcpu \"{}\"\n {line}\n", cpu.name());
                        assembles(&["--dialect", "ca65"], &source)
                    });
                    if !is_taken {
                        refused.push(format!("{}: {label}", cpu.name()));
                    }
                }
            }
        }
        assert_eq!(refused, [""; 0]);
    }
}
