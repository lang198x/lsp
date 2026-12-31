//! Translate front-end facts without interpreting source a second time.
use super::*;
use crate::amos_names::Names;
use lang198x_amos::{
    self as amos,
    syntax::{DiagnosticKind, Parse, SyntaxElement, SyntaxNode, TextRange},
};
use lang198x_z80_asm as z80;

pub(crate) fn bytes(r: TextRange) -> Range<usize> {
    r.start().to_usize()..r.end().to_usize()
}

fn diagnostics(uri: &str, parse: &Parse) -> Findings {
    let mut out = Findings::default();
    for d in parse.diagnostics() {
        out.diagnostics.push(finding(uri, d, bytes(d.range())));
    }
    out
}
pub(crate) fn finding(
    uri: &str,
    d: &amos::syntax::Diagnostic,
    bytes: Range<usize>,
) -> Located<Diagnostic> {
    let (code, severity) = match d.kind() {
        DiagnosticKind::Invalid => ("invalid", Severity::Error),
        DiagnosticKind::Unsupported => ("unsupported", Severity::Warning),
        _ => ("unknown", Severity::Information),
    };
    Located {
        uri: uri.into(),
        bytes,
        value: Diagnostic {
            code: code.into(),
            message: d.message().into(),
            severity,
        },
    }
}
pub(crate) fn warning(uri: &str, code: &str, message: String) -> Located<Diagnostic> {
    Located {
        uri: uri.into(),
        bytes: 0..0,
        value: Diagnostic {
            code: code.into(),
            message,
            severity: Severity::Warning,
        },
    }
}

