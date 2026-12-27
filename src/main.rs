mod documents;
use documents::Documents;
use lang198x_analysis::{Problem, Source, Workspace};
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
impl Server {
    fn publish(&self, uri: &str, revision: u64) -> Option<V> {
        if !self.docs.current(uri, revision) {
            return None;
        }
        let d = &self.docs.open[uri];
        let source = Source {
            uri,
            text: d.lines.text(),
            language: &d.language,
            revision,
        };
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
            let local = workspace(local);
            ws.documents.extend(local.documents);
            ws.associations.extend(local.associations);
        }
        let message = match ws.resolve(&source) {
            Err(Problem::Ambiguous) => {
                Some("Choose a dialect profile for this assembly file.".to_string())
            }
            Err(Problem::Unknown(p)) => Some(format!("Unknown language profile: {p}")),
            Err(Problem::Native) => {
                Some("Use a plain text .amos.txt listing for native AMOS programs.".into())
            }
            Err(Problem::Unsupported) => Some("No language profile for this document.".into()),
            Ok(_) => None,
        };
        let diagnostics:Vec<_>=message.into_iter().map(|message|{
 let (line,character)=d.lines.position(0).unwrap();
 let start=json!({"line":line,"character":character});
 let end=d.lines.byte(0,1).and_then(|b|d.lines.position(b)).map_or_else(||start.clone(),|(l,c)|json!({"line":l,"character":c}));
 json!({"source":"lang198x","code":"configuration","severity":2,"message":message,"range":{"start":start,"end":end}})
 }).collect();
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
                    phase = Phase::Running;
                    json!({"id":id,"result":{"capabilities":{"positionEncoding":"utf-16","textDocumentSync":{"openClose":true,"change":1}}}})
                }
                (Phase::New, _) => error(id, -32002, "Server not initialized"),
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
                for (uri, d) in &server.docs.open {
                    if let Some(reply) = server.publish(uri, d.revision) {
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
