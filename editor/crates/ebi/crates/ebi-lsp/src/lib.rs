//! Ebi language server, with optional read-only runtime queries supplied by its host.
mod features;
mod runtime;
mod stdlib;
mod text;
pub mod transport;
mod type_display;
mod workspace;

use serde_json::{Value, json};
use std::io::{BufRead, Write};
use workspace::Workspace;

pub use text::{Document as TextDocument, uri as file_uri};

pub type RuntimeQuery<'a> = &'a mut dyn FnMut(&std::path::Path) -> Result<Value, String>;

#[derive(Default)]
struct Server<'a> {
    workspace: Workspace,
    runtime: Option<RuntimeQuery<'a>>,
    initialized: bool,
    shutdown: bool,
}

/// Run the standalone server without a project runtime connection.
pub fn run(input: impl BufRead, output: impl Write) -> Result<u8, String> {
    run_with_runtime(input, output, None)
}

/// Run an LSP session; the host owns discovery and read-only runtime access.
pub fn run_with_runtime(
    mut input: impl BufRead,
    mut output: impl Write,
    runtime: Option<RuntimeQuery<'_>>,
) -> Result<u8, String> {
    let mut server = Server {
        runtime,
        ..Default::default()
    };
    while let Some(message) = transport::read(&mut input)? {
        if message.get("method").and_then(Value::as_str) == Some("exit") {
            return Ok(u8::from(!server.shutdown));
        }
        for response in server.handle(message) {
            transport::write(&mut output, &response)?;
        }
    }
    Ok(u8::from(!server.shutdown))
}

fn response(id: Value, result: Value) -> Value {
    json!({"jsonrpc":"2.0","id":id,"result":result})
}
fn error(id: Value, code: i32, message: impl Into<String>) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message.into()}})
}
fn log(message: impl Into<String>) -> Value {
    json!({"jsonrpc":"2.0","method":"window/logMessage","params":{"type":1,"message":message.into()}})
}
fn reply(id: Value, err_code: i32, result: Result<Value, String>) -> Vec<Value> {
    vec![match result {
        Ok(value) => response(id, value),
        Err(message) => error(id, err_code, message),
    }]
}
fn check_source_len(text: &str) -> Result<(), String> {
    if text.len() > ebi_lang::Limits::default().max_source_bytes {
        return Err("document exceeds Ebi's source-byte limit".into());
    }
    Ok(())
}

