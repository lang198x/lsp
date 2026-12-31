use lang198x_analysis::*;
#[test]
fn host_without_protocol() {
    let s = Source {
        uri: "file:///a/main.asm",
        text: "start:",
        revision: 3,
        language: "z80",
    };
    let mut a = Workspace::default();
    let mut b = Workspace::default();
    assert_eq!(a.resolve(&s), Err(Problem::Ambiguous));
    a.associations
        .insert(".asm".into(), "pasmonext-0.1.3".into());
    b.associations
        .insert(".asm".into(), "sjasmplus-1.24.0".into());
    assert_eq!(b.resolve(&s), Ok(Profile::SjasmPlus124));
    let result = analyze(&s, a.resolve(&s).unwrap(), |src, p| {
        assert_eq!(p, Profile::PasmoNext013);
        Findings {
            symbols: vec![Located {
                uri: src.uri.into(),
                bytes: 0..src.text.len(),
                value: Symbol {
                    name: "start".into(),
                    selection: 0..5,
                },
            }],
            ..Default::default()
        }
    });
    assert_eq!(result.revision, 3);
    assert_eq!(result.findings.symbols[0].bytes, 0..6);
    a.documents.insert(s.uri.into(), "unknown".into());
    assert_eq!(a.resolve(&s), Err(Problem::Unknown("unknown".into())));
    assert_eq!(
        a.resolve(&Source {
            uri: "example.amos.txt",
            ..s
        }),
        Ok(Profile::AmosPro200)
    );
    assert_eq!(
        a.resolve(&Source {
            uri: "example.AMOS",
            ..s
        }),
        Err(Problem::Native)
    );
}

#[test]
fn pasmonext_agrees_with_assembler_expander() {
    use lang198x_z80_asm::{
        Profile as Dialect,
        ast::Expr,
        expand::{Expander, Host, Program},
    };
    struct Plain;
    impl Host for Plain {
        fn evaluate(&mut self, _: &Expr) -> Result<i64, String> {
            unreachable!()
        }
        fn set_counter(&mut self, _: &str, _: i64) {
            unreachable!()
        }
    }
    for text in ["start: ld a,(\n", "start: nop\n", "  ld a,1 : nop\n"] {
        let program = Program::load("main.asm", text, Dialect::PASMONEXT_0_1_3, |_| None).unwrap();
        let mut program = Expander::new(program, Dialect::PASMONEXT_0_1_3).unwrap();
        while program.next_line(&mut Plain).is_some() {}
        let result = inspect(
            &Source {
                uri: "main.asm",
                language: "z80",
                revision: 2,
                text,
            },
            Profile::PasmoNext013,
            &[],
        );
        let found = &result.findings.diagnostics;
        assert_eq!(found.len(), program.diagnostics().len());
        for (item, (_, original)) in found.iter().zip(program.diagnostics()) {
            assert_eq!(item.value.message, original.message());
            assert_eq!(
                item.bytes,
                original.range().start().to_usize()..original.range().end().to_usize()
            );
        }
    }
}

#[test]
fn check_amos_opening_examples() {
    for (text, errors) in [
        ("Cls 0\nPrint \"Hello\"\nWait Key\nEnd\n", 0),
        ("Cls 0\nPrit \"Hello\"\nWait Key\nEnd\n", 2),
    ] {
        let result = inspect(
            &Source {
                uri: "message.amos.txt",
                language: "amos",
                revision: 1,
                text,
            },
            Profile::AmosPro200,
            &[],
        );
        assert_eq!(result.findings.diagnostics.len(), errors);
        if errors != 0 {
            assert_eq!(result.findings.diagnostics[0].bytes, 6..10);
        }
    }
}

