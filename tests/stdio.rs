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
            json!({"id":"abc","method":"textDocument/hover"}),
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
        json!({"positionEncoding":"utf-16","textDocumentSync":{"change":1,"openClose":true}})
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
