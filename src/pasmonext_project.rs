//! PasmoNext source analysis for hosts with an in-memory project and a separate assembler.

use crate::{Analysis, Located, Profile, Source, inspect};

/// An authoritative diagnostic from the host's assembler.
pub struct AssemblerDiagnostic<'a> {
    /// Stable code supplied by the assembler.
    pub code: &'a str,
    /// Original, unmodified assembler message.
    pub message: &'a str,
    /// Original source URI and one-based line. The host maps flattened includes
    /// or expansion locations before supplying them here.
    pub location: Option<(&'a str, usize)>,
}

/// Diagnostics returned by assembling a particular project snapshot.
pub struct AssemblerReport<'a> {
    /// Revision of the full file set that the assembler saw.
    pub revision: u64,
    /// Empty when the assembler returned no diagnostics.
    pub diagnostics: &'a [AssemblerDiagnostic<'a>],
}

/// Optional context alongside an assembler diagnostic.
pub struct ExplainedDiagnostic<'a> {
    /// The original diagnostic, including its unchanged message.
    pub raw: &'a AssemblerDiagnostic<'a>,
    /// Whole-line range in the current source when its location can be mapped.
    pub range: Option<Located<()>>,
    /// Learner-facing explanation when the assembler diagnostic is recognised.
    pub explanation: Option<&'static str>,
}

/// Parser findings and optional assembler feedback for an in-memory project.
pub struct ProjectAnalysis<'a> {
    /// Host revision for this full file set.
    pub revision: u64,
    /// Per-file parse findings, outlines and hover ranges, in input order.
    pub files: Vec<Analysis>,
    /// Feedback from the matching build, if supplied. `Some` with an empty
    /// vector means the build reported no diagnostics.
    pub assembly: Option<Vec<ExplainedDiagnostic<'a>>>,
}

/// Inspect the host's editable PasmoNext files, including unsaved companions.
///
/// Supply one snapshot per URI. Advance `revision` whenever any file changes
/// and discard results for older project revisions. Each file keeps its own
/// revision from [`Source`]. Files are parsed individually, before expansion.
/// The assembler owns include resolution, label visibility and build validity.
pub fn inspect_project<'a>(
    revision: u64,
    files: &[Source<'_>],
    report: Option<AssemblerReport<'a>>,
) -> ProjectAnalysis<'a> {
    ProjectAnalysis {
        revision,
        files: files
            .iter()
            .map(|file| inspect(file, Profile::PasmoNext013, &[]))
            .collect(),
        assembly: report
            .filter(|report| report.revision == revision)
            .map(|report| {
                report
                    .diagnostics
                    .iter()
                    .map(|raw| ExplainedDiagnostic {
                        raw,
                        range: raw.location.and_then(|(uri, line)| {
                            let source = files.iter().find(|file| file.uri == uri)?;
                            line_range(source, line)
                        }),
                        explanation: undefined_symbol(raw),
                    })
                    .collect()
            }),
    }
}

fn line_range(source: &Source<'_>, line: usize) -> Option<Located<()>> {
    let mut lines = source.text.split('\n');
    let mut start = 0;
    for _ in 0..line.checked_sub(1)? {
        start += lines.next()?.len() + 1;
    }
    let text = lines.next()?;
    let text = text.strip_suffix('\r').unwrap_or(text);
    Some(Located {
        uri: source.uri.into(),
        bytes: start..start + text.len(),
        value: (),
    })
}

fn undefined_symbol(raw: &AssemblerDiagnostic<'_>) -> Option<&'static str> {
    if raw.code != "AssemblyError" {
        return None;
    }
    // Asm198x currently uses this generic code for several failures. Match
    // the confirmed message form and keep the original for every diagnostic.
    let name = raw
        .message
        .strip_prefix("Symbol '")?
        .strip_suffix("' is undefined")?;
    (!name.is_empty() && !name.contains('\'')).then_some(
        "The assembler could not find a definition for this name. Check the spelling and whether the file that defines it is included.",
    )
}