fn ca(text: &str) -> Analysis {
    inspect(
        &Source {
            uri: "game.ca65",
            language: "ca65",
            revision: 1,
            text,
        },
        Profile::Ca65(Cpu::Mos6502),
        &[],
    )
}
#[test]
fn all_published_ca65_modes_are_selectable() {
    let s = Source {
        uri: "file:///game.asm",
        text: "; comment\n",
        language: "asm",
        revision: 2,
    };
    let mut w = Workspace::default();
    assert_eq!(w.resolve(&s), Err(Problem::Ambiguous));
    for cpu in Cpu::ALL {
        w.documents
            .insert(s.uri.into(), format!("ca65:{}", cpu.name()));
        let profile = w.resolve(&s).unwrap();
        assert_eq!(profile, Profile::Ca65(cpu));
        assert!(inspect(&s, profile, &[]).findings.diagnostics.is_empty());
    }
    w.documents.insert(s.uri.into(), "ca65:fiction".into());
    assert!(matches!(w.resolve(&s), Err(Problem::Unknown(_))));
}
#[test]
fn cpu_stack_restores_context_and_translates_reparsed_ranges() {
    let text = "start: lda #1\r\n.pushcpu\r\n.setcpu \"65816\"\r\nfarcall: jsl $123456\r\n.popcpu\r\nback: lda #2\r\n";
    let a = ca(text);
    assert!(a.findings.diagnostics.is_empty());
    for (word, cpu) in [
        ("lda", Cpu::Mos6502),
        ("jsl", Cpu::Wdc65816),
        ("lda #2", Cpu::Mos6502),
    ] {
        let at = text.find(word).unwrap();
        assert_eq!(a.cpu_at(at), Some(cpu));
        let doc = a.hover(at).unwrap();
        assert_eq!(&text[doc.bytes.clone()], &word[..3]);
        assert!(doc.value.applies_to.contains(cpu.name()));
    }
    assert_eq!(a.findings.symbols.len(), 3);
    for s in a.findings.symbols {
        assert_eq!(&text[s.value.selection], s.value.name);
    }
    let a = ca(" jsl $123456\n");
    assert!(a.hover(2).is_none());
    assert!(!a.findings.diagnostics.is_empty());
}
#[test]
fn generated_and_unresolved_text_are_not_mapped_as_root_labels() {
    let a = ca(
        ".macro mark\ninside: nop\n.endmacro\nmark\n.if 0\nno: nop\n.endif\nyes: nop\n.include \"missing\"\nlate: nop\n",
    );
    assert_eq!(
        a.findings
            .symbols
            .iter()
            .map(|s| s.value.name.as_str())
            .collect::<Vec<_>>(),
        ["yes"]
    );
    assert!(
        a.findings
            .diagnostics
            .iter()
            .any(|d| d.value.code == "unresolved-context")
    );
}
#[test]
fn documented_tokens_only() {
    for (profile, text, word) in [
        (Profile::AmosPro200, "Wait Key\n", "Wait Key"),
        (Profile::Ca65(Cpu::Mos6502), ".byte 2\n", ".byte"),
        (Profile::PasmoNext013, "  org $8000\n", "org"),
        (Profile::SjasmPlus124, "  ld a,1\n", "ld"),
    ] {
        let a = inspect(
            &Source {
                uri: "x",
                language: "",
                revision: 3,
                text,
            },
            profile,
            &[],
        );
        let h = a.hover(text.find(word).unwrap() + word.len() - 1).unwrap();
        assert_eq!(&text[h.bytes.clone()], word);
        assert!(a.hover(h.bytes.end).is_none());
        assert!(!h.value.reference.is_empty());
    }
}

#[test]
fn unresolved_include_does_not_hide_prior_error() {
    let a = ca(" lda #\n.include \"missing\"\n");
    let d = &a.findings.diagnostics;
    assert_eq!(d.len(), 2);
    assert_eq!(d[0].value.code, "invalid");
    assert_eq!(d[1].value.code, "unresolved-context");
    assert_eq!(d[1].bytes.start, 7);
}

#[test]
fn hover_catalogue_is_reachable_and_excludes_quoted_text() {
    for (profile, text, terms) in [
        (
            Profile::AmosPro200,
            "Cls 0\nPrint \"Print\"\nWait Key\nEnd\n",
            vec!["Cls", "Print", "Wait Key", "End"],
        ),
        (
            Profile::PasmoNext013,
            " org $8000\n ld a,1\n jp $8000\n nop ; ld\n",
            vec!["org", "ld", "jp", "nop"],
        ),
        (
            Profile::PasmoNext013,
            "near equ 20\n sub b\n jr nc,hit\n neg\nhit: cp near\n defb \"cp\"\n include \"assets.inc\"\n",
            vec!["equ", "sub", "jr", "neg", "cp", "defb", "include"],
        ),
        (
            Profile::Ca65(Cpu::Mos6502),
            ".pushcpu\n.setcpu \"65816\"\n jsl $123456\n.popcpu\n lda #1\n sta $20\n.byte \"lda\"\n",
            vec![
                ".pushcpu", ".setcpu", "jsl", ".popcpu", "lda", "sta", ".byte",
            ],
        ),
    ] {
        let result = inspect(
            &Source {
                uri: "demo",
                language: "",
                text,
                revision: 1,
            },
            profile,
            &[],
        );
        let actual: Vec<_> = result
            .findings
            .hovers
            .iter()
            .map(|h| &text[h.bytes.clone()])
            .collect();
        assert_eq!(actual, terms);
    }
}