impl Server<'_> {
    fn handle(&mut self, message: Value) -> Vec<Value> {
        let req_id = || message.get("id").cloned().unwrap_or(Value::Null);
        if message["jsonrpc"] != "2.0" {
            return vec![error(req_id(), -32600, "expected a JSON-RPC 2.0 message")];
        }
        let Some(method) = message["method"].as_str() else {
            return if message.get("result").is_some() || message.get("error").is_some() {
                Vec::new()
            } else {
                vec![error(req_id(), -32600, "request requires method")]
            };
        };
        let id = message.get("id").cloned();
        let params = &message["params"];
        if method == "initialize" {
            let Some(id) = id else {
                return vec![log("initialize requires a request ID")];
            };
            if self.initialized {
                return vec![error(id, -32600, "server was already initialized")];
            }
            let roots = params["workspaceFolders"]
                .as_array()
                .map(|folders| {
                    folders
                        .iter()
                        .filter_map(|f| f["uri"].as_str())
                        .collect::<Vec<_>>()
                })
                .unwrap_or_else(|| params["rootUri"].as_str().into_iter().collect());
            for uri in roots {
                match text::path(uri).and_then(|p| p.canonicalize().map_err(|e| e.to_string())) {
                    Ok(root) => self.workspace.roots.push(root),
                    Err(msg) => return vec![error(id, -32602, format!("workspace root: {msg}"))],
                }
            }
            self.workspace.snippet_support = params["capabilities"]["textDocument"]["completion"]["completionItem"]["snippetSupport"]
                .as_bool()
                .unwrap_or(false);
            self.initialized = true;
            return vec![response(
                id,
                json!({
                    "serverInfo":{"name":"ebi-lsp","version":env!("CARGO_PKG_VERSION")},
                    "capabilities":{
                        "positionEncoding":"utf-16",
                        "textDocumentSync":{"openClose":true,"change":2,"save":{"includeText":true}},
                        "experimental":{"ebiRuntime":self.runtime.is_some()},
                        "completionProvider":{"triggerCharacters":[".","-","<","/"," ","=","\""]},
                        "hoverProvider":true,"definitionProvider":true,
                        "signatureHelpProvider":{"triggerCharacters":["(",","]},
                        "documentSymbolProvider":true,"inlayHintProvider":true,"documentFormattingProvider":true,
                        "semanticTokensProvider":{"legend":{"tokenTypes":features::TOKEN_TYPES,"tokenModifiers":["declaration"]},"full":true}
                    }
                }),
            )];
        }
        if !self.initialized {
            return id.map_or_else(Vec::new, |id| {
                vec![error(id, -32002, "server is not initialized")]
            });
        }
        if self.shutdown {
            return id.map_or_else(Vec::new, |id| {
                vec![error(id, -32600, "server has shut down; send exit")]
            });
        }
        let doc = &params["textDocument"];
        match method {
            "ebi/stdlib" => {
                id.map_or_else(Vec::new, |id| vec![response(id, json!(stdlib::content()))])
            }
            "ebi/runtime" => {
                let Some(id) = id else { return Vec::new() };
                let Some(query) = self.runtime.as_mut() else {
                    return vec![error(
                        id,
                        -32601,
                        "Runtime queries require shrimply ebi lsp",
                    )];
                };
                let result = doc["uri"]
                    .as_str()
                    .ok_or_else(|| "request requires textDocument.uri".to_owned())
                    .and_then(|uri| self.workspace.open_doc(uri))
                    .and_then(|opened| query(&opened.path));
                reply(id, -32603, result)
            }
            "initialized" | "$/cancelRequest" | "$/setTrace" => Vec::new(),
            "shutdown" => {
                self.shutdown = true;
                id.map_or_else(Vec::new, |id| vec![response(id, Value::Null)])
            }
            "textDocument/didOpen" => (|| {
                let uri = doc["uri"].as_str().ok_or("didOpen requires URI")?;
                let text = doc["text"].as_str().ok_or("didOpen requires text")?;
                let version = doc["version"]
                    .as_i64()
                    .ok_or("didOpen requires integer version")?;
                check_source_len(text)?;
                self.workspace.open(uri, text.into(), version)?;
                Ok(self.workspace.refresh(Some(uri)))
            })()
            .unwrap_or_else(|msg: String| vec![log(msg)]),
            "textDocument/didChange" => (|| {
                let uri = doc["uri"].as_str().ok_or("didChange requires URI")?;
                let version = doc["version"]
                    .as_i64()
                    .ok_or("didChange requires integer version")?;
                let changes = params["contentChanges"]
                    .as_array()
                    .ok_or("didChange requires contentChanges")?;
                let opened = self
                    .workspace
                    .documents
                    .get_mut(uri)
                    .ok_or("changed document is not open")?;
                if version <= opened.document.version {
                    return Ok(Vec::new());
                }
                let changed = opened.document.changed(version, changes)?;
                check_source_len(&changed.text)?;
                opened.document = changed;
                Ok(self.workspace.refresh(Some(uri)))
            })()
            .unwrap_or_else(|msg: String| vec![log(msg)]),
            "textDocument/didSave" => {
                let Some(uri) = doc["uri"].as_str() else {
                    return vec![log("didSave requires URI")];
                };
                if let Some(text) = params["text"].as_str()
                    && let Some(opened) = self.workspace.documents.get_mut(uri)
                {
                    opened.document = text::Document::new(text.into(), opened.document.version);
                }
                self.workspace.refresh(Some(uri))
            }
            "textDocument/didClose" => {
                let Some(uri) = doc["uri"].as_str() else {
                    return vec![log("didClose requires URI")];
                };
                self.workspace.close(uri);
                self.workspace.refresh(Some(uri))
            }
            "workspace/didChangeWatchedFiles" => params["changes"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|c| c["uri"].as_str())
                .map(str::to_owned)
                .collect::<Vec<_>>()
                .into_iter()
                .flat_map(|uri| self.workspace.refresh(Some(&uri)))
                .collect(),
            "textDocument/completion"
            | "textDocument/hover"
            | "textDocument/definition"
            | "textDocument/signatureHelp"
            | "textDocument/documentSymbol"
            | "textDocument/inlayHint"
            | "textDocument/formatting"
            | "textDocument/semanticTokens/full" => {
                let Some(id) = id else { return Vec::new() };
                let result = (|| {
                    let uri = doc["uri"]
                        .as_str()
                        .ok_or("request requires textDocument.uri")?;
                    match method {
                        "textDocument/completion" => features::completion(
                            &self.workspace,
                            uri,
                            &params["position"],
                            params["context"]["triggerCharacter"].as_str(),
                        ),
                        "textDocument/hover" => {
                            let mut hover =
                                features::hover(&self.workspace, uri, &params["position"])?;
                            features::animation_hover(
                                &mut self.workspace,
                                uri,
                                &params["position"],
                                &mut hover,
                            );
                            if let Some(query) = self.runtime.as_mut() {
                                runtime::hover(
                                    &self.workspace,
                                    uri,
                                    &params["position"],
                                    &mut hover,
                                    &mut **query,
                                );
                            }
                            Ok(hover)
                        }
                        "textDocument/definition" => {
                            features::definition(&self.workspace, uri, &params["position"])
                        }
                        "textDocument/signatureHelp" => {
                            features::signature(&self.workspace, uri, &params["position"])
                        }
                        "textDocument/inlayHint" => {
                            features::inlay_hints(&mut self.workspace, uri, &params["range"])
                        }
                        "textDocument/formatting" => {
                            features::formatting(&self.workspace, uri, &params["options"])
                        }
                        "textDocument/semanticTokens/full" => {
                            features::semantic_tokens(&self.workspace, uri)
                        }
                        _ => features::document_symbols(&self.workspace, uri),
                    }
                })();
                reply(id, -32602, result)
            }
            _ => id.map_or_else(Vec::new, |id| {
                vec![error(
                    id,
                    -32601,
                    format!("method '{method}' is not implemented"),
                )]
            }),
        }
    }
}
