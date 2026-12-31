mod documents;
use documents::Documents;
use lang198x_analysis::{
    CompletionKind, Documentation, Located, Problem, Symbol, SymbolKind, Workspace,
};
use serde_json::{Value as V, json};
use std::io::{self, BufRead, Read, Write};
use std::process::ExitCode;

fn frame(input: &mut impl BufRead) -> io::Result<Option<Vec<u8>>> {
    let mut size = None;
    let mut header = String::new();
    loop {
        let n = input.by_ref().take(8193).read_line(&mut header)?;
        if n == 0 && header.is_empty() && size.is_none() {
            return Ok(None);
        }
        if n == 0 || header.len() > 8192 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let line = &header[header.len() - n..];
        if line == "\r\n" {
            break;
        }
        let (name, v) = line.split_once(':').ok_or(io::ErrorKind::InvalidData)?;
        if name.eq_ignore_ascii_case("Content-Length") {
            if size.is_some() {
                return Err(io::ErrorKind::InvalidData.into());
            }
            size = Some(
                v.trim()
                    .parse::<usize>()
                    .map_err(|_| io::ErrorKind::InvalidData)?,
            );
        }
    }
    let mut buf = vec![
        0;
        size.filter(|n| *n <= 16 * 1024 * 1024)
            .ok_or(io::ErrorKind::InvalidData)?
    ];
    input.read_exact(&mut buf)?;
    Ok(Some(buf))
}
fn send(out: &mut impl Write, mut msg: V) -> io::Result<()> {
    msg["jsonrpc"] = json!("2.0");
    let bytes = serde_json::to_vec(&msg)?;
    write!(out, "Content-Length: {}\r\n\r\n", bytes.len())?;
    out.write_all(&bytes)?;
    out.flush()
}
fn error(id: &V, code: i32, message: &str) -> V {
    json!({"id":id,"error":{"code":code,"message":message}})
}

#[derive(Default)]
struct Server {
    hierarchical: bool,
    markdown: bool,
    completion_markdown: bool,
    signature_markdown: bool,
    label_offsets: bool,
    docs: Documents,
    settings: V,
}
fn workspace(v: &V) -> Workspace {
    let read = |key: &str| {
        v[key]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").to_owned()))
            .collect()
    };
    Workspace {
        documents: read("documents"),
        associations: read("associations"),
    }
}
fn span(lines: &documents::Lines, r: &std::ops::Range<usize>) -> Option<V> {
    let pos = |offset| {
        lines
            .position(offset)
            .map(|(line, character)| json!({"line":line,"character":character}))
    };
    Some(json!({"start":pos(r.start)?,"end":pos(r.end)?}))
}

fn lsp_symbol_kind(kind: SymbolKind) -> u32 {
    match kind {
        SymbolKind::Variable => 13,
        SymbolKind::Procedure | SymbolKind::Function | SymbolKind::Macro => 12,
        SymbolKind::Constant => 14,
        SymbolKind::Type => 23,  // Struct.
        SymbolKind::Label => 20, // Key. LSP has no label kind.
    }
}

fn document_symbols<'a>(
    lines: &documents::Lines,
    symbols: &mut std::iter::Peekable<impl Iterator<Item = (&'a Located<Symbol>, SymbolKind)>>,
    end: Option<usize>,
) -> Vec<V> {
    let mut result = Vec::new();
    while let Some((symbol, kind)) = symbols.next_if(|(symbol, _)| {
        end.is_none_or(|end| symbol.bytes.start < end && symbol.bytes.end <= end)
    }) {
        let children = if kind == SymbolKind::Procedure {
            document_symbols(lines, symbols, Some(symbol.bytes.end))
        } else {
            Vec::new()
        };
        if let (Some(range), Some(selection)) = (
            span(lines, &symbol.bytes),
            span(lines, &symbol.value.selection),
        ) {
            let mut entry = json!({
                "name":symbol.value.name, "kind":lsp_symbol_kind(kind),
                "range":range, "selectionRange":selection,
            });
            if !children.is_empty() {
                entry["children"] = json!(children);
            }
            result.push(entry);
        }
    }
    result
}

