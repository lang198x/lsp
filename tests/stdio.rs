#![cfg(feature = "server")]
use serde_json::{Value as V, json};
use std::{
    io::Write,
    process::{Command, Stdio},
};

fn exchange(messages: Vec<V>, success: bool) -> Vec<V> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_lang198x-lsp"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    for mut m in messages {
        m["jsonrpc"] = json!("2.0");
        let data = m.to_string();
        write!(input, "Content-Length: {}\r\n\r\n{}", data.len(), data).unwrap();
    }
    drop(input);
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.success(), success);
    let data = String::from_utf8(output.stdout).unwrap();
    let mut rest = data.as_str();
    let mut replies = vec![];
    while !rest.is_empty() {
        let (h, b) = rest.split_once("\r\n\r\n").unwrap();
        let len = h.strip_prefix("Content-Length: ").unwrap().parse().unwrap();
        let msg: V = serde_json::from_str(&b[..len]).unwrap();
        assert_eq!(msg["jsonrpc"], "2.0");
        replies.push(msg);
        rest = &b[len..];
    }
    replies
}
fn init() -> V {
    json!({"id":1,"method":"initialize","params":{"capabilities":{}}})
}
#[test]
fn lifecycle() {
    let r = exchange(
        vec![
            json!({"id":0,"method":"unknown"}),
            init(),
            json!({"method":"initialized","params":{}}),
            json!({"id":"abc","method":"textDocument/rename"}),
            json!({"id":3,"method":"shutdown"}),
            json!({"id":4,"method":"initialize"}),
            json!({"method":"exit"}),
        ],
        true,
    );
    assert_eq!(r.len(), 5);
    assert_eq!(r[0]["error"]["code"], -32002);
    assert_eq!(
        r[1]["result"]["capabilities"],
        json!({"hoverProvider":true,"completionProvider":{"triggerCharacters":[".","@"]},"signatureHelpProvider":{"triggerCharacters":[" ","(",","],"retriggerCharacters":[")"]},"documentSymbolProvider":true,"positionEncoding":"utf-16","textDocumentSync":{"change":1,"openClose":true}})
    );
    assert_eq!(r[2]["id"], "abc");
    assert_eq!(r[2]["error"]["code"], -32601);
    assert_eq!(r[3].get("result"), Some(&V::Null));
    assert_eq!(r[4]["error"]["code"], -32600);
}
#[test]
fn abnormal_termination() {
    assert_eq!(exchange(vec![init()], false).len(), 1);
    assert!(exchange(vec![json!({"method":"exit"})], false).is_empty());
}
#[test]
fn configuration_and_unsaved_edits() {
    let uri = "file:///project/main.asm";
    let r = exchange(
        vec![
            init(),
            json!({"method":"initialized"}),
            json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"languageId":"z80","version":1,"text":"é"}}}),
            json!({"method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":2},"contentChanges":[{"text":""}]}}),
            json!({"method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":1},"contentChanges":[{"text":"late"}]}}),
            json!({"method":"workspace/didChangeConfiguration","params":{"settings":{"lang198x":{"workspaces":{"file:///project":{"associations":{".asm":"pasmonext-0.1.3"}}}}}}}),
            json!({"method":"workspace/didChangeConfiguration","params":{"settings":{"lang198x":{"documents":{(uri):"unknown"}}}}}),
            json!({"method":"textDocument/didClose","params":{"textDocument":{"uri":uri}}}),
            json!({"method":"shutdown","id":2}),
            json!({"method":"exit"}),
        ],
        true,
    );
    assert_eq!(r.len(), 7);
    assert_eq!(
        r[1]["params"]["diagnostics"][0]["range"]["end"]["character"],
        1
    );
    assert_eq!(r[2]["params"]["version"], 2);
    assert_eq!(
        r[2]["params"]["diagnostics"][0]["range"]["end"]["character"],
        0
    );
    assert_eq!(r[3]["params"]["diagnostics"], json!([]));
    assert!(
        r[4]["params"]["diagnostics"][0]["message"]
            .as_str()
            .unwrap()
            .contains("unknown")
    );
    assert_eq!(r[5]["params"]["diagnostics"], json!([]));
}

