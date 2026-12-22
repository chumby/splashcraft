//! The language server's messages, apart from the connection: one [`Session`] per client.
//! It keeps the client's open documents (full-text sync), answers `initialize`,
//! `textDocument/documentSymbol` and `shutdown`, and sends `textDocument/publishDiagnostics`
//! whenever a document opens, changes or is saved.

use std::collections::HashMap;

use serde_json::{Value, json};

use crate::{Diagnostic, Language, Pos, SymbolKind, check, symbols};

/// An open document.
#[derive(Debug, Clone)]
struct Doc {
    text: String,
    lang: Language,
}

/// One client's state.
#[derive(Debug, Default)]
pub struct Session {
    docs: HashMap<String, Doc>,
    shut_down: bool,
}

/// What handling a message gave: messages to send back, and whether the client asked to
/// end (`exit`).
#[derive(Debug, Default)]
pub struct Reply {
    pub send: Vec<Value>,
    pub exit: bool,
}

impl Session {
    pub fn new() -> Self {
        Self::default()
    }

    /// Handles one message from the client.
    pub fn handle(&mut self, msg: &Value) -> Reply {
        let mut r = Reply::default();
        let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
        let id = msg.get("id").cloned();
        let params = msg.get("params").cloned().unwrap_or(Value::Null);
        let result = |v: Value| json!({"jsonrpc": "2.0", "id": id, "result": v});
        match method {
            "initialize" => r.send.push(result(json!({
                "capabilities": {
                    "textDocumentSync": {"openClose": true, "change": 1, "save": {"includeText": true}},
                    "documentSymbolProvider": true,
                },
                "serverInfo": {"name": "SplashCraft", "version": env!("CARGO_PKG_VERSION")},
            }))),
            "shutdown" => {
                self.shut_down = true;
                r.send.push(result(Value::Null));
            }
            "exit" => r.exit = true,
            "textDocument/didOpen" => {
                let d = &params["textDocument"];
                let uri = d["uri"].as_str().unwrap_or("").to_owned();
                let text = d["text"].as_str().unwrap_or("").to_owned();
                let lang = d["languageId"]
                    .as_str()
                    .and_then(Language::from_lsp_id)
                    .unwrap_or_else(|| Language::detect(&uri, &text));
                self.docs.insert(uri.clone(), Doc { text, lang });
                r.send.push(self.diagnostics(&uri));
            }
            "textDocument/didChange" => {
                let uri = params["textDocument"]["uri"].as_str().unwrap_or("");
                // Full sync: the last change is the whole text.
                let text = params["contentChanges"]
                    .as_array()
                    .and_then(|c| c.last())
                    .and_then(|c| c["text"].as_str());
                if let (Some(doc), Some(text)) = (self.docs.get_mut(uri), text) {
                    doc.text = text.to_owned();
                    // An .as file's version follows its first word.
                    if matches!(doc.lang, Language::As2 | Language::As3) {
                        doc.lang = Language::detect(uri, &doc.text);
                    }
                    r.send.push(self.diagnostics(uri));
                }
            }
            "textDocument/didSave" => {
                let uri = params["textDocument"]["uri"].as_str().unwrap_or("");
                if let (Some(doc), Some(text)) = (self.docs.get_mut(uri), params["text"].as_str())
                {
                    doc.text = text.to_owned();
                }
                if self.docs.contains_key(uri) {
                    r.send.push(self.diagnostics(uri));
                }
            }
            "textDocument/didClose" => {
                let uri = params["textDocument"]["uri"].as_str().unwrap_or("");
                self.docs.remove(uri);
                r.send.push(publish(uri, Vec::new()));
            }
            "textDocument/documentSymbol" => {
                let uri = params["textDocument"]["uri"].as_str().unwrap_or("");
                let list = match self.docs.get(uri) {
                    Some(d) => symbols(&d.text, d.lang)
                        .iter()
                        .map(|s| {
                            let range = lsp_range(&d.text, s.pos, crate::pos_of(&d.text, s.end));
                            json!({
                                "name": s.label().trim_start(),
                                "kind": match s.kind {
                                    SymbolKind::Class => 5,
                                    SymbolKind::Interface => 11,
                                    SymbolKind::Getter | SymbolKind::Setter => 7,
                                    SymbolKind::Heading => 15,
                                    SymbolKind::Function => 12,
                                },
                                "range": range,
                                "selectionRange": range,
                            })
                        })
                        .collect(),
                    None => Vec::new(),
                };
                r.send.push(result(Value::Array(list)));
            }
            _ if id.is_some() && !method.is_empty() => r.send.push(json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": {"code": -32601, "message": format!("Unsupported method: {method}")},
            })),
            // Notifications we don't need, and replies to requests we never make.
            _ => {}
        }
        r
    }

    fn diagnostics(&self, uri: &str) -> Value {
        let Some(d) = self.docs.get(uri) else {
            return publish(uri, Vec::new());
        };
        let name = uri.rsplit('/').next().unwrap_or(uri);
        let list = check(d.lang, name, &d.text)
            .iter()
            .map(|g: &Diagnostic| {
                json!({
                    "range": lsp_range(&d.text, g.start, g.end),
                    "severity": if g.error { 1 } else { 2 },
                    "source": "splashcraft",
                    "message": g.message,
                })
            })
            .collect();
        publish(uri, list)
    }

    /// Whether `shutdown` came (an `exit` after it is a clean end).
    pub fn is_shut_down(&self) -> bool {
        self.shut_down
    }
}

