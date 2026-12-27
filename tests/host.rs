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
