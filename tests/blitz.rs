//! AmiBlitz 3 and Blitz Basic 2 from Rust, with `|` for the caret.
use lang198x_analysis::*;

const AMI: Profile = Profile::AmiBlitz3150;
const BASIC: Profile = Profile::BlitzBasic210;

fn at<T>(
    profile: Profile,
    marked: &str,
    ask: impl FnOnce(&OutlineAnalysis, &Source, usize) -> T,
) -> T {
    let caret = marked.find('|').expect("a caret");
    let text = marked.replacen('|', "", 1);
    let source = Source {
        uri: "file:///a.ab3",
        text: &text,
        revision: 4,
        language: "blitz",
    };
    ask(&inspect_with_outline(&source, profile, &[]), &source, caret)
}
fn complete(profile: Profile, marked: &str) -> Vec<Completion> {
    at(profile, marked, |a, s, i| a.completions(s, i))
}
fn labels(profile: Profile, marked: &str) -> Vec<String> {
    complete(profile, marked)
        .into_iter()
        .map(|c| c.label)
        .collect()
}
fn of(profile: Profile, kind: CompletionKind, marked: &str) -> Vec<String> {
    let found = complete(profile, marked).into_iter();
    found.filter(|c| c.kind == kind).map(|c| c.label).collect()
}
fn accept(profile: Profile, marked: &str, label: &str) -> String {
    let found = complete(profile, marked);
    let item = found
        .iter()
        .find(|c| c.label == label)
        .unwrap_or_else(|| panic!("no {label} in {marked:?}"));
    let mut text = marked.replacen('|', "", 1);
    text.replace_range(item.replace.clone(), &item.label);
    text
}
/// The active form, with its active value in angle brackets.
fn help(profile: Profile, marked: &str) -> Option<String> {
    let help = at(profile, marked, |a, s, i| a.signature_help(s, i))?;
    let form = &help.signatures[help.active_signature];
    let value = form.parameters[help.active_parameter].clone();
    let mut label = form.label.clone();
    label.insert(value.end, '>');
    label.insert(value.start, '<');
    Some(label)
}

#[test]
fn profiles_are_chosen_by_name_or_file() {
    let source = |uri| Source {
        uri,
        text: "",
        revision: 1,
        language: "",
    };
    let mut workspace = Workspace::default();
    assert_eq!(workspace.resolve(&source("a.ab3")), Ok(AMI));
    assert_eq!(workspace.resolve(&source("a.bb2")), Err(Problem::Ambiguous));
    workspace
        .associations
        .insert(".bb2".into(), "blitz-basic-2.10".into());
    assert_eq!(workspace.resolve(&source("a.bb2")), Ok(BASIC));
}

#[test]
fn diagnostics_say_how_sure_they_are() {
    let found = |text| {
        let source = Source {
            uri: "a",
            text,
            revision: 1,
            language: "blitz",
        };
        let found = inspect(&source, AMI, &[]).findings.diagnostics;
        found
            .into_iter()
            .map(|d| (d.value.code, matches!(d.value.severity, Severity::Hint)))
            .collect::<Vec<_>>()
    };
    assert_eq!(found("score.w=1\nNPrint score\n"), []);
    assert_eq!(found("score.w=\n"), [("invalid".to_string(), false)]);
    // A file that this one goes with may have the type.
    assert_eq!(found("ship.craft\n"), [("unknown".to_string(), true)]);
}

#[test]
fn the_outline_has_what_people_jump_to() {
    let text = "#width=320\nNEWTYPE .ship\n x.w\nEnd NEWTYPE\nMacro wipe\n Cls\nEnd Macro\n\
        Statement draw{n.w}\nEnd Statement\nFunction.w half{n.w}\n Function Return n/2\nEnd Function\n.start\n";
    let source = Source {
        uri: "a",
        text,
        revision: 1,
        language: "blitz",
    };
    let found = inspect_with_outline(&source, AMI, &[]);
    let symbols: Vec<_> = found
        .symbols()
        .map(|(s, kind)| (s.value.name.as_str(), kind))
        .collect();
    assert_eq!(
        symbols,
        [
            ("width", SymbolKind::Constant),
            ("ship", SymbolKind::Type),
            ("wipe", SymbolKind::Macro),
            ("draw", SymbolKind::Procedure),
            ("half", SymbolKind::Function),
            ("start", SymbolKind::Label),
        ]
    );
    for (symbol, _) in found.symbols() {
        assert_eq!(text[symbol.value.selection.clone()], symbol.value.name);
    }
}

#[test]
fn hover_shows_the_command() {
    let hover = |profile, text| {
        let source = Source {
            uri: "a",
            text,
            revision: 1,
            language: "blitz",
        };
        let found = inspect(&source, profile, &[]);
        found.hover(1).map(|d| d.value.syntax.to_string())
    };
    assert_eq!(
        hover(AMI, "LoadBank 1,\"a\"").as_deref(),
        Some("LoadBank bank#,filename$[,memtype]")
    );
    assert_eq!(
        hover(BASIC, "loadbank 1,\"a\"").as_deref(),
        Some("LoadBank word, text, long")
    );
    // It is only a name in AmiBlitz 3.
    assert_eq!(hover(AMI, "loadbank=1"), None);
}

