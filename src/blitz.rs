//! AmiBlitz 3 and Blitz Basic 2: diagnostics, outline, hover, completion and
//! signature help, all from the `lang198x-blitz` front end.
use crate::adapters::{bytes, failure, finding};
use crate::assist::{Completion, CompletionKind, SignatureHelp, SignatureInformation};
use crate::{Documentation, Findings, Located, Profile, Severity, Source, Symbol, SymbolKind};
use lang198x_amos::syntax::{SyntaxElement, SyntaxKind, SyntaxNode, SyntaxToken};
use lang198x_blitz::{
    self as blitz, Command, Form, ValueType,
    ast::{Procedure, View},
    kinds,
};
use std::collections::HashSet;
use std::ops::Range;
use std::sync::LazyLock;

/// Not a word of either version.
const NAME: &str = "zq";

/// The words that can follow a value, or an `End`.
const JOINING: &[&str] = &[
    "AND",
    "OR",
    "EOR",
    "MOD",
    "LSL",
    "LSR",
    "ASL",
    "ASR",
    "ROL",
    "ROR",
    "BitSet",
    "BitClr",
    "BitChg",
    "BitTst",
    "Then",
    "To",
    "Step",
    "Goto",
    "Gosub",
    "If",
    "While",
    "Select",
    "Statement",
    "Function",
    "Macro",
    "NEWTYPE",
    "SetErr",
    "SetInt",
    "Return",
];

/// What one version of Blitz has at the start of a statement and of a value.
struct Words {
    statements: Vec<&'static str>,
    values: Vec<&'static str>,
    /// The kinds of object that `Use` and `Free` take.
    objects: Vec<&'static str>,
}

static AMIBLITZ: LazyLock<Words> = LazyLock::new(|| Words::of(blitz::Profile::AMIBLITZ_3_15_0));
static BLITZ_BASIC: LazyLock<Words> = LazyLock::new(|| Words::of(blitz::Profile::BLITZ_BASIC_2_10));

impl Words {
    fn of(profile: blitz::Profile) -> Self {
        let mut found = Self {
            statements: Vec::new(),
            values: Vec::new(),
            objects: Vec::new(),
        };
        for word in profile.words().map(blitz::Word::name) {
            let (is_statement, is_function) = profile
                .command(word)
                .map_or((false, false), |c| (c.is_statement(), c.is_function()));
            if profile.command(word).is_some_and(Command::is_object) {
                found.objects.push(word);
            }
            // The tables do not say how to use the compiler's own words.
            let is_own = !is_statement && !is_function;
            let kind = |before| probe(before, word, profile).map(|token| token.parent().kind());
            if is_statement
                || is_own
                    && kind("").is_some_and(|kind| {
                        !matches!(
                            kind,
                            SyntaxKind::ERROR
                                | kinds::UNSUPPORTED
                                | kinds::INSTRUCTION
                                | kinds::REGISTER_STATEMENT
                                | kinds::THEN
                        )
                    })
            {
                found.statements.push(word);
            }
            if is_function
                || is_own
                    && kind("a=").is_some_and(|kind| {
                        matches!(kind, kinds::FUNCTION | kinds::SIZE_OF | kinds::UNARY)
                    })
            {
                found.values.push(word);
            }
        }
        for words in [&mut found.statements, &mut found.values, &mut found.objects] {
            words.sort_by_cached_key(|word| (word.to_ascii_uppercase(), *word));
        }
        found
    }

    fn get(profile: Profile) -> &'static Self {
        if profile == Profile::BlitzBasic210 {
            &BLITZ_BASIC
        } else {
            &AMIBLITZ
        }
    }
}

fn dialect(profile: Profile) -> Option<blitz::Profile> {
    match profile {
        Profile::AmiBlitz3150 => Some(blitz::Profile::AMIBLITZ_3_15_0),
        Profile::BlitzBasic210 => Some(blitz::Profile::BLITZ_BASIC_2_10),
        _ => None,
    }
}

/// The token that `word` becomes after `before`.
fn probe(before: &str, word: &str, profile: blitz::Profile) -> Option<SyntaxToken> {
    let parsed = blitz::parse(&format!("{before}{word}"), profile).ok()?;
    parsed
        .tree()
        .root()
        .descendants()
        .filter_map(SyntaxElement::into_token)
        .find(|t| bytes(t.text_range()).start == before.len() && t.text() == word)
}