/// Analyse one text snapshot. Extensions refer to AMOS only.
pub fn inspect(source: &Source<'_>, profile: Profile, extensions: &[&str]) -> Analysis {
    inspect_with_outline(source, profile, extensions).analysis
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SymbolKind {
    Variable,
    Procedure,
    Function,
    Label,
    Constant,
    Macro,
    Type,
}

/// Analysis and the kinds of symbols in its document outline.
pub struct OutlineAnalysis {
    analysis: Analysis,
    symbol_kinds: Vec<SymbolKind>,
    pub(crate) names: Names,
}

impl OutlineAnalysis {
    pub fn analysis(&self) -> &Analysis {
        &self.analysis
    }

    pub fn symbols(&self) -> impl Iterator<Item = (&Located<Symbol>, SymbolKind)> {
        let kinds = self
            .symbol_kinds
            .iter()
            .copied()
            .chain(std::iter::repeat(SymbolKind::Label));
        self.analysis.findings.symbols.iter().zip(kinds)
    }
}

/// Analyse the source and keep the kinds of symbols for the editor outline.
pub fn inspect_with_outline(
    source: &Source<'_>,
    profile: Profile,
    extensions: &[&str],
) -> OutlineAnalysis {
    let mut symbol_kinds = Vec::new();
    let mut names = Names::default();
    let analysis = analyze(source, profile, |src, p| {
        let uri = src.uri;
        match p {
            Profile::Ca65(cpu) => crate::ca65::inspect(src, cpu),
            Profile::AmiBlitz3150 | Profile::BlitzBasic210 => {
                crate::blitz::inspect(src, p, &mut symbol_kinds)
            }
            Profile::AmosPro200 => {
                let target = amos::Profile {
                    id: "amos-pro-2.00-observed",
                    extensions,
                };
                let checked = match amos::check(src.text, &target) {
                    Ok(c) => c,
                    Err(e) => return failure(uri, format!("{e:?}")),
                };
                let mut out = diagnostics(uri, &checked.parse);
                if !target.is_known() {
                    out.diagnostics.push(warning(
                        uri,
                        "unknown-compatibility",
                        format!(
                            "AMOS extension compatibility unverified: {}",
                            extensions.join(", ")
                        ),
                    ))
                }
                for element in checked.parse.tree().root().descendants() {
                    if let SyntaxElement::Token(ref token) = element
                        && token.kind() == amos::kinds::COMMAND
                    {
                        crate::hover::record(&mut out, uri, p, token, 0);
                    }
                    let SyntaxElement::Node(node) = element else {
                        continue;
                    };
                    names.add(&node);
                    let range = bytes(node.text_range());
                    if let Some((value, kind)) = amos_symbol(node) {
                        out.symbols.push(Located {
                            uri: uri.into(),
                            bytes: range,
                            value,
                        });
                        symbol_kinds.push(kind);
                    }
                }
                out
            }
            Profile::PasmoNext013 | Profile::SjasmPlus124 => z80_findings(src, p),
        }
    });
    OutlineAnalysis {
        analysis,
        symbol_kinds,
        names,
    }
}

/// Analyse Z80 source. This stands alone so that a host with only Z80 does not
/// carry the other languages, which more than doubles the browser package.
fn z80_findings(src: &Source<'_>, p: Profile) -> Findings {
    let uri = src.uri;
    use z80::ast::{SourceFile, View};
    let dialect = if p == Profile::PasmoNext013 {
        z80::Profile::PASMONEXT_0_1_3
    } else {
        z80::Profile::SJASMPLUS_1_24_0
    };
    let parsed = match z80::parse(src.text, dialect) {
        Ok(v) => v,
        Err(e) => return failure(uri, format!("{e:?}")),
    };
    let mut out = diagnostics(uri, &parsed);
    if let Some(file) = SourceFile::cast(parsed.tree().root()) {
        for line in file.lines() {
            for statement in line.statements() {
                use z80::ast::Statement;
                let word = match statement {
                    Statement::Instruction(i) => i.mnemonic(),
                    Statement::Directive(d) => d.keyword(),
                    _ => None,
                };
                if let Some(t) = word {
                    crate::hover::record(&mut out, uri, p, &t, 0)
                }
            }
            let Some(token) = line.label().and_then(|l| l.name()) else {
                continue;
            };
            out.symbols.push(Located {
                uri: uri.into(),
                bytes: bytes(line.syntax().text_range()),
                value: Symbol {
                    name: token.text().into(),
                    selection: bytes(token.text_range()),
                },
            });
        }
    }
    out
}

/// Analyse one PasmoNext file, for a host that has only those.
pub(crate) fn inspect_pasmonext(source: &Source<'_>) -> Analysis {
    analyze(source, Profile::PasmoNext013, z80_findings)
}

fn amos_symbol(node: SyntaxNode) -> Option<(Symbol, SymbolKind)> {
    use amos::ast::{Assignment, DefFn, Expression, LabelDef, Procedure, View};
    use amos::kinds;

    let (token, kind) = match node.kind() {
        kinds::ASSIGNMENT => {
            let Expression::Name(name) = Assignment::cast(node)?.target()? else {
                return None;
            };
            return Some((
                Symbol {
                    name: name.syntax().text().into(),
                    selection: bytes(name.syntax().text_range()),
                },
                SymbolKind::Variable,
            ));
        }
        kinds::PROCEDURE => (Procedure::cast(node)?.name()?, SymbolKind::Procedure),
        kinds::DEF_FN => (DefFn::cast(node)?.name()?, SymbolKind::Function),
        kinds::LABEL_DEF => (LabelDef::cast(node)?.token()?, SymbolKind::Label),
        _ => return None,
    };
    let name = if kind == SymbolKind::Label {
        token.text().trim_end_matches(':')
    } else {
        token.text()
    };
    let start = bytes(token.text_range()).start;
    Some((
        Symbol {
            name: name.into(),
            selection: start..start + name.len(),
        },
        kind,
    ))
}
pub(crate) fn failure(uri: &str, message: String) -> Findings {
    Findings {
        diagnostics: vec![warning(uri, "analysis-failed", message)],
        ..Default::default()
    }
}
