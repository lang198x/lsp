//! Completion and signature help from a position in one snapshot. AMOS is here,
//! and the other languages are in modules of their own.
use crate::adapters::OutlineAnalysis;
use crate::amos_names::{Name, NameKind, Names};
use crate::{Documentation, Profile, Source};
use lang198x_amos::{
    self as amos, CommandInfo, Edition, Separator, Usage, ValueType, kinds,
    syntax::{SyntaxElement, SyntaxKind},
};
use std::collections::HashSet;
use std::ops::Range;
use std::sync::LazyLock;

/// Building the list is slow enough to notice on every key press.
static COMMANDS: LazyLock<Vec<CommandInfo>> = LazyLock::new(|| amos::commands(Edition::AmosPro));

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompletionKind {
    Command,
    Function,
    Variable,
    Procedure,
    Label,
    Macro,
    Register,
    Condition,
    Constant,
    Type,
}

/// One suggestion. Put `label` in place of `replace`.
#[derive(Debug, PartialEq, Eq)]
pub struct Completion {
    pub label: String,
    pub kind: CompletionKind,
    /// Bytes of the source, on the caret's line and including the caret.
    pub replace: Range<usize>,
    /// How it is written, if AMOS's own table says.
    pub detail: Option<String>,
    pub documentation: Option<Documentation>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct SignatureInformation {
    pub label: String,
    /// Where each value is in `label`, in bytes. Labels are ASCII.
    pub parameters: Vec<Range<usize>>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct SignatureHelp {
    pub signatures: Vec<SignatureInformation>,
    pub active_signature: usize,
    pub active_parameter: usize,
    pub documentation: Option<Documentation>,
}

impl OutlineAnalysis {
    fn is_current(&self, source: &Source<'_>, at: usize) -> bool {
        let analysis = self.analysis();
        analysis.uri == source.uri
            && analysis.revision == source.revision
            && source.text.is_char_boundary(at)
    }

    /// What could go at a byte of the source, best first.
    ///
    /// Empty in a comment or a string, where nothing is known to fit, and if
    /// `source` is not the snapshot that was analysed.
    #[must_use]
    pub fn completions(&self, source: &Source<'_>, at: usize) -> Vec<Completion> {
        if !self.is_current(source, at) {
            return Vec::new();
        }
        match self.analysis().profile {
            Profile::AmosPro200 => Request::new(source.text, at, &self.names).completions(),
            profile @ (Profile::AmiBlitz3150 | Profile::BlitzBasic210) => {
                crate::blitz::completions(profile, source.text, at)
            }
            _ => crate::assembly::completions(self.analysis(), source.text, at),
        }
    }

    /// The forms of the command or instruction around a byte of the source, and
    /// the value that the byte is in. `None` if no form that is listed fits.
    #[must_use]
    pub fn signature_help(&self, source: &Source<'_>, at: usize) -> Option<SignatureHelp> {
        if !self.is_current(source, at) {
            return None;
        }
        match self.analysis().profile {
            Profile::AmosPro200 => {}
            profile @ (Profile::AmiBlitz3150 | Profile::BlitzBasic210) => {
                return crate::blitz::signature_help(profile, source.text, at);
            }
            _ => return crate::operands::signature_help(self.analysis(), source.text, at),
        }
        let found = amos::value_at(source.text, Edition::AmosPro, at)?;
        let active_signature = found.signature()?;
        let active_parameter = found.index();
        found.signatures()[active_signature]
            .values()
            .get(active_parameter)?;
        let name = found.command().name();
        Some(SignatureHelp {
            signatures: found
                .signatures()
                .iter()
                .map(|form| describe(name, form, found.is_statement()))
                .collect(),
            active_signature,
            active_parameter,
            documentation: crate::hover::entry(Profile::AmosPro200, name),
        })
    }
}

fn describe(name: &str, form: &amos::Signature, is_statement: bool) -> SignatureInformation {
    let mut label = name.to_owned();
    let mut parameters = Vec::new();
    for (index, value) in form.values().iter().enumerate() {
        label += match index.checked_sub(1).map(|before| form.separators()[before]) {
            None if is_statement => " ",
            None => "(",
            Some(Separator::To) => " To ",
            Some(_) => ", ",
        };
        let start = label.len();
        label += match value {
            ValueType::Number => "number",
            ValueType::Text => "text",
            _ => "value",
        };
        parameters.push(start..label.len());
    }
    if !is_statement && !parameters.is_empty() {
        label.push(')');
    }
    SignatureInformation { label, parameters }
}

/// What can go in one place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    Statement,
    Value,
    /// After a value, where only these words can go on.
    Joining(&'static [&'static str]),
    /// A variable that a command fills or changes.
    Variable,
    /// A variable that `Shared` or `Global` lists.
    MainVariable,
    Label,
    Procedure,
    Function,
}