fn publish(uri: &str, list: Vec<Value>) -> Value {
    json!({
        "jsonrpc": "2.0",
        "method": "textDocument/publishDiagnostics",
        "params": {"uri": uri, "diagnostics": list},
    })
}

/// An LSP range (UTF-16 columns, as the protocol counts them) for `a`..`b`.
fn lsp_range(text: &str, a: Pos, b: Pos) -> Value {
    json!({"start": lsp_pos(text, a), "end": lsp_pos(text, b)})
}

fn lsp_pos(text: &str, p: Pos) -> Value {
    let line = text.split('\n').nth(p.line as usize).unwrap_or("");
    let units: usize = line.chars().take(p.col as usize).map(char::len_utf16).sum();
    json!({"line": p.line, "character": units})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_change_symbols() {
        let mut s = Session::new();
        let r = s.handle(&json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}));
        assert_eq!(
            r.send[0]["result"]["capabilities"]["documentSymbolProvider"],
            true
        );
        let uri = "file:///p/A.as";
        let r = s.handle(
            &json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{
            "textDocument":{"uri":uri,"languageId":"actionscript","version":1,
                "text":"package {\n class A {\n  function f() { var = ; }\n }\n}"}}}),
        );
        let d = &r.send[0]["params"]["diagnostics"];
        assert_eq!(d.as_array().map(Vec::len), Some(1), "{d}");
        assert_eq!(d[0]["range"]["start"]["line"], 2);
        let r = s.handle(
            &json!({"jsonrpc":"2.0","method":"textDocument/didChange","params":{
            "textDocument":{"uri":uri,"version":2},
            "contentChanges":[{"text":"package {\n class A {\n  function g() {}\n }\n}"}]}}),
        );
        assert_eq!(r.send[0]["params"]["diagnostics"], json!([]));
        let r = s.handle(
            &json!({"jsonrpc":"2.0","id":2,"method":"textDocument/documentSymbol",
            "params":{"textDocument":{"uri":uri}}}),
        );
        let names: Vec<&str> = r.send[0]["result"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, ["A", "g"]);
        let r =
            s.handle(&json!({"jsonrpc":"2.0","id":3,"method":"textDocument/hover","params":{}}));
        assert_eq!(r.send[0]["error"]["code"], -32601);
        let r = s.handle(&json!({"jsonrpc":"2.0","id":4,"method":"shutdown"}));
        assert!(r.send[0]["result"].is_null() && s.is_shut_down());
        assert!(s.handle(&json!({"jsonrpc":"2.0","method":"exit"})).exit);
    }

    #[test]
    fn utf16_columns() {
        let t = "😀x";
        assert_eq!(lsp_pos(t, Pos { line: 0, col: 1 })["character"], 2);
    }
}
