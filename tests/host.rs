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
