//! Completion and signature help from Rust, with `|` for the caret.
use lang198x_analysis::*;

fn at<T>(
    marked: &str,
    profile: Profile,
    ask: impl FnOnce(&OutlineAnalysis, &Source, usize) -> T,
) -> T {
    let caret = marked.find('|').expect("a caret");
    let text = marked.replacen('|', "", 1);
    let source = Source {
        uri: "file:///a.amos.txt",
        text: &text,
        revision: 4,
        language: "amos",
    };
    ask(&inspect_with_outline(&source, profile, &[]), &source, caret)
}
fn complete(marked: &str) -> Vec<Completion> {
    at(marked, Profile::AmosPro200, |a, s, i| a.completions(s, i))
}
fn labels(marked: &str) -> Vec<String> {
    complete(marked).into_iter().map(|c| c.label).collect()
}
/// The text after choosing `label`.
fn accept(marked: &str, label: &str) -> String {
    let found = complete(marked);
    let item = found
        .iter()
        .find(|c| c.label == label)
        .unwrap_or_else(|| panic!("no {label} in {marked:?}"));
    let caret = marked.find('|').unwrap();
    assert!(item.replace.start <= caret && caret <= item.replace.end);
    let mut text = marked.replacen('|', "", 1);
    text.replace_range(item.replace.clone(), &item.label);
    text
}
fn offers(marked: &str, label: &str) -> bool {
    labels(marked).iter().any(|l| l == label)
}
/// The active form, with its active value in angle brackets.
fn help(marked: &str) -> Option<String> {
    let help = at(marked, Profile::AmosPro200, |a, s, i| {
        a.signature_help(s, i)
    })?;
    let form = &help.signatures[help.active_signature];
    let value = form.parameters[help.active_parameter].clone();
    let mut label = form.label.clone();
    label.insert(value.end, '>');
    label.insert(value.start, '<');
    Some(label)
}

#[test]
fn accepted_text_replaces_what_was_typed() {
    for (before, label, after) in [
        ("Pri|", "Print", "Print"),
        ("Pri|nt 1", "Print", "Print 1"),
        ("cls : screen op| 1", "Screen Open", "cls : Screen Open 1"),
        ("Scr|een Open 1", "Screen Open", "Screen Open 1"),
        ("If A=1 Then Pr|", "Print", "If A=1 Then Print"),
        ("10 Got|", "Goto", "10 Goto"),
        ("Print \"é🦀\"+Up|", "Upper$", "Print \"é🦀\"+Upper$"),
        ("Score=1\nPrint sc|+1", "Score", "Score=1\nPrint Score+1"),
        ("Score=1\r\n|\r\nEnd", "Score", "Score=1\r\nScore\r\nEnd"),
        ("Ink 1,Rn|", "Rnd", "Ink 1,Rnd"),
        ("X Mou|=3", "X Mouse", "X Mouse=3"),
    ] {
        assert_eq!(accept(before, label), after, "{before}");
    }
}

#[test]
fn only_what_fits_the_place() {
    // Statements and functions stay apart.
    assert!(offers("Scr|", "Screen Open"));
    assert!(!offers("Print Scr|", "Screen Open"));
    assert!(offers("Print Scr|", "Screen Width"));
    assert!(!offers("Scr|", "Screen Width"));
    assert!(offers("A=Not Rn|", "Rnd"));
    // Nothing in a comment or a string, where a number is being typed, or where
    // only an operator could follow.
    for quiet in [
        "Rem Pri|",
        "' Pri|",
        "Print \"Pri|",
        "Print \"Pri|nt\"",
        "Print 1|",
        "Print $F|",
        "Print 3 Pri|",
        "Print A Pri|",
        "Procedure Pri|",
        "Dim Pri|",
        "Wait Vbl Pri|",
        "Procedure A[Pri|",
    ] {
        assert_eq!(labels(quiet), [""; 0], "{quiet}");
    }
}

#[test]
fn joining_words_follow_a_value() {
    assert_eq!(labels("If A=1 The|"), ["Then"]);
    assert_eq!(
        labels("For I=1 |"),
        ["And", "Mod", "Or", "Step", "To", "Xor"]
    );
    assert_eq!(labels("A=(1+2) |"), ["And", "Mod", "Or", "Xor"]);
    assert_eq!(labels("If A$=\"x\" Then B=1 T|"), [""; 0]);
    for quiet in ["Shared A |", "Goto L |", "Cls : FOO |", "Print 1 Th|"] {
        assert_eq!(labels(quiet), [""; 0], "{quiet}");
    }
}