fn symbols(uri: &str, id: u32) -> V {
    json!({"method":"textDocument/documentSymbol","id":id,"params":{"textDocument":{"uri":uri}}})
}
fn open(uri: &str, text: &str) -> V {
    json!({"method":"textDocument/didOpen","params":{"textDocument":{"uri":uri,"languageId":"plaintext","version":1,"text":text}}})
}
fn edit(uri: &str, text: &str) -> V {
    json!({"method":"textDocument/didChange","params":{"textDocument":{"uri":uri,"version":2},"contentChanges":[{"text":text}]}})
}
fn session(mut messages: Vec<V>, hierarchy: bool) -> Vec<V> {
    let mut start = init();
    start["params"]["capabilities"] =
        json!({"textDocument":{"documentSymbol":{"hierarchicalDocumentSymbolSupport":hierarchy}}});
    start["params"]["initializationOptions"] = json!({"associations":{".asm":"pasmonext-0.1.3"}});
    let mut all = vec![start, json!({"method":"initialized","params":{}})];
    all.append(&mut messages);
    all.extend([
        json!({"method":"shutdown","id":99}),
        json!({"method":"exit"}),
    ]);
    exchange(all, true)
}
#[test]
fn amos_repair_and_nested_assignment() {
    let u = "file:///score.amos.txt";
    let r = session(
        vec![
            open(u, "Score =\n"),
            symbols(u, 2),
            edit(u, "If A=1\r\n  ScoreBank=3\r\nEnd If\r\n"),
            symbols(u, 3),
        ],
        true,
    );
    let error = &r[1]["params"]["diagnostics"][0];
    assert_eq!(error["code"], "invalid");
    assert_eq!(error["severity"], 1);
    assert_eq!(error["range"]["start"]["character"], 7);
    assert_eq!(r[2]["result"][0]["name"], "Score");
    assert_eq!(r[3]["params"]["diagnostics"], json!([]));
    let symbol = &r[4]["result"][0];
    assert_eq!(symbol["name"], "ScoreBank");
    assert_eq!(
        symbol["selectionRange"],
        json!({"start":{"line":1,"character":2},"end":{"line":1,"character":11}})
    );
}
#[test]
fn amos_outline_definitions_and_procedure_children() {
    let uri = "file:///score.amos.txt";
    let text = "L1:\r\n100 Score=1\r\nDef Fn AREA(W,H)=W*H\r\nProcedure FOO[V]\r\n  LocalLabel:\r\n  Result=V\r\nEnd Proc\r\nL2:\r\n";
    let names_and_kinds = |items: &V| {
        items
            .as_array()
            .unwrap()
            .iter()
            .map(|item| {
                (
                    item["name"].as_str().unwrap().to_owned(),
                    item["kind"].as_u64().unwrap(),
                )
            })
            .collect::<Vec<_>>()
    };
    let nested = session(vec![open(uri, text), symbols(uri, 2)], true);
    assert_eq!(nested[1]["params"]["diagnostics"], json!([]));
    let outline = &nested[2]["result"];
    let expected = |items: &[(&str, u64)]| {
        items
            .iter()
            .map(|&(name, kind)| (name.to_owned(), kind))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        names_and_kinds(outline),
        expected(&[
            ("L1", 20),
            ("100", 20),
            ("Score", 13),
            ("AREA", 12),
            ("FOO", 12),
            ("L2", 20)
        ])
    );
    let procedure = &outline[4];
    assert_eq!(
        procedure["selectionRange"],
        json!({"start":{"line":3,"character":10},"end":{"line":3,"character":13}})
    );
    assert_eq!(
        procedure["range"],
        json!({"start":{"line":3,"character":0},"end":{"line":6,"character":8}})
    );
    assert_eq!(
        names_and_kinds(&procedure["children"]),
        expected(&[("LocalLabel", 20), ("Result", 13)])
    );
    assert_eq!(
        procedure["children"][0]["selectionRange"],
        json!({"start":{"line":4,"character":2},"end":{"line":4,"character":12}})
    );

    let flat = session(vec![open(uri, text), symbols(uri, 2)], false);
    let outline = &flat[2]["result"];
    assert_eq!(
        names_and_kinds(outline),
        expected(&[
            ("L1", 20),
            ("100", 20),
            ("Score", 13),
            ("AREA", 12),
            ("FOO", 12),
            ("LocalLabel", 20),
            ("Result", 13),
            ("L2", 20)
        ])
    );
    assert_eq!(
        outline[4]["location"],
        json!({"uri":uri,"range":procedure["selectionRange"]})
    );
}
#[test]
fn z80_repair_and_label_rename() {
    let u = "file:///level.asm";
    let r = session(
        vec![
            open(u, "start: ld a,(\n"),
            symbols(u, 2),
            edit(u, "; fake:\r\nreal: nop\r\n"),
            symbols(u, 3),
        ],
        true,
    );
    assert_eq!(
        r[1]["params"]["diagnostics"][0]["range"]["start"]["character"],
        13
    );
    assert_eq!(r[2]["result"][0]["name"], "start");
    assert_eq!(r[3]["params"]["diagnostics"], json!([]));
    assert_eq!(r[4]["result"].as_array().unwrap().len(), 1);
    let label = &r[4]["result"][0];
    assert_eq!(label["name"], "real");
    assert_eq!(
        label["selectionRange"],
        json!({"start":{"line":1,"character":0},"end":{"line":1,"character":4}})
    );
}
#[test]
fn switch_dialects_and_drop_stale_symbols() {
    let u = "file:///game.asm";
    let configure = |p: &str| json!({"method":"workspace/didChangeConfiguration","params":{"settings":{"lang198x":{"documents":{(u):p}}}}});
    let r = session(
        vec![
            open(u, "entry: ld a,1 : nop\n"),
            configure("sjasmplus-1.24.0"),
            symbols(u, 2),
            configure("missing"),
            symbols(u, 3),
        ],
        false,
    );
    assert_eq!(r[1]["params"]["diagnostics"][0]["code"], "invalid");
    assert_eq!(r[2]["params"]["diagnostics"], json!([]));
    assert_eq!(r[3]["result"][0]["location"]["uri"], u);
    assert_eq!(r[4]["params"]["diagnostics"][0]["code"], "configuration");
    assert_eq!(r[5]["result"], json!([]));
}
#[test]
fn amos_unsupported_and_extension_are_distinct() {
    let u = "file:///demo.amos.txt";
    let r = session(
        vec![
            open(u, "Include \"a\""),
            edit(u, "Print 1"),
            json!({"method":"workspace/didChangeConfiguration","params":{"settings":{"lang198x":{"amosExtensions":["3D"]}}}}),
        ],
        false,
    );
    assert_eq!(r[1]["params"]["diagnostics"][0]["code"], "unsupported");
    assert_eq!(r[1]["params"]["diagnostics"][0]["severity"], 2);
    assert_eq!(r[2]["params"]["diagnostics"], json!([]));
    assert_eq!(
        r[3]["params"]["diagnostics"][0]["code"],
        "unknown-compatibility"
    );
}

