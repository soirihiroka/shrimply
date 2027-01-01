//! Independent read and write loops keep push notifications live when the editor is idle.
use ebi_lsp::transport::{read, write};
use serde_json::{Value, json};
use std::{
    io::BufReader,
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver, Sender},
    thread,
};

pub(super) struct Transport {
    child: Child,
    output: Sender<Value>,
    pub replies: Receiver<Result<Value, String>>,
}

impl Transport {
    pub fn start(
        command: &mut Command,
        initialization_options: Value,
        wake: impl Fn() + Send + 'static,
    ) -> std::io::Result<Self> {
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let mut output = child.stdin.take().unwrap();
        let mut input = BufReader::new(child.stdout.take().unwrap());
        let (send, outgoing) = mpsc::channel();
        let (incoming, replies) = mpsc::channel();
        let client = Self {
            child,
            output: send.clone(),
            replies,
        };

        thread::Builder::new().name("nori-lsp".into()).spawn(move || {
            let run = || -> Result<(), String> {
                let capabilities = json!({
                    "workspace":{"workspaceEdit":{"documentChanges":true}},
                    "textDocument":{
                        "publishDiagnostics":{"versionSupport":true},
                        "documentSymbol":{"hierarchicalDocumentSymbolSupport":true},
                        "rangeFormatting":{},
                        "hover":{"contentFormat":["plaintext","markdown"]},
                        "completion":{"completionItem":{
                            "snippetSupport":true, "labelDetailsSupport":true,
                            "documentationFormat":["plaintext","markdown"],
                            "resolveSupport":{"properties":["detail","documentation","additionalTextEdits"]}
                        }},
                        "signatureHelp":{"signatureInformation":{
                            "parameterInformation":{"labelOffsetSupport":true},
                            "activeParameterSupport":true
                        }},
                        "codeAction":{
                            "codeActionLiteralSupport":{"codeActionKind":{"valueSet":["quickfix"]}},
                            "resolveSupport":{"properties":["edit"]},"dataSupport":true
                        }
                    }
                });
                write(&mut output,&json!({"jsonrpc":"2.0","id":0,"method":"initialize",
                    "params":{"processId":std::process::id(),"rootUri":null,
                        "capabilities":capabilities,"initializationOptions":initialization_options}
                }))?;
                // Serialize initialization ahead of didOpen, even on a slow server.
                let mut writer = Some((output, outgoing));
                while let Some(msg) = read(&mut input)? {
                    if let Some(method) = msg["method"].as_str() {
                        if let Some(id) = msg.get("id") {
                            let reply = json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"Unsupported client method"}});
                            if let Some((output, _)) = &mut writer {
                                write(output,&reply)?;
                            } else {
                                send.send(reply).map_err(|_| "Language server stopped")?;
                            }
                            continue;
                        }
                        if method != "textDocument/publishDiagnostics" { continue; }
                    } else if msg["id"] == 0 {
                        if let Some(error) = msg.get("error") { return Err(format!("initialize: {error}")); }
                        let (mut output, queue) = writer.take().ok_or("Duplicate initialization")?;
                        write(&mut output, &json!({"jsonrpc":"2.0","method":"initialized","params":{}}))?;
                        thread::Builder::new().name("nori-lsp-write".into()).spawn(move || {
                            for message in queue {
                                if write(&mut output,&message).is_err() { break; }
                            }
                        }).map_err(|err| err.to_string())?;
                    }
                    if incoming.send(Ok(msg)).is_err() { return Ok(()); }
                    wake();
                }
                Err("Language server closed stdout".into())
            };
            if let Err(error) = run() {
                let _ = incoming.send(Err(error));
                wake();
            }
        })?;
        Ok(client)
    }

    pub fn send(&self, message: Value) -> Result<(), String> {
        self.output
            .send(message)
            .map_err(|_| "Language server stopped".into())
    }
}

impl Drop for Transport {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