#[test]
fn accepted_text_replaces_what_was_typed() {
    for (before, label, after) in [
        ("npr|", "NPrint", "NPrint"),
        ("NPr|int 1", "NPrint", "NPrint 1"),
        ("NPrint \"é🦀\":npr|", "NPrint", "NPrint \"é🦀\":NPrint"),
        ("If a=1 Then got|", "Goto", "If a=1 Then Goto"),
        ("a.w=1\nIf a the|", "Then", "a.w=1\nIf a Then"),
        ("For i=1 t|", "To", "For i=1 To"),
        ("End stat|", "Statement", "End Statement"),
        ("a=ab|", "Abs", "a=Abs"),
        (
            "name$=\"x\"\nNPrint na|",
            "name$",
            "name$=\"x\"\nNPrint name$",
        ),
        ("#width=320\na=#w|+1", "width", "#width=320\na=#width+1"),
        (
            "Macro wipe\nEnd Macro\n!w|",
            "wipe",
            "Macro wipe\nEnd Macro\n!wipe",
        ),
        ("Goto fin|\n.finish", "finish", "Goto finish\n.finish"),
    ] {
        for profile in [AMI, BASIC] {
            assert_eq!(accept(profile, before, label), after, "{before}");
        }
    }
}

#[test]
fn only_what_fits_the_place() {
    let has =
        |profile, marked: &str, label: &str| labels(profile, marked).iter().any(|l| l == label);
    assert!(has(AMI, "a=Pee|", "Peek") && !has(AMI, "Pee|", "Peek"));
    assert!(has(AMI, "Pok|", "Poke") && !has(AMI, "a=Pok|", "Poke"));
    assert!(has(AMI, "XIN|", "XINCLUDE") && has(AMI, "NEWT|", "NEWTYPE"));
    assert!(!has(AMI, "If a=1|", "Then"));
    assert!(has(AMI, "Use Bit|", "BitMap") && has(BASIC, "Free Sha|", "Shape"));
    assert!(!has(AMI, "Use npr|", "NPrint"));
    // Assembly is checked, and not suggested.
    assert!(!has(AMI, "MOV|", "MOVE"));
    for quiet in [
        "; npr|",
        "NPrint \"npr|",
        "a=12|",
        "a=$F|",
        "Dim npr|",
        "Statement npr|",
        "a=1 npr|",
    ] {
        for profile in [AMI, BASIC] {
            assert_eq!(labels(profile, quiet), [""; 0], "{quiet}");
        }
    }
}

#[test]
fn names_follow_their_scope() {
    use CompletionKind::{Constant, Label, Procedure, Type, Variable};
    let text = |inner: &str, outer: &str| {
        format!(
            "zone.w=1 : zoom.w=2\nNEWTYPE .zebra\n x.w\nEnd NEWTYPE\n#zinc=1\n\
             Statement zap{{zed.w}}\n SHARED zone\n zip.w=3\n {inner}\nEnd Statement\n\
             Function.w zoo{{a.w}}\n Function Return a\nEnd Function\n.zero\n'zig\n{outer}\n.zulu\n'zag\n"
        )
    };
    for profile in [AMI, BASIC] {
        assert_eq!(
            of(profile, Variable, &text("NPrint z|", "")),
            ["zed", "zip", "zone"]
        );
        assert_eq!(
            of(profile, Variable, &text("", "NPrint z|")),
            ["zone", "zoom"]
        );
        assert_eq!(of(profile, Procedure, &text("", "z|")), ["zap"]);
        assert_eq!(of(profile, Procedure, &text("", "a=z|")), ["zoo"]);
        // A procedure must come before its use, and a label need not.
        assert_eq!(of(profile, Procedure, &text("a=z|", "")), [""; 0]);
        assert_eq!(of(profile, Label, &text("", "Goto z|")), ["zero", "zulu"]);
        assert_eq!(of(profile, Label, &text("", "Goto 'z|")), ["zig"]);
        assert_eq!(of(profile, Type, &text("", "ship.z|")), ["zebra"]);
        assert_eq!(of(profile, Constant, &text("", "NPrint #z|")), ["zinc"]);
    }
}

#[test]
fn signature_help_follows_the_caret() {
    for (profile, marked, expected) in [
        (AMI, "LoadBank |", "LoadBank <bank#>, filename$"),
        (
            AMI,
            "LoadBank 1,\"a,b\",|",
            "LoadBank bank#, filename$, <memtype>",
        ),
        (AMI, "LoadBank 1,Peek.w(|", "Peek(<Address>)"),
        (AMI, "NPrint 1,2,|", "NPrint <value>, ..."),
        (BASIC, "loadbank 1,|", "LoadBank word, <text>"),
        (BASIC, "a$=Edit$(\"x\",|", "Edit$(text, <long>)"),
    ] {
        assert_eq!(help(profile, marked).as_deref(), Some(expected), "{marked}");
    }
    for none in [
        "Load|Bank 1",
        "LoadBank 1:|",
        "; LoadBank |",
        "If |",
        "a=|",
        "LoadBank 1\n|",
    ] {
        assert_eq!(help(AMI, none), None, "{none}");
    }
}

#[test]
fn any_caret_in_a_broken_program_is_safe() {
    let text = "Statement É{a.\n If a=\"🦀 Then !x{,(\n NEWTYPE . : 'q\r\nEnd Function[ ; x\n#=\n?\\.w `1 @@\n$F";
    for profile in [AMI, BASIC] {
        let source = Source {
            uri: "a",
            text,
            revision: 1,
            language: "blitz",
        };
        let analysis = inspect_with_outline(&source, profile, &[]);
        for at in 0..=text.len() + 1 {
            for item in analysis.completions(&source, at) {
                assert!(item.replace.start <= at && at <= item.replace.end);
                assert!(!text[item.replace].contains(['\r', '\n']));
            }
            let _ = analysis.signature_help(&source, at);
        }
    }
}
