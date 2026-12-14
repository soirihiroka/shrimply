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

const ERR_NOT_INITIALIZED: i32 = -32002;
const ERR_INVALID_REQUEST: i32 = -32600;
const ERR_METHOD_NOT_FOUND: i32 = -32601;
const ERR_INVALID_PARAMS: i32 = -32602;
const ERR_INTERNAL: i32 = -32603;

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
    (text.len() <= ebi_lang::Limits::default().max_source_bytes)
        .then_some(())
        .ok_or_else(|| "document exceeds Ebi's source-byte limit".into())
}

impl Server<'_> {
    fn handle(&mut self, message: Value) -> Vec<Value> {
        let req_id = || message.get("id").cloned().unwrap_or(Value::Null);
        if message["jsonrpc"] != "2.0" {
            return vec![error(req_id(), ERR_INVALID_REQUEST, "expected a JSON-RPC 2.0 message")];
        }
        let Some(method) = message["method"].as_str() else {
            return if message.get("result").is_some() || message.get("error").is_some() {
                Vec::new()
            } else {
                vec![error(req_id(), ERR_INVALID_REQUEST, "request requires method")]
            };
        };
        let (id, params) = (message.get("id").cloned(), &message["params"]);
        if method == "initialize" {
            return self.handle_initialize(id, params);
        }
        if !self.initialized {
            return id.map_or_else(Vec::new, |id| {
                vec![error(id, ERR_NOT_INITIALIZED, "server is not initialized")]
            });
        }
        if self.shutdown {
            return id.map_or_else(Vec::new, |id| {
                vec![error(id, ERR_INVALID_REQUEST, "server has shut down; send exit")]
            });
        }
        match method {
            "initialized" | "$/cancelRequest" | "$/setTrace" => Vec::new(),
            "textDocument/didOpen"
            | "textDocument/didChange"
            | "textDocument/didSave"
            | "textDocument/didClose" => self
                .handle_doc_notification(method, params)
                .unwrap_or_else(|msg| vec![log(msg)]),
            "workspace/didChangeWatchedFiles" => params["changes"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|c| c["uri"].as_str().map(str::to_owned))
                .collect::<Vec<_>>()
                .into_iter()
                .flat_map(|uri| self.workspace.refresh(Some(&uri)))
                .collect(),
            _ => id.map_or_else(Vec::new, |id| self.handle_request(id, method, params)),
        }
    }

    fn handle_initialize(&mut self, id: Option<Value>, params: &Value) -> Vec<Value> {
        let Some(id) = id else {
            return vec![log("initialize requires a request ID")];
        };
        if self.initialized {
            return vec![error(id, ERR_INVALID_REQUEST, "server was already initialized")];
        }
        let roots: Vec<_> = params["workspaceFolders"]
            .as_array()
            .map(|f| f.iter().filter_map(|v| v["uri"].as_str()).collect())
            .unwrap_or_else(|| params["rootUri"].as_str().into_iter().collect());
        for uri in roots {
            match text::path(uri).and_then(|p| p.canonicalize().map_err(|e| e.to_string())) {
                Ok(root) => self.workspace.roots.push(root),
                Err(msg) => return vec![error(id, ERR_INVALID_PARAMS, format!("workspace root: {msg}"))],
            }
        }
        self.workspace.snippet_support = params["capabilities"]["textDocument"]["completion"]
            ["completionItem"]["snippetSupport"]
            .as_bool()
            .unwrap_or(false);
        self.initialized = true;
        vec![response(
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
        )]
    }

    fn handle_doc_notification(
        &mut self,
        method: &str,
        params: &Value,
    ) -> Result<Vec<Value>, String> {
        let doc = &params["textDocument"];
        let uri = doc["uri"]
            .as_str()
            .ok_or_else(|| format!("{} requires URI", &method[13..]))?;
        match method {
            "textDocument/didOpen" => {
                let text = doc["text"].as_str().ok_or("didOpen requires text")?;
                let version = doc["version"]
                    .as_i64()
                    .ok_or("didOpen requires integer version")?;
                check_source_len(text)?;
                self.workspace.open(uri, text.into(), version)?;
            }
            "textDocument/didChange" => {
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
            }
            "textDocument/didSave" => {
                if let Some(text) = params["text"].as_str()
                    && let Some(opened) = self.workspace.documents.get_mut(uri)
                {
                    opened.document = text::Document::new(text.into(), opened.document.version);
                }
            }
            _ => self.workspace.close(uri),
        }
        Ok(self.workspace.refresh(Some(uri)))
    }

    fn handle_request(&mut self, id: Value, method: &str, params: &Value) -> Vec<Value> {
        let uri = || {
            params["textDocument"]["uri"]
                .as_str()
                .ok_or_else(|| "request requires textDocument.uri".to_owned())
        };
        let pos = &params["position"];
        match method {
            "ebi/stdlib" => vec![response(id, json!(stdlib::content()))],
            "ebi/runtime" => {
                let Some(query) = self.runtime.as_mut() else {
                    return vec![error(id, ERR_METHOD_NOT_FOUND, "Runtime queries require shrimply ebi lsp")];
                };
                let result = uri()
                    .and_then(|u| self.workspace.open_doc(u))
                    .and_then(|opened| query(&opened.path));
                reply(id, ERR_INTERNAL, result)
            }
            "shutdown" => {
                self.shutdown = true;
                vec![response(id, Value::Null)]
            }
            _ => {
                let result = match method {
                    "textDocument/completion" => uri().and_then(|u| {
                        features::completion(
                            &self.workspace,
                            u,
                            pos,
                            params["context"]["triggerCharacter"].as_str(),
                        )
                    }),
                    "textDocument/hover" => uri().and_then(|u| {
                        let mut hover = features::hover(&self.workspace, u, pos)?;
                        features::animation_hover(&mut self.workspace, u, pos, &mut hover);
                        if let Some(query) = self.runtime.as_mut() {
                            runtime::hover(&self.workspace, u, pos, &mut hover, &mut **query);
                        }
                        Ok(hover)
                    }),
                    "textDocument/definition" => {
                        uri().and_then(|u| features::definition(&self.workspace, u, pos))
                    }
                    "textDocument/signatureHelp" => {
                        uri().and_then(|u| features::signature(&self.workspace, u, pos))
                    }
                    "textDocument/inlayHint" => uri()
                        .and_then(|u| features::inlay_hints(&mut self.workspace, u, &params["range"])),
                    "textDocument/formatting" => uri()
                        .and_then(|u| features::formatting(&self.workspace, u, &params["options"])),
                    "textDocument/semanticTokens/full" => {
                        uri().and_then(|u| features::semantic_tokens(&self.workspace, u))
                    }
                    "textDocument/documentSymbol" => {
                        uri().and_then(|u| features::document_symbols(&self.workspace, u))
                    }
                    _ => {
                        return vec![error(
                            id,
                            ERR_METHOD_NOT_FOUND,
                            format!("method '{method}' is not implemented"),
                        )];
                    }
                };
                reply(id, ERR_INVALID_PARAMS, result)
            }
        }
    }
}