/// The name that a node makes. A type can come first, as in `Function.w half`.
fn name_of(node: &SyntaxNode) -> Option<(String, Range<usize>)> {
    let is_name = |t: &SyntaxToken| t.kind() == kinds::IDENT;
    let mut own = node.children().filter_map(SyntaxElement::into_token);
    let mut inside = node.descendants().filter_map(SyntaxElement::into_token);
    own.find(is_name)
        .or_else(|| inside.find(is_name))
        .map(|t| (t.text().to_owned(), bytes(t.text_range())))
}

fn outline_kind(node: &SyntaxNode) -> Option<SymbolKind> {
    match node.kind() {
        kinds::LABEL => Some(SymbolKind::Label),
        kinds::PROCEDURE => Some(if Procedure::cast(node.clone())?.is_function() {
            SymbolKind::Function
        } else {
            SymbolKind::Procedure
        }),
        kinds::MACRO_DEFINITION => Some(SymbolKind::Macro),
        kinds::NEWTYPE => Some(SymbolKind::Type),
        kinds::CONSTANT_DEFINITION => Some(SymbolKind::Constant),
        _ => None,
    }
}

pub(crate) fn inspect(
    source: &Source<'_>,
    profile: Profile,
    symbol_kinds: &mut Vec<SymbolKind>,
) -> Findings {
    let mut out = Findings::default();
    let Some(dialect) = dialect(profile) else {
        return out;
    };
    let parsed = match blitz::parse(source.text, dialect) {
        Ok(parsed) => parsed,
        Err(error) => return failure(source.uri, format!("{error:?}")),
    };
    for diagnostic in parsed.diagnostics() {
        let mut found = finding(source.uri, diagnostic, bytes(diagnostic.range()));
        // It depends on a macro, another file or a library, so it may well be right.
        if found.value.code == "unknown" {
            found.value.severity = Severity::Hint;
        }
        out.diagnostics.push(found);
    }
    for element in parsed.tree().root().descendants() {
        match element {
            SyntaxElement::Token(token) if token.kind() == kinds::WORD => {
                if let Some(value) = documentation(profile, token.text()) {
                    out.hovers.push(Located {
                        uri: source.uri.into(),
                        bytes: bytes(token.text_range()),
                        value,
                    });
                }
            }
            SyntaxElement::Node(node) => {
                if let Some(kind) = outline_kind(&node)
                    && let Some((name, selection)) = name_of(&node)
                {
                    out.symbols.push(Located {
                        uri: source.uri.into(),
                        bytes: bytes(node.text_range()),
                        value: Symbol { name, selection },
                    });
                    symbol_kinds.push(kind);
                }
            }
            _ => {}
        }
    }
    out
}

/// What the version's own tables say about a command. The compiler's own words
/// have an entry only if AmiBlitz 3 has help for them.
pub(crate) fn documentation(profile: Profile, word: &str) -> Option<Documentation> {
    let command = dialect(profile)?.command(word)?;
    let name = command.word().name();
    let longest = command
        .forms()
        .iter()
        .max_by_key(|form| form.values().len());
    let syntax = if !command.help().is_empty() {
        let gap = if command.help().starts_with(['(', '.']) || command.help().starts_with("[.") {
            ""
        } else {
            " "
        };
        format!("{name}{gap}{}", command.help())
    } else {
        describe(command, longest?, command.is_statement()).label
    };
    let what = match (command.is_statement(), command.is_function()) {
        (true, true) => "Statement and function",
        (true, false) => "Statement",
        (false, true) => "Function",
        (false, false) => "Word of the compiler's own",
    };
    let summary = match command.word().library() {
        Some(library) => format!("{what}, from {library}."),
        None => format!("{what}."),
    };
    let (applies_to, reference) = if profile == Profile::BlitzBasic210 {
        (
            "Blitz Basic 2.10",
            "Blitz Basic 2.10's command table (Lang198x: https://github.com/lang198x/blitz)",
        )
    } else {
        (
            "AmiBlitz 3.15.0",
            "AmiBlitz 3.15.0's own help line (Lang198x: https://github.com/lang198x/blitz)",
        )
    };
    Some(Documentation {
        syntax: syntax.into(),
        summary: summary.into(),
        applies_to: applies_to.into(),
        reference,
    })
}