/// Whether the client's first choice of the formats that we have is Markdown.
fn prefers_markdown(params: &V, formats: &str) -> bool {
    params
        .pointer(formats)
        .and_then(V::as_array)
        .and_then(|formats| {
            formats
                .iter()
                .filter_map(V::as_str)
                .find(|f| matches!(*f, "markdown" | "plaintext"))
        })
        == Some("markdown")
}

fn documentation(info: &Documentation, markdown: bool) -> V {
    let (kind, value) = if markdown {
        (
            "markdown",
            format!(
                "`{}`\n\n{}\n\n**{}**\n\nSource: {}",
                info.syntax, info.summary, info.applies_to, info.reference
            ),
        )
    } else {
        (
            "plaintext",
            format!(
                "{}\n{}\n{}\nSource: {}",
                info.syntax, info.summary, info.applies_to, info.reference
            ),
        )
    };
    json!({"kind":kind,"value":value})
}

impl Server {
    /// The open document and the byte that a request asks about.
    fn at<'a>(&'a self, p: &'a V) -> Option<(&'a str, &'a documents::Document, usize)> {
        let uri = p["textDocument"]["uri"].as_str()?;
        let doc = self.docs.open.get(uri)?;
        let index = |key: &str| usize::try_from(p["position"][key].as_u64()?).ok();
        let byte = doc.lines.byte(index("line")?, index("character")?)?;
        Some((uri, doc, byte))
    }
    fn completion(&self, p: &V) -> Option<V> {
        let (uri, doc, byte) = self.at(p)?;
        let found = doc.analysis.as_ref()?.completions(&doc.source(uri), byte);
        let items: Vec<_> = found
            .iter()
            .enumerate()
            .filter_map(|(index, item)| {
                let kind = match item.kind {
                    CompletionKind::Command => 14, // Keyword.
                    CompletionKind::Function
                    | CompletionKind::Procedure
                    | CompletionKind::Macro => 3,
                    CompletionKind::Constant | CompletionKind::Register => 21, // Constant.
                    CompletionKind::Type => 22,                                // Struct.
                    CompletionKind::Condition => 20,                           // Enum member.
                    CompletionKind::Variable => 6,
                    CompletionKind::Label => 18, // Reference. LSP has no label kind.
                };
                let range = span(&doc.lines, &item.replace)?;
                let mut entry = json!({
                    "label":item.label, "kind":kind, "sortText":format!("{index:05}"),
                    "textEdit":{"range":range,"newText":item.label},
                });
                if let Some(detail) = &item.detail {
                    entry["detail"] = json!(detail);
                }
                if let Some(info) = &item.documentation {
                    entry["documentation"] = documentation(info, self.completion_markdown);
                }
                Some(entry)
            })
            .collect();
        Some(json!({"isIncomplete":false,"items":items}))
    }
    fn signature_help(&self, p: &V) -> Option<V> {
        let (uri, doc, byte) = self.at(p)?;
        let help = doc
            .analysis
            .as_ref()?
            .signature_help(&doc.source(uri), byte)?;
        let signatures: Vec<_> = help
            .signatures
            .iter()
            .map(|form| {
                let mut entry = json!({"label":form.label});
                // Without offsets a client looks for the text of the value, and
                // would mark the first `number` for all of them.
                if self.label_offsets {
                    entry["parameters"] = form
                        .parameters
                        .iter()
                        .map(|at| json!({"label":[at.start,at.end]}))
                        .collect();
                }
                if let Some(info) = &help.documentation {
                    entry["documentation"] = documentation(info, self.signature_markdown);
                }
                entry
            })
            .collect();
        Some(json!({
            "signatures":signatures, "activeSignature":help.active_signature,
            "activeParameter":help.active_parameter,
        }))
    }
    fn hover(&self, p: &V) -> Option<V> {
        let (_, doc, byte) = self.at(p)?;
        let hit = doc.analysis.as_ref()?.analysis().hover(byte)?;
        let range = span(&doc.lines, &hit.bytes)?;
        Some(json!({"range":range,"contents":documentation(&hit.value, self.markdown)}))
    }
    fn symbols(&self, uri: &str) -> Vec<V> {
        let Some(d) = self.docs.open.get(uri) else {
            return vec![];
        };
        let Some(a) = &d.analysis else { return vec![] };
        if self.hierarchical {
            return document_symbols(&d.lines, &mut a.symbols().peekable(), None);
        }
        a.symbols()
            .filter_map(|(s, kind)| {
                let selection = span(&d.lines, &s.value.selection)?;
                let name = &s.value.name;
                Some(json!({"name":name,"kind":lsp_symbol_kind(kind),"location":{"uri":uri,"range":selection}}))
            })
            .collect()
    }

    fn publish(&mut self, uri: &str, revision: u64) -> Option<V> {
        if !self.docs.current(uri, revision) {
            return None;
        }
        let d = self.docs.open.get_mut(uri)?;
        let source = d.source(uri);
        let mut extensions = &self.settings["amosExtensions"];
        let mut ws = workspace(&self.settings);
        if let Some((_, local)) = self.settings["workspaces"]
            .as_object()
            .into_iter()
            .flatten()
            .filter(|(root, _)| {
                uri.strip_prefix(root.trim_end_matches('/'))
                    .is_some_and(|tail| tail.starts_with('/'))
            })
            .max_by_key(|(root, _)| root.len())
        {
            if let Some(ext) = local.get("amosExtensions") {
                extensions = ext;
            }
            let local = workspace(local);
            ws.documents.extend(local.documents);
            ws.associations.extend(local.associations);
        }
        let message = match ws.resolve(&source) {
            Err(Problem::Ambiguous) => Some("Choose a language profile for this file.".to_string()),
            Err(Problem::Unknown(p)) => Some(format!("Unknown language profile: {p}")),
            Err(Problem::Native) => {
                Some("Use a plain text .amos.txt listing for native AMOS programs.".into())
            }
            Err(Problem::Unsupported) => Some("No language profile for this document.".into()),
            Ok(profile) => {
                let selected: Vec<_> = if !extensions.is_null() && !extensions.is_array() {
                    vec!["<invalid extension list>"]
                } else {
                    extensions
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|x| x.as_str().unwrap_or("<invalid>"))
                        .collect()
                };
                let analysis = lang198x_analysis::inspect_with_outline(&source, profile, &selected);
                d.analysis = Some(analysis);
                None
            }
        };
        let mut diagnostics = Vec::new();
        if let Some(message) = message {
            let end = d.lines.byte(0, 1).unwrap_or(0);
            let range = span(&d.lines, &(0..end))?;
            diagnostics.push(json!({
                "source":"lang198x", "code":"configuration", "severity":2,
                "message":message, "range":range
            }));
        }
        if let Some(a) = &d.analysis {
            for item in &a.analysis().findings.diagnostics {
                use lang198x_analysis::Severity;
                let severity = match item.value.severity {
                    Severity::Error => 1,
                    Severity::Warning => 2,
                    Severity::Information => 3,
                    Severity::Hint => 4,
                };
                let range = span(&d.lines, &item.bytes)?;
                diagnostics.push(json!({"source":"lang198x","range":range,"severity":severity,"code":item.value.code,"message":item.value.message}));
            }
        }
        Some(
            json!({"method":"textDocument/publishDiagnostics","params":{"uri":uri,"version":d.version,"diagnostics":diagnostics}}),
        )
    }
    fn notify(&mut self, method: &str, p: &V) -> Option<V> {
        let td = &p["textDocument"];
        let uri = td["uri"].as_str()?;
        if method == "textDocument/didClose" {
            self.docs.open.remove(uri)?;
            return Some(
                json!({"method":"textDocument/publishDiagnostics","params":{"uri":uri,"diagnostics":[]}}),
            );
        }
        let version = td["version"].as_i64()?;
        let (text, language) = match method {
            "textDocument/didOpen" => (td["text"].as_str()?, Some(td["languageId"].as_str()?)),
            "textDocument/didChange" => {
                let changes = p["contentChanges"].as_array()?;
                if changes.iter().any(|c| c.get("range").is_some()) {
                    return None;
                }
                (changes.last()?["text"].as_str()?, None)
            }
            _ => return None,
        };
        if !self.docs.update(uri, text.into(), language, version) {
            return None;
        }
        self.publish(uri, self.docs.open[uri].revision)
    }
}
#[derive(PartialEq)]
enum Phase {
    New,
    Running,
    Shutdown,
}
fn run() -> io::Result<bool> {
    let (mut input, mut out) = (io::stdin().lock(), io::stdout().lock());
    let mut phase = Phase::New;
    let mut server = Server::default();
    while let Some(buf) = frame(&mut input)? {
        let Ok(msg) = serde_json::from_slice::<V>(&buf) else {
            send(&mut out, error(&V::Null, -32700, "Parse error"))?;
            continue;
        };
        let id = &msg["id"];
        let Some(method) = msg["method"].as_str().filter(|_| msg["jsonrpc"] == "2.0") else {
            if msg.get("result").is_none() && msg.get("error").is_none() {
                send(&mut out, error(&V::Null, -32600, "Invalid request"))?
            }
            continue;
        };
        let p = &msg["params"];
        if msg.get("id").is_some() {
            let reply = match (&phase, method) {
                (Phase::New, "initialize") => {
                    server.settings = p["initializationOptions"].clone();
                    server.hierarchical=p.pointer("/capabilities/textDocument/documentSymbol/hierarchicalDocumentSymbolSupport").and_then(V::as_bool).unwrap_or(false);
                    server.markdown =
                        prefers_markdown(p, "/capabilities/textDocument/hover/contentFormat");
                    server.completion_markdown = prefers_markdown(
                        p,
                        "/capabilities/textDocument/completion/completionItem/documentationFormat",
                    );
                    let signature = "/capabilities/textDocument/signatureHelp/signatureInformation";
                    server.signature_markdown =
                        prefers_markdown(p, &format!("{signature}/documentationFormat"));
                    server.label_offsets = p
                        .pointer(&format!(
                            "{signature}/parameterInformation/labelOffsetSupport"
                        ))
                        .and_then(V::as_bool)
                        .unwrap_or(false);
                    phase = Phase::Running;
                    json!({"id":id,"result":{"capabilities":{"hoverProvider":true,"completionProvider":{"triggerCharacters":[".","@"]},"signatureHelpProvider":{"triggerCharacters":[" ","(",","],"retriggerCharacters":[")"]},"documentSymbolProvider":true,"positionEncoding":"utf-16","textDocumentSync":{"openClose":true,"change":1}}}})
                }
                (Phase::New, _) => error(id, -32002, "Server not initialized"),
                (Phase::Running, "textDocument/hover") => json!({"id":id,"result":server.hover(p)}),
                (Phase::Running, "textDocument/completion") => {
                    json!({"id":id,"result":server.completion(p)})
                }
                (Phase::Running, "textDocument/signatureHelp") => {
                    json!({"id":id,"result":server.signature_help(p)})
                }
                (Phase::Running, "textDocument/documentSymbol") => {
                    match p["textDocument"]["uri"].as_str() {
                        Some(uri) => json!({"id":id,"result":server.symbols(uri)}),
                        None => error(id, -32602, "Missing document URI"),
                    }
                }
                (Phase::Running, "shutdown") => {
                    phase = Phase::Shutdown;
                    json!({"id":id,"result":null})
                }
                (Phase::Shutdown, _) | (_, "initialize") => {
                    error(id, -32600, "Invalid lifecycle state")
                }
                _ => error(id, -32601, "Method not found"),
            };
            send(&mut out, reply)?;
        } else if method == "exit" {
            return Ok(phase == Phase::Shutdown);
        } else if phase == Phase::Running {
            if method == "workspace/didChangeConfiguration" {
                server.settings = p["settings"]["lang198x"].clone();
                server.docs.invalidate();
                for (uri, revision) in server
                    .docs
                    .open
                    .iter()
                    .map(|(u, d)| (u.clone(), d.revision))
                    .collect::<Vec<_>>()
                {
                    if let Some(reply) = server.publish(&uri, revision) {
                        send(&mut out, reply)?
                    }
                }
            } else if let Some(reply) = server.notify(method, p) {
                send(&mut out, reply)?
            }
        }
    }
    Ok(false)
}
fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
