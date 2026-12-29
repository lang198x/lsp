//! Exercise the PasmoNext host API with a small two-file Meteor Storm project.

use lang198x_analysis::pasmonext_project::{AssemblerDiagnostic, AssemblerReport, inspect_project};
use lang198x_analysis::{Profile, Source, inspect};

fn main() {
    let mut files = [
        Source {
            uri: "meteor-storm.asm",
            language: "z80",
            revision: 1,
            text: " org $8000\n call asset\n ret\n include \"assets.inc\"\n",
        },
        Source {
            uri: "assets.inc",
            language: "z80",
            revision: 1,
            text: "; é\r\nasset: call missing_label\r\n",
        },
    ];
    // The browser assembler reports this error after resolving the include.
    let raw = [AssemblerDiagnostic {
        code: "AssemblyError",
        message: "Symbol 'missing_label' is undefined",
        location: Some(("assets.inc", 2)),
    }];
    let failed = || AssemblerReport {
        revision: 1,
        diagnostics: &raw,
    };
    let first = inspect_project(1, &files, Some(failed()));
    let feedback = &first.assembly.as_ref().unwrap()[0];
    assert_eq!(feedback.raw.message, "Symbol 'missing_label' is undefined");
    assert!(feedback.explanation.is_some());
    let range = feedback.range.as_ref().unwrap();
    assert_eq!(range.uri, "assets.inc");
    assert_eq!(
        &files[1].text[range.bytes.clone()],
        "asset: call missing_label"
    );
    assert_eq!(first.files[1].revision, 1);
    let call = files[1].text.find("call").unwrap();
    let hover = first.files[1].hover(call).unwrap();
    assert_eq!(hover.value.syntax, "CALL [condition,] address");
    assert!(hover.value.reference.contains("UM0080") || hover.value.reference.contains("um0080"));
    let standalone = inspect(&files[1], Profile::PasmoNext013, &[]);
    assert_eq!(standalone.hover(call), Some(hover));
    assert!(standalone.findings.diagnostics.is_empty());

    files[1].text = "asset: lddx a,1\n";
    files[1].revision = 2;
    assert!(
        inspect_project(2, &files, Some(failed()))
            .assembly
            .is_none()
    );
    let typo = [AssemblerDiagnostic {
        code: "AssemblyError",
        message: "`lddx` has no form for these operands",
        location: Some(("assets.inc", 1)),
    }];
    let second = inspect_project(
        2,
        &files,
        Some(AssemblerReport {
            revision: 2,
            diagnostics: &typo,
        }),
    );
    let feedback = &second.assembly.as_ref().unwrap()[0];
    assert_eq!(
        feedback.raw.message,
        "`lddx` has no form for these operands"
    );
    assert!(feedback.explanation.is_none());
    assert_eq!(feedback.range.as_ref().unwrap().bytes, 0..15);
    assert!(second.files[1].hover(7).is_none());

    files[1].text = "asset: ret\n";
    files[1].revision = 3;
    let built = inspect_project(
        3,
        &files,
        Some(AssemblerReport {
            revision: 3,
            diagnostics: &[],
        }),
    );
    assert_eq!(built.revision, 3);
    assert_eq!(built.files[0].revision, 1);
    assert_eq!(built.files[1].revision, 3);
    assert!(built.assembly.unwrap().is_empty());
    assert_eq!(built.files[1].findings.symbols[0].value.name, "asset");
}

#[test]
fn project_snapshots() {
    main();
}
