//! Translate front-end facts without interpreting source a second time.
use super::*;
use lang198x_amos::{
    self as amos,
    syntax::{DiagnosticKind, Parse, SyntaxElement, TextRange},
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
    analyze(source, profile, |src, p| {
        let uri = src.uri;
        match p {
            Profile::Ca65(cpu) => crate::ca65::inspect(src, cpu),
            Profile::AmosPro200 => {
                use amos::ast::{Assignment, Expression, View};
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
                    let Some(a) = Assignment::cast(node) else {
                        continue;
                    };
                    let Some(Expression::Name(name)) = a.target() else {
                        continue;
                    };
                    out.symbols.push(Located {
                        uri: uri.into(),
                        bytes: bytes(a.syntax().text_range()),
                        value: Symbol {
                            name: name.syntax().text().into(),
                            selection: bytes(name.syntax().text_range()),
                        },
                    });
                }
                out
            }
            Profile::PasmoNext013 | Profile::SjasmPlus124 => {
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
        }
    })
}
pub(crate) fn failure(uri: &str, message: String) -> Findings {
    Findings {
        diagnostics: vec![warning(uri, "analysis-failed", message)],
        ..Default::default()
    }
}