#[test]
fn names_follow_their_scope() {
    let listing = |inner: &str, outer: &str| {
        format!(
            "Global ZOWN\nZOWN=1 : ZUT=2 : ZARE=3\nZap:\nProcedure ZOOT[ZELL]\n \
             Shared ZARE\n ZADE=4\n Below:\n {inner}\nEnd Proc\n{outer}\n"
        )
    };
    let names = |marked: String| -> Vec<String> {
        complete(&marked)
            .into_iter()
            .filter(|c| !matches!(c.kind, CompletionKind::Command | CompletionKind::Function))
            .map(|c| c.label)
            .collect()
    };
    assert_eq!(
        names(listing("Print Z|", "")),
        ["ZADE", "ZARE", "ZELL", "ZOWN"]
    );
    assert_eq!(names(listing("", "Print Z|")), ["ZARE", "ZOWN", "ZUT"]);
    assert_eq!(names(listing("", "Z|")), ["ZARE", "ZOOT", "ZOWN", "ZUT"]);
    assert_eq!(names(listing("Shared Z|", "")), ["ZARE", "ZOWN", "ZUT"]);
    assert_eq!(names(listing("Goto |", "")), ["Below"]);
    assert_eq!(names(listing("", "On X Gosub Zap,Z|")), ["Zap"]);
    assert_eq!(names(listing("", "Proc Z|")), ["ZOOT"]);
    // `End Proc` has not been typed yet.
    assert_eq!(
        names("OUT=1\nProcedure P\n OURS=2\n Print OU|".into()),
        ["OURS"]
    );
}

#[test]
fn names_come_from_what_sets_them() {
    let kinds = |marked: &str, kind| {
        complete(marked)
            .into_iter()
            .filter(|c| c.kind == kind)
            .map(|c| c.label)
            .collect::<Vec<_>>()
    };
    let text = "Input ZA$ : Read ZB : Dim ZC(3) : For ZD=1 To 3 : ZE=1 : Print ZF\nPrint Z|";
    assert_eq!(
        kinds(text, CompletionKind::Variable),
        ["ZA$", "ZB", "ZC", "ZD", "ZE"]
    );
    assert_eq!(
        kinds("Def Fn TWICE(A)=A*2\nPrint Fn T|", CompletionKind::Function),
        ["TWICE"]
    );
    // The word at the caret does not suggest itself, and a rename shows at once.
    assert_eq!(labels("Bonus| =1"), [""; 0]);
    assert_eq!(labels("Loot=1\nGoto Lo|\nLoot2:"), ["Loot2"]);
    assert_eq!(
        kinds("Score=1:SCORE=2\nPrint Sc|", CompletionKind::Variable),
        ["Score"]
    );
    assert_eq!(labels("10 Cls\n100 Cls\nGoto 1|"), ["10", "100"]);
}

#[test]
fn signature_help_follows_the_caret() {
    for (marked, expected) in [
        ("Ink |", "Ink <number>"),
        ("Ink 1,|", "Ink number, <number>"),
        ("Ink 1,2,|", "Ink number, number, <number>"),
        ("Ink 1|,2,3", "Ink <number>, number, number"),
        ("Ink 1,Rnd(|", "Rnd(<number>)"),
        ("Ink 1,Rnd(3)|", "Ink number, <number>"),
        ("A$=Left$(\"a,(b\",|", "Left$(text, <number>)"),
        ("Bar 1,2 To |", "Bar number, number To <number>, number"),
        ("Cls : Ink 1,|", "Ink number, <number>"),
    ] {
        assert_eq!(help(marked).as_deref(), Some(expected), "{marked}");
    }
    for none in [
        "In|k 1",
        "Ink 1,2,3,|",
        "Ink 1 : |",
        "Rem Ink |",
        "Wait Vbl |",
        "Print |",
        "Goto |",
        "Print Rnd(3)|",
        "Ink 1\n|",
        "Score=|",
    ] {
        assert_eq!(help(none), None, "{none}");
    }
}

#[test]
fn hover_documentation_is_shared() {
    let print = complete("Prin|").remove(0);
    assert_eq!(print.label, "Print");
    assert!(print.documentation.unwrap().summary.contains("text cursor"));
    let cls = at("Cls |", Profile::AmosPro200, |a, s, i| {
        a.signature_help(s, i)
    })
    .unwrap();
    assert!(
        cls.documentation
            .unwrap()
            .summary
            .contains("Clear the screen")
    );
}

#[test]
fn other_profiles_and_old_snapshots_get_nothing() {
    for profile in [
        Profile::PasmoNext013,
        Profile::SjasmPlus124,
        Profile::Ca65(Cpu::Mos6502),
    ] {
        assert_eq!(at("Pr|", profile, |a, s, i| a.completions(s, i)), []);
        assert_eq!(at("Ink |", profile, |a, s, i| a.signature_help(s, i)), None);
    }
    let old = Source {
        uri: "a",
        text: "Ink 1",
        revision: 1,
        language: "amos",
    };
    let new = Source { revision: 2, ..old };
    let analysis = inspect_with_outline(&old, Profile::AmosPro200, &[]);
    assert_eq!(analysis.completions(&new, 2), []);
    assert_eq!(analysis.signature_help(&new, 5), None);
    assert!(analysis.signature_help(&old, 5).is_some());
}

#[test]
fn any_caret_in_a_broken_listing_is_safe() {
    let text =
        "Procedure É[A\n If A=\"🦀 Then Ink ,,(\n Def Fn : On Goto ]]\r\nEnd Proc[ : '\n'x\n10";
    let source = Source {
        uri: "a",
        text,
        revision: 1,
        language: "amos",
    };
    let analysis = inspect_with_outline(&source, Profile::AmosPro200, &[]);
    for at in 0..=text.len() + 1 {
        for item in analysis.completions(&source, at) {
            assert!(item.replace.contains(&at) || item.replace.end == at);
            assert!(!text[item.replace].contains(['\r', '\n']));
        }
        let _ = analysis.signature_help(&source, at);
    }
}
