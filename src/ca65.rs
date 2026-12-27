//! Run the front end on the unsaved root only. Never read a path supplied by a listing.
use super::*;
use adapters::{bytes, failure, finding, warning};
use lang198x_ca65::{
    self as ca,
    ast::{Expr, NameRef, Statement, View},
    expand::{Expander, Host, Limits},
    syntax::{FileId, Span, TextId},
};

#[derive(Default)]
struct Buffer {
    unresolved: bool,
    line: Option<u32>,
    stopped_at: Option<u32>,
}
impl Buffer {
    fn stop(&mut self) {
        if !self.unresolved {
            self.stopped_at = self.line;
        }
        self.unresolved = true;
    }
}
impl Host for Buffer {
    fn reading(&mut self, r: &ca::expand::Reading) {
        self.line = r.at.filter(|l| l.file.get() == 0).map(|l| l.line);
    }
    fn evaluate(&mut self, e: &Expr) -> Result<i64, String> {
        // Only decimal literals can be decided without assembler state.
        if let Expr::Literal(value) = e
            && let Some(n) = value.token().and_then(|t| t.text().parse().ok())
        {
            return Ok(n);
        }
        self.stop();
        Err("requires assembler state".into())
    }
    fn is_defined(&mut self, _: &NameRef) -> bool {
        self.stop();
        false
    }
    fn is_referenced(&mut self, _: &NameRef) -> bool {
        self.stop();
        false
    }
    fn is_constant(&mut self, _: &Expr) -> bool {
        self.stop();
        false
    }
    fn include(&mut self, _: &str, _: FileId) -> Option<String> {
        self.stop();
        None
    }
    fn package(&mut self, _: &str) -> Option<String> {
        self.stop();
        None
    }
}

// Mode changes can make the expander reparse a source line as an expansion.
// Accept only exact copies at an established root position.
fn root_offset(exp: &Expander, starts: &[usize], span: Span) -> Option<usize> {
    let loc = exp.locate(span)?;
    if loc.file.get() != 0 {
        return None;
    }
    starts
        .get(loc.line as usize - 1)?
        .checked_add(loc.column as usize - 1)
}

pub fn inspect(src: &Source<'_>, cpu: Cpu) -> Findings {
    let mut limits = Limits::default();
    limits.lines = 50000;
    limits.expanded_bytes = 2 * 1024 * 1024;
    limits.macro_depth = 32;
    let profile = ca::Profile::CA65_2_19_6502.with_cpu(cpu);
    let Ok(mut exp) = Expander::with_limits(src.text, profile, limits) else {
        return failure(src.uri, "Cannot expand this buffer".into());
    };
    let mut starts = vec![0];
    starts.extend(src.text.match_indices('\n').map(|(i, _)| i + 1));
    let mut out = Findings::default();
    let mut host = Buffer::default();
    let mut generated = false;
    let uri = src.uri;
    while let Some(active) = exp.next_line(&mut host) {
        if host.unresolved {
            break;
        }
        let line = active.line();
        let span = active.span();
        let Some(start) = root_offset(&exp, &starts, span) else {
            generated = true;
            continue;
        };
        let end = start + line.syntax().text().len();
        if !exp.macro_frames(span).is_empty()
            || src.text.get(start..end) != Some(line.syntax().text())
        {
            generated = true;
            continue;
        }
        let Some(base) = start.checked_sub(bytes(span.range()).start) else {
            generated = true;
            continue;
        };
        out.active_cpus.push(Located {
            uri: uri.into(),
            bytes: start..end,
            value: active.cpu(),
        });
        if let Some(name) = line.label().and_then(|l| l.name()) {
            let r = bytes(name.syntax().text_range());
            out.symbols.push(Located {
                uri: uri.into(),
                bytes: start..end,
                value: Symbol {
                    name: name.text(),
                    selection: base + r.start..base + r.end,
                },
            });
        }
        let token = match line.statement() {
            Some(Statement::Instruction(i)) => i.mnemonic(),
            Some(Statement::Command(c)) => c.word(),
            _ => None,
        };
        if let Some(t) = token {
            crate::hover::record(&mut out, uri, Profile::Ca65(active.cpu()), &t, base)
        }
    }
    for (id, d) in exp.diagnostics() {
        let span = Span::new(*id, d.range());
        let r = bytes(d.range());
        let mapped = match *id {
            TextId::File(f) if f.get() == 0 => Some(r),
            TextId::Expansion(e) if exp.macro_frames(span).is_empty() => {
                let offset = root_offset(&exp, &starts, span);
                offset
                    .filter(|&i| {
                        exp.provenance()
                            .get(e)
                            .and_then(|x| x.text().get(r.clone()))
                            .is_some_and(|s| Some(s) == src.text.get(i..i + r.len()))
                    })
                    .map(|i| i..i + r.len())
            }
            _ => None,
        };
        if let Some(range) = mapped {
            if host.stopped_at.is_none_or(|line| {
                range.start < starts.get(line as usize - 1).copied().unwrap_or(0)
            }) {
                out.diagnostics.push(finding(uri, d, range))
            }
        } else {
            generated = true;
        }
    }
    if generated {
        out.diagnostics.push(warning(
            uri,
            "unresolved-context",
            "Generated ca65 text without a direct source mapping is omitted.".into(),
        ));
    }
    if host.unresolved {
        let mut note=warning(uri,"unresolved-context","Partial ca65 analysis stops here. This source requires an external file or assembler state.".into());
        if let Some(line) = host.stopped_at {
            let i = line as usize - 1;
            if let Some(&start) = starts.get(i) {
                let end = starts.get(i + 1).copied().unwrap_or(src.text.len());
                note.bytes = start..start + src.text[start..end].trim_end().len();
            }
        }
        out.diagnostics.push(note);
    }
    out
}
