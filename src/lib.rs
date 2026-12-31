//! Transport-independent inputs and results for language adapters.
use std::collections::HashMap;
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Profile {
    Ca65(Cpu),
    AmosPro200,
    PasmoNext013,
    SjasmPlus124,
    AmiBlitz3150,
    BlitzBasic210,
}
#[derive(Debug, PartialEq, Eq)]
pub enum Problem {
    Unknown(String),
    Ambiguous,
    Unsupported,
    Native,
}
#[derive(Default)]
pub struct Workspace {
    /// File suffix to profile. Longest matching suffix wins.
    pub associations: HashMap<String, String>,
    pub documents: HashMap<String, String>,
}

pub struct Source<'a> {
    pub uri: &'a str,
    pub text: &'a str,
    pub revision: u64,
    pub language: &'a str,
}
impl Workspace {
    pub fn resolve(&self, s: &Source<'_>) -> Result<Profile, Problem> {
        let name = s
            .uri
            .split(['?', '#'])
            .next()
            .unwrap_or_default()
            .rsplit('/')
            .next()
            .unwrap_or_default();
        let lower = name.to_ascii_lowercase();
        if lower.ends_with(".amos") {
            return Err(Problem::Native);
        }
        let choice = self.documents.get(s.uri).or_else(|| {
            self.associations
                .iter()
                .filter(|(ext, _)| !ext.is_empty() && name.ends_with(ext.as_str()))
                .max_by_key(|(k, _)| k.len())
                .map(|(_, v)| v)
        });
        match choice.map(String::as_str) {
            Some("amos-pro-2.00-observed") => Ok(Profile::AmosPro200),
            Some("pasmonext-0.1.3") => Ok(Profile::PasmoNext013),
            Some("sjasmplus-1.24.0") => Ok(Profile::SjasmPlus124),
            Some("amiblitz-3.15.0") => Ok(Profile::AmiBlitz3150),
            Some("blitz-basic-2.10") => Ok(Profile::BlitzBasic210),
            Some("ca65") => Ok(Profile::Ca65(Cpu::Mos6502)),
            Some(id) if id.starts_with("ca65:") => Cpu::named(&id[5..])
                .map(Profile::Ca65)
                .ok_or_else(|| Problem::Unknown(id.into())),
            Some(other) => Err(Problem::Unknown(other.into())),
            None if s.language == "ca65" || lower.ends_with(".ca65") => {
                Ok(Profile::Ca65(Cpu::Mos6502))
            }
            None if s.language == "amos" || lower.ends_with(".amos.txt") => Ok(Profile::AmosPro200),
            None if lower.ends_with(".ab3") => Ok(Profile::AmiBlitz3150),
            // These are saved as tokens or as text, by either version.
            None if s.language == "blitz" || lower.ends_with(".bb") || lower.ends_with(".bb2") => {
                Err(Problem::Ambiguous)
            }
            None if s.language == "z80" || lower.ends_with(".asm") || lower.ends_with(".z80") => {
                Err(Problem::Ambiguous)
            }
            _ => Err(Problem::Unsupported),
        }
    }
}
#[derive(Debug, PartialEq, Eq)]
pub struct Located<T> {
    pub uri: String,
    pub bytes: Range<usize>,
    pub value: T,
}
pub struct Diagnostic {
    pub code: String,
    pub message: String,
    pub severity: Severity,
}
pub enum Severity {
    Error,
    Warning,
    Information,
    Hint,
}
pub struct Symbol {
    pub name: String,
    pub selection: Range<usize>,
}
#[derive(Default)]
pub struct Findings {
    pub active_cpus: Vec<Located<Cpu>>,
    pub hovers: Vec<Located<Documentation>>,
    pub diagnostics: Vec<Located<Diagnostic>>,
    pub symbols: Vec<Located<Symbol>>,
}
pub struct Analysis {
    pub uri: String,
    pub revision: u64,
    pub profile: Profile,
    pub findings: Findings,
}
/// Hosts supply the language adapter. Never interpret a missing adapter as a clean check.
pub fn analyze(
    s: &Source<'_>,
    profile: Profile,
    adapter: impl FnOnce(&Source<'_>, Profile) -> Findings,
) -> Analysis {
    Analysis {
        uri: s.uri.into(),
        revision: s.revision,
        profile,
        findings: adapter(s, profile),
    }
}

mod adapters;
mod amos_names;
mod assembly;
mod assist;
mod blitz;
pub use adapters::{OutlineAnalysis, SymbolKind, inspect, inspect_with_outline};
pub use assist::{Completion, CompletionKind, SignatureHelp, SignatureInformation};

pub use lang198x_ca65::Cpu;
mod ca65;
mod hover;
mod operands;
pub use hover::Documentation;
pub mod pasmonext_project;
mod z80_help;
impl Analysis {
    pub fn cpu_at(&self, byte: usize) -> Option<Cpu> {
        self.findings
            .active_cpus
            .iter()
            .find(|x| x.bytes.contains(&byte))
            .map(|x| x.value)
    }
    pub fn hover(&self, byte: usize) -> Option<&Located<Documentation>> {
        self.findings
            .hovers
            .iter()
            .find(|x| x.bytes.contains(&byte))
    }
}