// Fixtures authored here. ASCII keeps CLI columns and UTF-16 offsets comparable.
// The CLI exposes starts only. Rust and stdio must also agree on ends.
fn point(text: &str, offset: usize) -> V {
    let prefix = &text[..offset];
    json!({"line":prefix.matches('\n').count(),"character":prefix.rsplit('\n').next().unwrap().encode_utf16().count()})
}
fn same_report(actual: &V, expected: &V) -> bool {
    actual == expected
}
#[test]
fn displaced_diagnostic_fails_comparison() {
    let mut actual =
        session(vec![open("file:///demo.amos.txt", "Score =\n")], true)[1]["params"].clone();
    let original = actual.clone();
    assert_eq!(original["diagnostics"][0]["range"]["start"]["character"], 7);
    actual["diagnostics"][0]["range"]["start"]["character"] = json!(8);
    assert!(!same_report(&actual, &original));
}

#[test]
#[ignore = "requires AMOS_CLI and ASM_CLI from the pinned checkouts in m1.yml"]
fn corpus_parity() {
    use lang198x_analysis::{Profile, Severity, Source, inspect};
    let dir = std::env::temp_dir().join(format!("lang198x-parity-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let amos = "amos-pro-2.00-observed";
    let pasmo = "pasmonext-0.1.3";
    let ca = "ca65:6502";
    let sj = "sjasmplus-1.24.0";
    for (id, text, name, expected_code) in [
        (ca, "start: lda #1\n", "start", ""),
        (ca, "start: lda #\n", "start", "invalid"),
        (amos, "Score=10\n", "Score", ""),
        (amos, "Score =\n", "Score", "invalid"),
        (amos, "Cls 0\nPrit \"Hello\"\n", "", "invalid"),
        (amos, "Include \"a\"\n", "", "unsupported"),
        (pasmo, "start: nop\n", "start", ""),
        (sj, "start: nop\n", "start", ""),
        (pasmo, "start: ld a,(\n", "start", "invalid"),
        (sj, "start: ld a,(\n", "start", "invalid"),
        (pasmo, "  ld a,1 : nop\n", "", "invalid"),
        (sj, "  ld a,1 : nop\n", "", ""),
    ] {
        let (profile, file) = if id == amos {
            (Profile::AmosPro200, "demo.amos.txt")
        } else if id == ca {
            (Profile::Ca65(lang198x_analysis::Cpu::Mos6502), "demo.ca65")
        } else if id == sj {
            (Profile::SjasmPlus124, "demo.asm")
        } else {
            (Profile::PasmoNext013, "demo.asm")
        };
        let uri = format!("file:///{}", file);
        let path = dir.join(file);
        std::fs::write(&path, text).unwrap();
        let run = if id == amos {
            Command::new(std::env::var_os("AMOS_CLI").unwrap())
                .current_dir(&dir)
                .args(["check", "--profile", amos, file])
                .output()
                .unwrap()
        } else {
            Command::new(std::env::var_os("ASM_CLI").unwrap())
                .current_dir(&dir)
                .args([
                    "--dialect",
                    id.split(['-', ':']).next().unwrap(),
                    "--cpu",
                    if id == ca { "6502" } else { "z80" },
                    file,
                    "-o",
                    if id == ca { "demo.nes" } else { "demo.bin" },
                ])
                .output()
                .unwrap()
        };
        let direct = inspect(
            &Source {
                uri: &uri,
                text,
                revision: 1,
                language: "plaintext",
            },
            profile,
            &[],
        );
        let clean = if id == amos {
            "Bonus=3\n"
        } else {
            "finish: nop\n"
        };
        let r = session(
            vec![
                json!({"method":"workspace/didChangeConfiguration","params":{"settings":{"lang198x":{"documents":{(uri.as_str()):id}}}}}),
                open(&uri, text),
                symbols(&uri, 2),
                edit(&uri, clean),
                symbols(&uri, 3),
            ],
            true,
        );
        let mut expected = vec![];
        let mut cli = vec![];
        for d in &direct.findings.diagnostics {
            assert_eq!(d.uri, uri);
            let severity = match d.value.severity {
                Severity::Error => 1,
                Severity::Warning => 2,
                Severity::Information => 3,
                Severity::Hint => 4,
            };
            let start = point(text, d.bytes.start);
            let end = point(text, d.bytes.end);
            let code = &d.value.code;
            let message = &d.value.message;
            let level = if id == amos { code.as_str() } else { "error" };
            let prefix = if id == amos { "" } else { "asm198x: " };
            cli.push(format!(
                "{prefix}{file}:{}:{}: {level}: {message}",
                start["line"].as_u64().unwrap() + 1,
                start["character"].as_u64().unwrap() + 1
            ));
            expected.push(json!({"source":"lang198x","code":code,"severity":severity,"message":message,"range":{"start":start,"end":end}}));
        }
        assert_eq!(
            expected.first().map_or("", |d| d["code"].as_str().unwrap()),
            expected_code
        );
        let report = json!({"uri":uri,"version":1,"diagnostics":expected});
        assert!(
            same_report(&r[1]["params"], &report),
            "{id} {text} {r:?} {report}"
        );
        let stderr = String::from_utf8(run.stderr).unwrap();
        assert_eq!(
            run.status.success(),
            expected_code.is_empty(),
            "{id} {text} {stderr}"
        );
        if id != amos {
            cli.truncate(1);
        }
        assert_eq!(
            stderr
                .lines()
                .filter(|l| id == amos || !run.status.success() || !l.starts_with("assembled "))
                .collect::<Vec<_>>(),
            cli,
            "{id} {text}"
        );
        let symbols = r[2]["result"].as_array().unwrap();
        assert_eq!(symbols.len(), usize::from(!name.is_empty()));
        if !name.is_empty() {
            assert_eq!(symbols[0]["name"], name);
            assert_eq!(
                symbols[0]["selectionRange"],
                json!({"start":point(text,0),"end":point(text,name.len())})
            );
        }
        assert_eq!(
            r[3]["params"],
            json!({"uri":uri,"version":2,"diagnostics":[]})
        );
        assert_eq!(
            r[4]["result"][0]["name"],
            if id == amos { "Bonus" } else { "finish" }
        );
        println!("passed {id} {text:?}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

fn hover(uri: &str, line: usize, character: usize) -> V {
    json!({"id":6,"method":"textDocument/hover","params":{"textDocument":{"uri":uri},"position":{"line":line,"character":character}}})
}
#[test]
fn hover_respects_utf16_and_rejects_string_comment_and_stale_hits() {
    let u = "file:///demo.amos.txt";
    let r = session(
        vec![
            open(u, "Print \"🦀\":Print 1\n' Print\n"),
            hover(u, 0, 11),
            hover(u, 0, 8),
            hover(u, 1, 3),
            edit(u, "Score=1\n"),
            hover(u, 0, 1),
        ],
        true,
    );
    assert_eq!(r[2]["result"]["contents"]["kind"], "plaintext");
    assert_eq!(
        r[2]["result"]["range"],
        json!({"start":{"line":0,"character":11},"end":{"line":0,"character":16}})
    );
    for i in [3, 4, 6] {
        assert_eq!(r[i].get("result"), Some(&V::Null));
    }
}
#[test]
fn ca65_unsaved_repair_and_profile_change() {
    let u = "file:///demo.ca65";
    let change = |id: &str| json!({"method":"workspace/didChangeConfiguration","params":{"settings":{"lang198x":{"documents":{(u):id}}}}});
    let r = session(
        vec![
            open(u, "old: lda #\n"),
            edit(u, "newlabel: lda #2\n"),
            symbols(u, 2),
            hover(u, 0, 11),
            change("ca65:65816"),
            hover(u, 0, 11),
            change("missing"),
            hover(u, 0, 11),
        ],
        true,
    );
    assert_eq!(r[1]["params"]["diagnostics"][0]["code"], "invalid");
    assert_eq!(r[2]["params"]["diagnostics"], json!([]));
    assert_eq!(r[3]["result"][0]["name"], "newlabel");
    for (i, name) in [(4, "/ 6502"), (6, "/ 65816")] {
        assert!(
            r[i]["result"]["contents"]["value"]
                .as_str()
                .unwrap()
                .contains(name)
        );
    }
    assert_eq!(r[8]["result"], V::Null);
}
#[test]
fn markdown_hover_and_dialect_switch() {
    let u = "file:///demo.asm";
    let mut start = init();
    start["params"]["capabilities"]["textDocument"]["hover"] =
        json!({"contentFormat":["markdown","plaintext"]});
    start["params"]["initializationOptions"] = json!({"associations":{".asm":"pasmonext-0.1.3"}});
    let r = exchange(
        vec![
            start,
            json!({"method":"initialized"}),
            open(u, " ld a,1 ; ld\n"),
            hover(u, 0, 1),
            hover(u, 0, 10),
            json!({"method":"workspace/didChangeConfiguration","params":{"settings":{"lang198x":{"associations":{".asm":"sjasmplus-1.24.0"}}}}}),
            hover(u, 0, 2),
            json!({"id":9,"method":"shutdown"}),
            json!({"method":"exit"}),
        ],
        true,
    );
    assert_eq!(r[2]["result"]["contents"]["kind"], "markdown");
    for (i, dialect) in [(2, "PasmoNext"), (5, "SjASMPlus")] {
        assert!(
            r[i]["result"]["contents"]["value"]
                .as_str()
                .unwrap()
                .contains(dialect)
        );
    }
    assert_eq!(r[3]["result"], V::Null);
}

fn ask(method: &str, id: u32, uri: &str, line: u32, character: u32) -> V {
    json!({"id":id,"method":format!("textDocument/{method}"),"params":{
        "textDocument":{"uri":uri},"position":{"line":line,"character":character}}})
}
#[test]
fn completion_and_signature_help() {
    let uri = "file:///p/a.amos.txt";
    let client = json!({"textDocument":{
        "completion":{"completionItem":{"documentationFormat":["markdown"]}},
        "signatureHelp":{"signatureInformation":{"parameterInformation":{"labelOffsetSupport":true}}}}});
    let r = exchange(
        vec![
            json!({"id":1,"method":"initialize","params":{"capabilities":client}}),
            // The crab is two UTF-16 units and four bytes.
            open(uri, "Print \"🦀\"+Uppe : Prin\nInk 1,"),
            ask("completion", 2, uri, 0, 15),
            ask("completion", 3, uri, 0, 22),
            ask("signatureHelp", 4, uri, 1, 6),
            ask("completion", 5, uri, 9, 0),
            // Another profile for the same text, without an edit.
            json!({"method":"workspace/didChangeConfiguration","params":{"settings":{"lang198x":{"documents":{(uri):"pasmonext-0.1.3"}}}}}),
            ask("completion", 6, uri, 0, 15),
            ask("signatureHelp", 7, uri, 1, 6),
            json!({"id":8,"method":"shutdown"}),
            json!({"method":"exit"}),
        ],
        true,
    );
    let reply = |id: u32| &r.iter().find(|m| m["id"] == id).unwrap()["result"];
    let upper = &reply(2)["items"][0];
    assert_eq!(upper["textEdit"]["newText"], "Upper$");
    assert_eq!(upper["detail"], "Upper$(text)");
    assert_eq!(
        upper["textEdit"]["range"],
        json!({"start":{"line":0,"character":11},"end":{"line":0,"character":15}})
    );
    assert_eq!(reply(3)["items"][0]["label"], "Print");
    assert_eq!(reply(3)["items"][0]["documentation"]["kind"], "markdown");
    let help = reply(4);
    assert_eq!(help["activeParameter"], 1);
    let form = &help["signatures"][help["activeSignature"].as_u64().unwrap() as usize];
    assert_eq!(form["label"], "Ink number, number");
    assert_eq!(form["parameters"][1]["label"], json!([12, 18]));
    assert_eq!(reply(5), &V::Null);
    assert_eq!(reply(6)["items"], json!([]));
    assert_eq!(reply(7), &V::Null);
}
#[test]
fn signature_values_need_label_offsets() {
    let uri = "file:///p/a.amos.txt";
    let r = exchange(
        vec![
            init(),
            open(uri, "Ink 1,"),
            ask("signatureHelp", 2, uri, 0, 6),
            json!({"id":3,"method":"shutdown"}),
            json!({"method":"exit"}),
        ],
        true,
    );
    let form = &r[2]["result"]["signatures"][0];
    assert!(form["label"].as_str().unwrap().starts_with("Ink "));
    assert_eq!(form.get("parameters"), None);
}

#[test]
fn blitz_in_the_editor() {
    let uri = "file:///p/a.ab3";
    let r = exchange(
        vec![
            init(),
            open(uri, "a.craft\n.finish:LoadBank 1,"),
            symbols(uri, 2),
            ask("signatureHelp", 3, uri, 1, 19),
            ask("completion", 4, uri, 1, 11),
            ask("hover", 5, uri, 1, 9),
            open("file:///p/a.bb2", "Print 1"),
            json!({"id":6,"method":"shutdown"}),
            json!({"method":"exit"}),
        ],
        true,
    );
    // An unknown type may be in another file, so it is only a hint.
    assert_eq!(r[1]["params"]["diagnostics"][0]["severity"], 4);
    let reply = |id: u32| &r.iter().find(|m| m["id"] == id).unwrap()["result"];
    assert_eq!(reply(2)[0]["name"], "finish");
    assert_eq!(reply(3)["activeParameter"], 1);
    let labels: Vec<_> = reply(4)["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| &i["label"])
        .collect();
    assert!(labels.contains(&&json!("LoadBank")));
    assert!(
        reply(5)["contents"]["value"]
            .as_str()
            .unwrap()
            .starts_with("LoadBank bank#")
    );
    // `.bb2` does not say which version it is for.
    let message = r[6]["params"]["diagnostics"][0]["message"]
        .as_str()
        .unwrap();
    assert_eq!(message, "Choose a language profile for this file.");
}