struct Token {
    kind: SyntaxKind,
    text: String,
    parent: SyntaxKind,
}

impl Token {
    fn is(&self, commands: &[&str]) -> bool {
        self.kind == kinds::COMMAND && commands.iter().any(|c| self.text.eq_ignore_ascii_case(c))
    }
}

/// Reads the start of a line, up to the word that is being typed.
fn place(before: &str) -> Option<Place> {
    let parsed = amos::parse(before, Edition::AmosPro).ok()?;
    let tokens: Vec<_> = parsed
        .tree()
        .root()
        .descendants()
        .filter_map(|element| match element {
            SyntaxElement::Token(t) if t.kind() != SyntaxKind::WHITESPACE => Some(Token {
                kind: t.kind(),
                text: t.text().trim_end().into(),
                parent: t.parent().kind(),
            }),
            _ => None,
        })
        .collect();
    let Some(last) = tokens.last() else {
        return Some(Place::Statement);
    };
    match last.kind {
        kinds::COLON | kinds::LABEL => Some(Place::Statement),
        kinds::OPERATOR => Some(Place::Value),
        kinds::COMMAND => after_command(last),
        kinds::COMMA | kinds::SEMICOLON | kinds::L_PAREN | kinds::L_BRACK => in_list(&tokens),
        kinds::UNTERMINATED_STRING => None,
        kinds::IDENT | kinds::R_PAREN => joining(&tokens),
        _ if last.parent == kinds::LITERAL => joining(&tokens),
        _ => None,
    }
}

/// The words that can join a value to the rest of its statement.
fn joining(tokens: &[Token]) -> Option<Place> {
    let start = tokens.iter().rposition(|token| {
        matches!(token.kind, kinds::COLON | kinds::LABEL) || token.is(&["Then", "Else", "Trap"])
    });
    let statement = &tokens[start.map_or(0, |at| at + 1)..];
    let first = statement.first()?;
    let words: &[_] = if first.is(&["If"]) {
        &["And", "Mod", "Or", "Then", "Xor"]
    } else if first.is(&["For"]) {
        &["And", "Mod", "Or", "Step", "To", "Xor"]
    } else if statement.len() == 1
        || first.is(&[
            "Def Fn",
            "Dim",
            "Global",
            "Gosub",
            "Goto",
            "Proc",
            "Procedure",
            "Restore",
            "Shared",
        ])
    {
        return None;
    } else {
        &["And", "Mod", "Or", "Xor"]
    };
    Some(Place::Joining(words))
}