/// The names in a line of help such as `bank#,filename$[,memtype]`, and whether
/// each can be left out. `None` if the line is anything less regular.
fn help_names(help: &str) -> Option<Vec<(String, bool)>> {
    let help = help.split(';').next()?.trim();
    let help = help
        .strip_prefix("[.Type]")
        .or_else(|| help.strip_prefix(".Type"))
        .unwrap_or(help)
        .trim();
    let help = match help.strip_prefix('(') {
        Some(inside) => inside.strip_suffix(')')?,
        None => help,
    };
    let mut names = vec![(String::new(), false)];
    let mut depth = 0;
    for c in help.chars() {
        match c {
            '[' => depth += 1,
            ']' => depth -= 1,
            ',' => names.push((String::new(), false)),
            _ => {
                let last = names.last_mut()?;
                last.1 |= depth > 0;
                last.0.push(c);
            }
        }
    }
    let is_name = |name: &str| {
        name.starts_with(|c: char| c.is_ascii_alphabetic())
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "_#$%".contains(c))
    };
    for name in &mut names {
        name.0 = name.0.trim().to_owned();
    }
    (depth == 0 && names.iter().all(|(name, _)| is_name(name))).then_some(names)
}

fn describe(command: Command, form: &Form, is_statement: bool) -> SignatureInformation {
    let values = form.values();
    // The help is one line for every form, so use its names only where they must
    // be the values of this one.
    let names = help_names(command.help()).filter(|names| {
        form.repeats().is_none()
            && names.len() >= values.len()
            && names[values.len()..].iter().all(|(_, optional)| *optional)
    });
    let mut label = command.word().name().to_owned();
    let mut parameters = Vec::new();
    for (index, value) in values.iter().enumerate() {
        label += match (index, is_statement) {
            (0, true) => " ",
            (0, false) => "(",
            _ => ", ",
        };
        let start = label.len();
        label += match &names {
            Some(names) => &names[index].0,
            None if value.is_array() => "array()",
            None if value.is_variable() => "variable",
            None => match value.value_type() {
                ValueType::Byte => "byte",
                ValueType::Word => "word",
                ValueType::Long => "long",
                ValueType::Quick => "quick",
                ValueType::Float => "float",
                ValueType::Text => "text",
                _ => "value",
            },
        };
        parameters.push(start..label.len());
    }
    if form.repeats().is_some() {
        label += ", ...";
    }
    if !is_statement && !parameters.is_empty() {
        label.push(')');
    }
    SignatureInformation { label, parameters }
}

pub(crate) fn signature_help(profile: Profile, text: &str, at: usize) -> Option<SignatureHelp> {
    let found = blitz::value_at(text, dialect(profile)?, at)?;
    let command = found.command();
    let active_signature = found.form()?;
    let form = &command.forms()[active_signature];
    let active_parameter = match form.repeats() {
        Some(group) if found.index() >= group.end => {
            group.start + (found.index() - group.start) % group.len()
        }
        _ => found.index(),
    };
    form.values().get(active_parameter)?;
    Some(SignatureHelp {
        signatures: command
            .forms()
            .iter()
            .map(|form| describe(command, form, found.is_statement()))
            .collect(),
        active_signature,
        active_parameter,
        documentation: documentation(profile, command.word().name()),
    })
}

