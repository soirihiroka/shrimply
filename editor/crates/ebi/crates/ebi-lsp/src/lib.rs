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

const NOT_INIT: i32 = -32002;
const BAD_REQ: i32 = -32600;
const NO_METHOD: i32 = -32601;
const BAD_PARAMS: i32 = -32602;
const INTERNAL: i32 = -32603;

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
fn doc_uri(params: &Value) -> Result<&str, String> {
    params["textDocument"]["uri"]
        .as_str()
        .ok_or_else(|| "request requires textDocument.uri".into())
}

impl Server<'_> {
    fn handle(&mut self, message: Value) -> Vec<Value> {
        let req_id = || message.get("id").cloned().unwrap_or(Value::Null);
        if message["jsonrpc"] != "2.0" {
            return vec![error(req_id(), BAD_REQ, "expected a JSON-RPC 2.0 message")];
        }
        let Some(method) = message["method"].as_str() else {
            return if message.get("result").is_some() || message.get("error").is_some() {
                Vec::new()
            } else {
                vec![error(req_id(), BAD_REQ, "request requires method")]
            };
        };
        let (id, params) = (message.get("id").cloned(), &message["params"]);
        if method == "initialize" {
            return self.handle_initialize(id, params);
        }
        if !self.initialized {
            return id.map_or_else(Vec::new, |id| {
                vec![error(id, NOT_INIT, "server is not initialized")]
            });
        }
        if self.shutdown {
            return id.map_or_else(Vec::new, |id| {
                vec![error(id, BAD_REQ, "server has shut down; send exit")]
            });
        }
        match method {
            "initialized" | "$/cancelRequest" | "$/setTrace" => Vec::new(),
            "textDocument/didOpen"
            | "textDocument/didChange"
            | "textDocument/didSave"
            | "textDocument/didClose" => {
                let action = method.strip_prefix("textDocument/").unwrap_or(method);
                self.handle_doc_notification(action, params)
                    .unwrap_or_else(|msg| vec![log(msg)])
            }
            "workspace/didChangeWatchedFiles" => {
                let uris: Vec<_> = params["changes"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|c| c["uri"].as_str().map(str::to_owned))
                    .collect();
                uris.into_iter()
                    .flat_map(|u| self.workspace.refresh(Some(&u)))
                    .collect()
            }
            _ => id.map_or_else(Vec::new, |id| self.handle_request(id, method, params)),
        }
    }

    fn handle_initialize(&mut self, id: Option<Value>, params: &Value) -> Vec<Value> {
        let Some(id) = id else {
            return vec![log("initialize requires a request ID")];
        };
        if self.initialized {
            return vec![error(id, BAD_REQ, "server was already initialized")];
        }
        let roots: Vec<_> = params["workspaceFolders"]
            .as_array()
            .map(|f| f.iter().filter_map(|v| v["uri"].as_str()).collect())
            .unwrap_or_else(|| params["rootUri"].as_str().into_iter().collect());
        for uri in roots {
            match text::path(uri).and_then(|p| p.canonicalize().map_err(|e| e.to_string())) {
                Ok(root) => self.workspace.roots.push(root),
                Err(msg) => return vec![error(id, BAD_PARAMS, format!("workspace root: {msg}"))],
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
        action: &str,
        params: &Value,
    ) -> Result<Vec<Value>, String> {
        let doc = &params["textDocument"];
        let uri = doc["uri"]
            .as_str()
            .ok_or_else(|| format!("{action} requires URI"))?;
        let ver = || {
            doc["version"]
                .as_i64()
                .ok_or_else(|| format!("{action} requires integer version"))
        };
        match action {
            "didOpen" => {
                let text = doc["text"].as_str().ok_or("didOpen requires text")?;
                check_source_len(text)?;
                self.workspace.open(uri, text.into(), ver()?)?;
            }
            "didChange" => {
                let v = ver()?;
                let changes = params["contentChanges"]
                    .as_array()
                    .ok_or("didChange requires contentChanges")?;
                let opened = self
                    .workspace
                    .documents
                    .get_mut(uri)
                    .ok_or("changed document is not open")?;
                if v <= opened.document.version {
                    return Ok(Vec::new());
                }
                let changed = opened.document.changed(v, changes)?;
                check_source_len(&changed.text)?;
                opened.document = changed;
            }
            "didSave" => {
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
        match method {
            "ebi/stdlib" => vec![response(id, json!(stdlib::content()))],
            "ebi/runtime" => {
                let Some(query) = self.runtime.as_mut() else {
                    return vec![error(
                        id,
                        NO_METHOD,
                        "Runtime queries require shrimply ebi lsp",
                    )];
                };
                let r = doc_uri(params)
                    .and_then(|u| self.workspace.open_doc(u))
                    .and_then(|o| query(&o.path));
                reply(id, INTERNAL, r)
            }
            "shutdown" => {
                self.shutdown = true;
                vec![response(id, Value::Null)]
            }
            "textDocument/completion"
            | "textDocument/hover"
            | "textDocument/definition"
            | "textDocument/signatureHelp"
            | "textDocument/documentSymbol"
            | "textDocument/inlayHint"
            | "textDocument/formatting"
            | "textDocument/semanticTokens/full" => {
                let pos = &params["position"];
                let doc_method = method.strip_prefix("textDocument/").unwrap_or(method);
                let r = doc_uri(params).and_then(|uri| match doc_method {
                    "completion" => features::completion(
                        &self.workspace,
                        uri,
                        pos,
                        params["context"]["triggerCharacter"].as_str(),
                    ),
                    "hover" => {
                        let mut hover = features::hover(&self.workspace, uri, pos)?;
                        features::animation_hover(&mut self.workspace, uri, pos, &mut hover);
                        if let Some(query) = self.runtime.as_mut() {
                            runtime::hover(&self.workspace, uri, pos, &mut hover, &mut **query);
                        }
                        Ok(hover)
                    }
                    "definition" => features::definition(&self.workspace, uri, pos),
                    "signatureHelp" => features::signature(&self.workspace, uri, pos),
                    "documentSymbol" => features::document_symbols(&self.workspace, uri),
                    "inlayHint" => {
                        features::inlay_hints(&mut self.workspace, uri, &params["range"])
                    }
                    "formatting" => features::formatting(&self.workspace, uri, &params["options"]),
                    "semanticTokens/full" => features::semantic_tokens(&self.workspace, uri),
                    _ => unreachable!("matched textDocument method: {method}"),
                });
                reply(id, BAD_PARAMS, r)
            }
            _ => vec![error(
                id,
                NO_METHOD,
                format!("method '{method}' is not implemented"),
            )],
        }
    }
}