fn after_command(command: &Token) -> Option<Place> {
    if command.is(&["Then", "Else", "Trap"]) {
        Some(Place::Statement)
    } else if command.is(&["Goto", "Gosub", "Restore", "Resume", "Resume Label"]) {
        Some(Place::Label)
    } else if command.is(&["Proc", "On Break Proc"]) {
        Some(Place::Procedure)
    } else if command.is(&["Fn"]) {
        Some(Place::Function)
    } else if command.is(&["Shared", "Global"]) {
        Some(Place::MainVariable)
    } else if command.is(&[
        "Add",
        "Dec",
        "For",
        "Inc",
        "Input",
        "Line Input",
        "Next",
        "Read",
        "Sort",
        "Swap",
    ]) {
        Some(Place::Variable)
    } else if command.is(&["And", "Or", "Xor", "Not", "Mod", "To", "Step", "Using"]) {
        Some(Place::Value)
    } else if command.parent == kinds::FUNCTION
        || command.is(&[
            "As",
            "Def Fn",
            "Dim",
            "Do",
            "End",
            "End If",
            "End Proc",
            "Include",
            "Loop",
            "Pop",
            "Pop Proc",
            "Procedure",
            "Repeat",
            "Resume Next",
            "Return",
            "Wend",
        ])
    {
        None
    } else {
        let info = COMMANDS
            .iter()
            .find(|info| info.name().eq_ignore_ascii_case(&command.text))?;
        let takes_values = match info.statement() {
            Usage::Signatures(forms) => forms.iter().any(|form| !form.values().is_empty()),
            Usage::OwnRules => true,
            _ => false,
        };
        takes_values.then_some(Place::Value)
    }
}

/// After a comma, a semicolon or an opening bracket, the command decides.
fn in_list(tokens: &[Token]) -> Option<Place> {
    let mut closed = 0;
    for token in tokens.iter().rev() {
        match token.kind {
            kinds::R_PAREN | kinds::R_BRACK => closed += 1,
            kinds::L_PAREN | kinds::L_BRACK if closed > 0 => closed -= 1,
            kinds::L_PAREN | kinds::L_BRACK => {
                return (token.parent != kinds::PARAMETERS).then_some(Place::Value);
            }
            kinds::COLON | kinds::LABEL => break,
            kinds::COMMAND if closed == 0 && token.parent != kinds::FUNCTION => {
                return if token.is(&["Then", "Else"]) || token.is(&["Dim"]) {
                    None
                } else if token.is(&["Input #", "Line Input #", "Swap"]) {
                    Some(Place::Variable)
                } else if token.is(&["Add"]) {
                    Some(Place::Value)
                } else {
                    after_command(token)
                };
            }
            _ => {}
        }
    }
    None
}

struct Request<'a> {
    names: &'a Names,
    line: &'a str,
    /// Where the line starts in the source.
    base: usize,
    /// The caret, from the start of the line.
    caret: usize,
}

fn in_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '$' | '#')
}

fn starts_with(text: &str, prefix: &str) -> bool {
    text.get(..prefix.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(prefix))
}

impl<'a> Request<'a> {
    fn new(text: &'a str, at: usize, names: &'a Names) -> Self {
        let newline = ['\n', '\r'];
        let base = text[..at].rfind(newline).map_or(0, |found| found + 1);
        let end = text[at..].find(newline).map_or(text.len(), |len| at + len);
        Self {
            names,
            line: &text[base..end],
            base,
            caret: at - base,
        }
    }

    fn completions(&self) -> Vec<Completion> {
        let before = &self.line[..self.caret];
        let word = before.trim_end_matches(in_word).len();
        let mut found = Vec::new();
        // `Screen Op` may be the start of `Screen Open`, so try from earlier words.
        let earlier = before[..word]
            .char_indices()
            .filter(|(at, c)| {
                c.is_ascii_alphabetic() && !before[..*at].ends_with(in_word) && word < self.caret
            })
            .map(|(at, _)| at);
        for start in earlier {
            let typed = &before[start..];
            if COMMANDS.iter().any(|info| starts_with(info.name(), typed))
                && let Some(place) = place(&before[..start])
            {
                self.commands(place, start, &mut found);
            }
        }
        if let Some(place) = place(&before[..word]) {
            let starts_well = before[word..]
                .chars()
                .next()
                .is_none_or(|c| c.is_ascii_alphabetic() || place == Place::Label);
            if starts_well {
                self.names(place, word, &mut found);
                self.commands(place, word, &mut found);
            }
        }
        let mut seen = HashSet::new();
        found.retain(|item| seen.insert(item.label.to_ascii_uppercase()));
        found
    }