struct Name {
    text: String,
    bytes: Range<usize>,
    kind: NameKind,
    /// The procedure that a variable belongs to, counted from 1.
    procedure: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum NameKind {
    Variable,
    Label,
    /// How many full labels come before a local one such as `'loop`.
    LocalLabel(usize),
    Statement,
    Function,
    Constant,
    Type,
    Macro,
}

/// The names that a program makes, and where `at` is among them.
struct Names {
    all: Vec<Name>,
    procedure: usize,
    labels: usize,
}

impl Names {
    fn read(text: &str, at: usize, profile: blitz::Profile) -> Self {
        let mut names = Self {
            all: Vec::new(),
            procedure: 0,
            labels: 0,
        };
        let Ok(parsed) = blitz::parse(text, profile) else {
            return names;
        };
        let (mut procedures, mut inside, mut labels) = (0, 0, 0);
        for node in parsed
            .tree()
            .root()
            .descendants()
            .filter_map(SyntaxElement::into_node)
        {
            let start = bytes(node.text_range()).start;
            let kind = match node.kind() {
                kinds::PROCEDURE => {
                    procedures += 1;
                    inside = procedures;
                    if start < at {
                        names.procedure = inside;
                    }
                    if Procedure::cast(node.clone()).is_some_and(|p| p.is_function()) {
                        NameKind::Function
                    } else {
                        NameKind::Statement
                    }
                }
                kinds::END_BLOCK => {
                    let mut words = node.children().filter_map(SyntaxElement::into_token);
                    if words.any(|t| {
                        ["Statement", "Function"]
                            .iter()
                            .any(|w| t.text().eq_ignore_ascii_case(w))
                    }) {
                        inside = 0;
                        if bytes(node.text_range()).end <= at {
                            names.procedure = 0;
                        }
                    }
                    continue;
                }
                kinds::LABEL if node.text().starts_with('\'') => NameKind::LocalLabel(labels),
                kinds::LABEL => {
                    if name_of(&node).is_some_and(|(_, name)| !(name.start <= at && at <= name.end))
                    {
                        labels += 1;
                        if start < at {
                            names.labels = labels;
                        }
                    }
                    NameKind::Label
                }
                kinds::CONSTANT_DEFINITION => NameKind::Constant,
                kinds::NEWTYPE => NameKind::Type,
                kinds::MACRO_DEFINITION => NameKind::Macro,
                kinds::VARIABLE if makes(&node) => NameKind::Variable,
                _ => continue,
            };
            if let Some((text, bytes)) = name_of(&node) {
                names.all.push(Name {
                    text,
                    bytes,
                    kind,
                    procedure: inside,
                });
            }
        }
        names
    }

    /// The names of one kind that can be used at `at`. Blitz reads a program from
    /// the top, so all but the labels must be made above.
    fn visible(&self, kind: NameKind, at: usize) -> impl Iterator<Item = &Name> {
        self.all.iter().filter(move |name| {
            let is_label = matches!(kind, NameKind::Label | NameKind::LocalLabel(_));
            name.kind == kind
                && (is_label || name.bytes.start < at)
                && (kind != NameKind::Variable || name.procedure == self.procedure)
                && !(name.bytes.start <= at && at <= name.bytes.end)
        })
    }
}

/// Whether this variable is where the program first gives it a value or a type.
fn makes(variable: &SyntaxNode) -> bool {
    let Some(parent) = variable.parent() else {
        return false;
    };
    let is_first = || {
        let mut nodes = parent.children().filter_map(SyntaxElement::into_node);
        nodes
            .next()
            .is_some_and(|first| first.text_range() == variable.text_range())
    };
    match parent.kind() {
        kinds::DECLARATION | kinds::DEFTYPE | kinds::PARAMETERS | kinds::SHARED => true,
        kinds::ASSIGNMENT | kinds::FOR => is_first(),
        // `Dim a(3)`, and a list that `SHARED` lets in.
        kinds::ARRAY_ITEM => {
            is_first()
                && parent
                    .parent()
                    .is_some_and(|p| matches!(p.kind(), kinds::DIM | kinds::SHARED))
        }
        _ => false,
    }
}

fn in_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '$')
}

