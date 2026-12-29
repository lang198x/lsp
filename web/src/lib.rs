//! JSON binding for the shared PasmoNext project analysis.

use lang198x_analysis::pasmonext_project::{AssemblerDiagnostic, AssemblerReport, inspect_project};
use lang198x_analysis::{Severity, Source};
use serde::Deserialize;
use serde_json::json;
use wasm_bindgen::prelude::*;

#[derive(Deserialize)]
struct Project {
    revision: u64,
    files: Vec<File>,
    report: Option<Report>,
}

#[derive(Deserialize)]
struct File {
    uri: String,
    text: String,
    revision: u64,
}

#[derive(Deserialize)]
struct Report {
    revision: u64,
    diagnostics: Vec<Diagnostic>,
}

#[derive(Deserialize)]
struct Diagnostic {
    code: String,
    message: String,
    location: Option<(String, usize)>,
}

/// Analyse unsaved PasmoNext files. The request and result are JSON strings.
/// Returns `undefined` for an invalid request. See the package README for the schema.
#[wasm_bindgen]
pub fn inspect_pasmonext(request: &str) -> Option<String> {
    let project: Project = serde_json::from_str(request).ok()?;
    let files: Vec<_> = project
        .files
        .iter()
        .map(|file| Source {
            uri: &file.uri,
            text: &file.text,
            revision: file.revision,
            language: "z80",
        })
        .collect();
    let diagnostics: Vec<_> = project
        .report
        .iter()
        .flat_map(|report| &report.diagnostics)
        .map(|raw| AssemblerDiagnostic {
            code: &raw.code,
            message: &raw.message,
            location: raw
                .location
                .as_ref()
                .map(|(uri, line)| (uri.as_str(), *line)),
        })
        .collect();
    let report = project.report.as_ref().map(|report| AssemblerReport {
        revision: report.revision,
        diagnostics: &diagnostics,
    });
    let out = inspect_project(project.revision, &files, report);
    let files: Vec<_> =
        out.files
            .into_iter()
            .map(|file| {
                let hovers: Vec<_> = file
                    .findings
                    .hovers
                    .iter()
                    .map(|hover| {
                        json!({
                            "bytes": hover.bytes,
                            "syntax": hover.value.syntax, "summary": hover.value.summary,
                            "appliesTo": hover.value.applies_to, "reference": hover.value.reference,
                        })
                    })
                    .collect();
                let diagnostics: Vec<_> = file.findings.diagnostics.iter().map(|item| json!({
            "bytes": item.bytes, "code": item.value.code, "message": item.value.message,
            "severity": match item.value.severity {
                Severity::Error => "error", Severity::Warning => "warning",
                Severity::Information => "information", Severity::Hint => "hint",
            },
        })).collect();
                let symbols: Vec<_> = file.findings.symbols.iter().map(|item| json!({
            "bytes": item.bytes, "name": item.value.name, "selection": item.value.selection,
        })).collect();
                json!({"uri": file.uri, "revision": file.revision, "hovers": hovers,
            "diagnostics": diagnostics, "symbols": symbols})
            })
            .collect();
    let assembly = out.assembly.map(|items| {
        items.iter().map(|item| json!({
        "code": item.raw.code, "message": item.raw.message, "location": item.raw.location,
        "bytes": item.range.as_ref().map(|range| &range.bytes), "explanation": item.explanation,
    })).collect::<Vec<_>>()
    });
    Some(json!({"revision": out.revision, "files": files, "assembly": assembly}).to_string())
}