    fn names(&self, place: Place, start: usize, found: &mut Vec<Completion>) {
        let at = self.base + self.caret;
        let visible = |kind| self.names.visible(kind, at).collect::<Vec<_>>();
        let mut names: Vec<&Name> = match place {
            Place::Statement => {
                let mut names = visible(NameKind::Variable);
                names.extend(visible(NameKind::Procedure));
                names
            }
            Place::Value | Place::Variable => visible(NameKind::Variable),
            Place::MainVariable => self.names.main_variables().collect(),
            Place::Joining(_) => return,
            Place::Label => visible(NameKind::Label),
            Place::Procedure => visible(NameKind::Procedure),
            Place::Function => visible(NameKind::Function),
        };
        // The word that is being typed is not a suggestion for itself.
        names.retain(|name| {
            starts_with(&name.text, &self.line[start..self.caret])
                && !(name.bytes.start <= at && at <= name.bytes.end)
        });
        names.sort_by_cached_key(|name| (name.text.to_ascii_uppercase(), name.bytes.start));
        found.extend(names.into_iter().map(|name| Completion {
            label: name.text.clone(),
            kind: match name.kind {
                NameKind::Variable => CompletionKind::Variable,
                NameKind::Procedure => CompletionKind::Procedure,
                NameKind::Function => CompletionKind::Function,
                NameKind::Label => CompletionKind::Label,
            },
            replace: self.replace(start, &name.text),
            detail: None,
            documentation: None,
        }));
    }

    fn commands(&self, place: Place, start: usize, found: &mut Vec<Completion>) {
        let typed = &self.line[start..self.caret];
        let is_statement = match place {
            // The digits after `1.` are still to come.
            Place::Joining(_) if typed.is_empty() && !self.line[..start].ends_with([' ', ')']) => {
                return;
            }
            Place::Joining(words) => {
                let words = words.iter().filter(|word| starts_with(word, typed));
                found.extend(words.map(|word| Completion {
                    label: (*word).into(),
                    kind: CompletionKind::Command,
                    replace: self.replace(start, word),
                    detail: None,
                    documentation: None,
                }));
                return;
            }
            Place::Statement => true,
            Place::Value => false,
            _ => return,
        };
        for info in COMMANDS
            .iter()
            .filter(|info| starts_with(info.name(), typed))
        {
            let usage = if is_statement {
                info.statement()
            } else {
                info.value()
            };
            let settable = is_statement && info.is_settable();
            if *usage == Usage::No && !settable && (is_statement || info.name() != "Not") {
                continue;
            }
            // The form with the most values shows what the others leave out.
            let longest = usage
                .signatures()
                .iter()
                .max_by_key(|form| form.values().len());
            found.push(Completion {
                label: info.name().into(),
                kind: if is_statement {
                    CompletionKind::Command
                } else {
                    CompletionKind::Function
                },
                replace: self.replace(start, info.name()),
                detail: longest.map(|form| describe(info.name(), form, is_statement).label),
                documentation: crate::hover::entry(Profile::AmosPro200, info.name()),
            });
        }
    }

    /// Covers what is already there of `label`, or else the word at the caret.
    fn replace(&self, start: usize, label: &str) -> Range<usize> {
        let after = &self.line[self.caret..];
        let rest = &label[self.caret - start..];
        let rest_is_there = starts_with(after, rest) && !after[rest.len()..].starts_with(in_word);
        let more = if rest_is_there {
            rest.len()
        } else if start < self.caret {
            after.len() - after.trim_start_matches(in_word).len()
        } else {
            0
        };
        self.base + start..self.base + self.caret + more
    }
}