pub(crate) fn completions(profile: Profile, text: &str, at: usize) -> Vec<Completion> {
    let Some(dialect) = dialect(profile) else {
        return Vec::new();
    };
    let line = text[..at].rfind(['\n', '\r']).map_or(0, |found| found + 1);
    let before = text[line..at].trim_end_matches(in_word);
    let start = line + before.len();
    let typed = &text[start..at];
    if typed.starts_with(|c: char| c.is_ascii_digit() || c == '$') {
        return Vec::new();
    }
    let more = text[at..].len() - text[at..].trim_start_matches(in_word).len();
    let replace = start..at + if typed.is_empty() { 0 } else { more };
    let fits = |label: &str| {
        label
            .get(..typed.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(typed))
    };

    let mut found: Vec<Completion> = Vec::new();
    let mut seen = HashSet::new();
    let mut offer = |label: &str, kind, is_statement: bool| {
        if !fits(label) || !seen.insert(label.to_owned()) {
            return;
        }
        let is_word = matches!(kind, CompletionKind::Command) || !is_statement;
        let command = is_word.then(|| dialect.command(label)).flatten();
        let detail = command.and_then(|command| {
            let forms = command.forms().iter();
            let longest = forms.max_by_key(|form| form.values().len())?;
            Some(describe(command, longest, is_statement).label)
        });
        found.push(Completion {
            label: label.to_owned(),
            kind,
            replace: replace.clone(),
            detail,
            documentation: command.and_then(|_| documentation(profile, label)),
        });
    };
    let names = Names::read(text, at, dialect);
    let mut named = |kind, as_kind| {
        let mut names: Vec<_> = names.visible(kind, at).collect();
        names.sort_by_cached_key(|name| (name.text.to_ascii_uppercase(), name.bytes.start));
        for name in names {
            // A name can never be a command, so it has no table to look in.
            offer(&name.text, as_kind, true);
        }
    };

    let place = probe(before, NAME, dialect).map(|token| {
        let parent = token.parent();
        let around = parent.parent().map(|node| node.kind());
        (parent.kind(), around)
    });
    let is_statement = probe(before, "NPrint", dialect)
        .is_some_and(|token| token.parent().kind() == kinds::COMMAND);
    let mut is_value = false;
    if is_statement {
        named(NameKind::Variable, CompletionKind::Variable);
        named(NameKind::Statement, CompletionKind::Procedure);
    } else if before.ends_with('!') {
        named(NameKind::Macro, CompletionKind::Macro);
    } else {
        match place {
            Some((kinds::LABEL_NAME, _)) if before.ends_with('\'') => {
                named(NameKind::LocalLabel(names.labels), CompletionKind::Label);
            }
            Some((kinds::LABEL_NAME, _)) => named(NameKind::Label, CompletionKind::Label),
            Some((kinds::CONSTANT, _)) => named(NameKind::Constant, CompletionKind::Constant),
            Some((kinds::TYPE_NAME, around)) if around != Some(kinds::NEWTYPE) => {
                named(NameKind::Type, CompletionKind::Type);
                for size in ["b", "w", "l", "q", "f", "s"] {
                    offer(size, CompletionKind::Type, true);
                }
            }
            Some((kinds::VARIABLE, Some(kinds::DIM | kinds::PARAMETERS | kinds::SHARED))) => {}
            Some((kinds::VARIABLE, Some(kinds::FOR | kinds::NEXT))) if !before.contains('=') => {
                named(NameKind::Variable, CompletionKind::Variable);
            }
            Some((kinds::VARIABLE, _)) => {
                is_value = true;
                named(NameKind::Variable, CompletionKind::Variable);
                named(NameKind::Function, CompletionKind::Procedure);
            }
            _ => {}
        }
    }
    let after_gap = before.ends_with([' ', '\t', ')', '}']);
    if after_gap || !typed.is_empty() {
        for word in JOINING.iter().filter(|word| fits(word)) {
            let joins = probe(before, word, dialect).is_some_and(|token| {
                let is_first = bytes(token.parent().text_range()).start == before.len();
                !is_first
                    && matches!(
                        token.parent().kind(),
                        kinds::BINARY
                            | kinds::IF
                            | kinds::FOR
                            | kinds::ON
                            | kinds::END_BLOCK
                            | kinds::PROCEDURE_RETURN
                            | kinds::MACRO_DEFINITION
                    )
            });
            if joins {
                offer(word, CompletionKind::Command, true);
            }
        }
    }
    // `Use BitMap 0` and `Free Shape 1` name a kind of object.
    let is_object = probe(before, "BitMap", dialect).is_some_and(|token| {
        let parent = token.parent();
        parent.kind() == kinds::COMMAND
            && bytes(parent.text_range()).start < before.len()
            && ["Use", "Free"].iter().any(|word| {
                before
                    .trim_end()
                    .to_ascii_uppercase()
                    .ends_with(&word.to_ascii_uppercase())
            })
    });
    let words = Words::get(profile);
    if is_object {
        for word in &words.objects {
            offer(word, CompletionKind::Type, true);
        }
    } else if is_statement {
        for word in &words.statements {
            offer(word, CompletionKind::Command, true);
        }
    } else if is_value {
        for word in &words.values {
            offer(word, CompletionKind::Function, false);
        }
    }
    found
}
