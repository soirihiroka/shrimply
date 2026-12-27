//! The native Copilot session. Hosts poll it on their UI thread and perform browser launch.
use super::{
    CompletionDocument, Process, complete_login, device_login, saved_login, saved_login_request,
    settings,
};
use async_channel::TryRecvError;
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    collections::HashMap,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
const LOGIN_TIMEOUT: Duration = Duration::from_secs(15 * 60);
const COMPLETION_TIMEOUT: Duration = Duration::from_secs(8);

thread_local! {
    static CLIENT: RefCell<Client> = RefCell::new(Client::default());
}

pub fn with_client<R>(action: impl FnOnce(&mut Client) -> R) -> R {
    CLIENT.with_borrow_mut(action)
}

pub fn close_editor(view: u64) {
    let _ = CLIENT.try_with(|client| client.borrow_mut().close_view(view));
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Account {
    #[default]
    LoggedOut,
    Restoring,
    LoggingIn,
    LoggedIn,
    LoggingOut,
}

impl Account {
    pub fn label(self) -> &'static str {
        match self {
            Self::LoggedOut | Self::Restoring => "Log In",
            Self::LoggingIn => "Cancel Login",
            Self::LoggedIn => "Log Out",
            Self::LoggingOut => "Logging Out…",
        }
    }
}

pub struct DeviceCode {
    pub code: String,
    pub browser_link: Option<String>,
}

struct Browser {
    id: Value,
    url: String,
}

struct Document {
    view: u64,
    uri: String,
    end: Value,
}

enum Reply {
    Initialize,
    Restore,
    Login,
    Authorize,
    Logout,
    Completion(u64, CompletionDocument),
    Ignore,
}

struct Connection {
    process: Process,
    workspace_folders: Value,
    next_id: u64,
    pending: HashMap<u64, (Instant, Reply)>,
    document: Option<Document>,
}

impl Connection {
    fn request(&mut self, method: &str, params: Value, reply: Reply) -> Result<(), String> {
        let id = self.next_id;
        self.next_id += 1;
        self.process
            .send(json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}))?;
        let timeout = match reply {
            Reply::Authorize => LOGIN_TIMEOUT,
            Reply::Completion(..) => COMPLETION_TIMEOUT,
            _ => REQUEST_TIMEOUT,
        };
        self.pending.insert(id, (Instant::now() + timeout, reply));
        Ok(())
    }

    fn notify(&self, method: &str, params: Value) -> Result<(), String> {
        self.process
            .send(json!({"jsonrpc":"2.0","method":method,"params":params}))
    }

    fn respond(&self, id: Value, result: Value) -> Result<(), String> {
        self.process
            .send(json!({"jsonrpc":"2.0","id":id,"result":result}))
    }

    fn cancel_where(&mut self, mut predicate: impl FnMut(Instant, &Reply) -> bool) -> Vec<Reply> {
        let mut ids = Vec::new();
        for (&id, &(deadline, ref reply)) in &self.pending {
            if predicate(deadline, reply) {
                ids.push(id);
            }
        }
        let mut removed = Vec::with_capacity(ids.len());
        for id in ids {
            if let Some((_, reply)) = self.pending.remove(&id) {
                let _ = self.notify("$/cancelRequest", json!({"id": id}));
                removed.push(reply);
            }
        }
        removed
    }

    fn close_document(&mut self) -> Result<(), String> {
        if let Some(doc) = self.document.take() {
            self.notify(
                "textDocument/didClose",
                json!({"textDocument":{"uri":doc.uri}}),
            )?;
            self.notify("textDocument/didFocus", json!({}))?;
        }
        Ok(())
    }
}

#[derive(Default)]
pub struct Client {
    connection: Option<Connection>,
    account: Account,
    enabled: bool,
    login_code: Option<String>,
    browser: Option<Browser>,
    prompt: Option<DeviceCode>,
    message: Option<(Value, Value)>,
    error: Option<String>,
    completion: Option<(u64, CompletionDocument, Value)>,
    generation: u64,
    restore_attempted: bool,
}

impl Client {
    pub fn account(&self) -> Account {
        self.account
    }

    pub fn enabled(&self) -> bool {
        self.account == Account::LoggedIn && self.enabled
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn browser_url(&self) -> Option<&str> {
        Some(&self.browser.as_ref()?.url)
    }

    pub fn device_code(&self) -> Option<&DeviceCode> {
        self.prompt.as_ref()
    }

    pub fn message(&self) -> Option<(&Value, &Value)> {
        self.message.as_ref().map(|(id, params)| (id, params))
    }

    pub fn answer_message(&mut self, id: &Value, choice: Option<usize>) -> Result<(), String> {
        if self
            .message
            .as_ref()
            .is_some_and(|(pending, _)| pending == id)
        {
            let (id, params) = self.message.take().expect("pending Copilot message");
            let answer = choice
                .and_then(|choice| params["actions"].get(choice))
                .cloned()
                .unwrap_or(Value::Null);
            self.connection_mut().respond(id, answer)?;
        }
        Ok(())
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn log_in(&mut self, config: &Path) -> Result<Option<u64>, String> {
        if !matches!(self.account, Account::LoggedOut | Account::Restoring) {
            return Ok(None);
        }
        self.restore_attempted = true;
        self.reset();
        self.start(config, Account::LoggingIn)
            .map(|()| Some(self.generation))
    }

    pub fn log_out(&mut self) -> Result<(), String> {
        if self.account == Account::LoggedIn {
            self.error = None;
            self.clear_suggestions()?;
            self.connection_mut()
                .request("signOut", json!({}), Reply::Logout)?;
            self.account = Account::LoggingOut;
        }
        Ok(())
    }

    pub fn restore_once(&mut self, config: impl FnOnce() -> PathBuf) {
        if !std::mem::replace(&mut self.restore_attempted, true)
            && self.account == Account::LoggedOut
        {
            let _ = self.start(&config(), Account::Restoring);
        }
    }

    fn start(&mut self, config: &Path, account: Account) -> Result<(), String> {
        let process = Process::start(config, account == Account::Restoring)?;
        let initialize = process.initialize(env!("CARGO_PKG_VERSION"))?;
        let mut connection = Connection {
            process,
            workspace_folders: initialize["workspaceFolders"].clone(),
            next_id: 0,
            pending: HashMap::new(),
            document: None,
        };
        connection.request("initialize", initialize, Reply::Initialize)?;
        self.enabled = connection.process.inline_enabled();
        self.connection = Some(connection);
        self.account = account;
        Ok(())
    }

    pub fn cancel_login(&mut self) {
        if self.account == Account::LoggingIn {
            self.reset();
        }
    }

    pub fn browser_opened(&mut self, success: bool) {
        let Some(browser) = self.browser.take() else {
            return;
        };
        let Some(connection) = &self.connection else {
            return;
        };
        let sent = connection.respond(browser.id, json!({"success":success}));
        if self.try_or_fail(sent)
            && let Some(code) = self.login_code.take()
        {
            self.prompt = Some(DeviceCode {
                code,
                browser_link: (!success).then_some(browser.url),
            });
        }
    }

    pub fn set_inline_enabled(&mut self, enabled: bool) -> Result<(), String> {
        if self.account != Account::LoggedIn || enabled == self.enabled {
            return Ok(());
        }
        self.connection_mut()
            .process
            .set_inline_enabled(enabled)
            .map_err(|error| error.to_string())?;
        self.generation = self.generation.wrapping_add(1);
        self.enabled = enabled;
        if !enabled {
            let result = self.clear_suggestions();
            self.try_or_fail(result);
        }
        Ok(())
    }

    fn reset(&mut self) {
        *self = Self {
            generation: self.generation.wrapping_add(1),
            restore_attempted: self.restore_attempted,
            ..Self::default()
        };
    }

    fn failed(&mut self, error: String) {
        let restoring = self.account == Account::Restoring;
        self.reset();
        if !restoring {
            self.error = Some(error);
        }
    }

    fn try_or_fail(&mut self, result: Result<(), String>) -> bool {
        if let Err(error) = result {
            self.failed(error);
            false
        } else {
            true
        }
    }

    fn connection_mut(&mut self) -> &mut Connection {
        self.connection
            .as_mut()
            .expect("Copilot account has a connection")
    }

    pub fn poll(&mut self) {
        let Some(connection) = &self.connection else {
            return;
        };
        let incoming = connection.process.incoming();
        loop {
            match incoming.try_recv() {
                Ok(Ok(message)) => {
                    let result = self.dispatch(message);
                    self.try_or_fail(result);
                    if self.connection.is_none() {
                        return;
                    }
                }
                Ok(Err(error)) => {
                    self.failed(error);
                    return;
                }
                Err(TryRecvError::Closed) => {
                    self.failed("The Copilot language server stopped.".into());
                    return;
                }
                Err(TryRecvError::Empty) => break,
            }
        }
        let connection = self.connection_mut();
        if connection.pending.is_empty() {
            return;
        }
        let now = Instant::now();
        for reply in connection.cancel_where(|deadline, _| deadline <= now) {
            let result = self.reply(reply, Err("The Copilot request timed out.".into()));
            self.try_or_fail(result);
            if self.connection.is_none() {
                break;
            }
        }
    }

    fn dispatch(&mut self, mut message: Value) -> Result<(), String> {
        let Some(obj) = message.as_object_mut() else {
            return Ok(());
        };
        let id = obj.remove("id").unwrap_or(Value::Null);
        match obj.get("method").and_then(Value::as_str) {
            Some("workspace/configuration") => {
                let config = settings();
                let items: Vec<_> = obj
                    .get("params")
                    .and_then(|p| p["items"].as_array())
                    .into_iter()
                    .flatten()
                    .map(|item| {
                        item["section"]
                            .as_str()
                            .map_or_else(|| config.clone(), |name| config[name].clone())
                    })
                    .collect();
                self.connection_mut().respond(id, json!(items))?;
            }
            Some("workspace/workspaceFolders") => {
                let connection = self.connection_mut();
                connection.respond(id, connection.workspace_folders.clone())?;
            }
            Some("window/showDocument") => {
                let url = (self.account == Account::LoggingIn && self.browser.is_none())
                    .then(|| obj.get("params"))
                    .flatten()
                    .filter(|p| p["external"] == true)
                    .and_then(|p| p["uri"].as_str())
                    .filter(|url| url.starts_with("https://"))
                    .map(String::from);
                if let Some(url) = url {
                    self.browser = Some(Browser { id, url });
                } else {
                    self.connection_mut()
                        .respond(id, json!({"success":false}))?;
                }
            }
            Some("window/showMessageRequest") => {
                let params = obj.remove("params").unwrap_or(Value::Null);
                if self.account == Account::LoggingIn
                    && self.message.is_none()
                    && params["message"].is_string()
                {
                    self.message = Some((id, params));
                } else {
                    self.connection_mut().respond(id, Value::Null)?;
                }
            }
            Some(_) if !id.is_null() => {
                self.connection_mut().process.send(json!({
                    "jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"Method not supported"}
                }))?;
            }
            Some(_) => {}
            None => {
                if let Some(id) = id.as_u64()
                    && let Some((_, reply)) = self.connection_mut().pending.remove(&id)
                {
                    let result = match obj.remove("error").filter(|e| !e.is_null()) {
                        None => Ok(obj.remove("result").unwrap_or(Value::Null)),
                        Some(error) => Err(error["message"]
                            .as_str()
                            .unwrap_or("Copilot request failed")
                            .into()),
                    };
                    self.reply(reply, result)?;
                }
            }
        }
        Ok(())
    }

    fn reply(&mut self, reply: Reply, result: Result<Value, String>) -> Result<(), String> {
        match reply {
            Reply::Initialize => {
                result?;
                let restoring = self.account == Account::Restoring;
                let connection = self.connection_mut();
                connection.notify("initialized", json!({}))?;
                connection.notify(
                    "workspace/didChangeConfiguration",
                    json!({"settings":settings()}),
                )?;
                if restoring {
                    let (method, params) = saved_login_request();
                    connection.request(method, params, Reply::Restore)?;
                } else {
                    connection.request("signIn", json!({}), Reply::Login)?;
                }
            }
            Reply::Restore => {
                if result.as_ref().is_ok_and(saved_login) {
                    self.signed_in()?;
                } else {
                    self.reset();
                }
            }
            Reply::Login => {
                let result = result?;
                if result["status"] == "AlreadySignedIn" {
                    self.signed_in()?;
                } else {
                    let (code, command) =
                        device_login(&result).ok_or("GitHub did not return a device code.")?;
                    self.login_code = Some(code.into());
                    self.connection_mut().request(
                        "workspace/executeCommand",
                        command.clone(),
                        Reply::Authorize,
                    )?;
                }
            }
            Reply::Authorize => {
                if !complete_login(&result?) {
                    return Err("GitHub Copilot sign-in did not complete.".into());
                }
                self.signed_in()?;
            }
            Reply::Logout => match result {
                Ok(_) => self.reset(),
                Err(error) => {
                    self.account = Account::LoggedIn;
                    self.error = Some(error);
                }
            },
            Reply::Completion(view, document) => {
                if let Ok(result) = result
                    && self.enabled()
                {
                    self.completion = Some((view, document, result));
                }
            }
            Reply::Ignore => {}
        }
        Ok(())
    }

    fn signed_in(&mut self) -> Result<(), String> {
        self.account = Account::LoggedIn;
        self.login_code = None;
        self.prompt = None;
        if let Some(browser) = self.browser.take() {
            self.connection_mut()
                .respond(browser.id, json!({"success":false}))?;
        }
        if let Some((id, _)) = self.message.take() {
            self.connection_mut().respond(id, Value::Null)?;
        }
        Ok(())
    }

    pub fn suggest(&mut self, view: u64, document: CompletionDocument, manual: bool) {
        if self.enabled() {
            let result = self.request_suggestion(view, document, manual);
            self.try_or_fail(result);
        }
    }

    fn request_suggestion(
        &mut self,
        view: u64,
        document: CompletionDocument,
        manual: bool,
    ) -> Result<(), String> {
        self.cancel_suggestion(None);
        let connection = self.connection_mut();
        if connection
            .document
            .as_ref()
            .is_some_and(|doc| doc.view != view)
        {
            connection.close_document()?;
        }
        let uri = connection.process.document_uri(view)?;
        let identifier = json!({"uri":uri,"version":document.version()});
        if let Some(doc) = &connection.document {
            connection.notify("textDocument/didChange", json!({
                "textDocument":identifier,
                "contentChanges":[{"range":{"start":{"line":0,"character":0},"end":doc.end},"text":document.text()}]
            }))?;
        } else {
            connection.notify(
                "textDocument/didOpen",
                json!({"textDocument":{
                    "uri":uri,"version":document.version(),"languageId":"ebi","text":document.text()
                }}),
            )?;
            connection.notify("textDocument/didFocus", json!({"textDocument":{"uri":uri}}))?;
        }
        connection.document = Some(Document {
            view,
            uri,
            end: document.end(),
        });
        connection.request(
            "textDocument/inlineCompletion",
            json!({
                "textDocument":identifier, "position":document.position(),
                "context":{"triggerKind":if manual { 1 } else { 2 }},
                "formattingOptions":{"tabSize":4,"insertSpaces":true}
            }),
            Reply::Completion(view, document),
        )
    }

    pub fn take_completion(&mut self, view: u64) -> Option<(CompletionDocument, Value)> {
        if self.completion.as_ref()?.0 != view {
            return None;
        }
        self.completion
            .take()
            .map(|(_, document, result)| (document, result))
    }

    pub fn cancel_suggestion(&mut self, view: Option<u64>) {
        if self
            .completion
            .as_ref()
            .is_some_and(|result| view.is_none_or(|view| result.0 == view))
        {
            self.completion = None;
        }
        if let Some(connection) = &mut self.connection {
            connection.cancel_where(|_, reply| {
                matches!(reply, Reply::Completion(active, _) if view.is_none_or(|v| *active == v))
            });
        }
    }

    pub fn close_view(&mut self, view: u64) {
        self.cancel_suggestion(Some(view));
        if let Some(connection) = &mut self.connection
            && connection
                .document
                .as_ref()
                .is_some_and(|doc| doc.view == view)
        {
            let result = connection.close_document();
            self.try_or_fail(result);
        }
    }

    fn clear_suggestions(&mut self) -> Result<(), String> {
        self.cancel_suggestion(None);
        self.connection_mut().close_document()
    }

    pub fn shown(&self, item: &Value) {
        if self.enabled()
            && let Some(connection) = &self.connection
        {
            let _ = connection.notify("textDocument/didShowCompletion", json!({"item":item}));
        }
    }

    pub fn accepted(&mut self, item: &Value) {
        let command = &item["command"];
        if self.enabled() && command["command"] == "github.copilot.didAcceptCompletionItem" {
            let _ = self.connection_mut().request(
                "workspace/executeCommand",
                command.clone(),
                Reply::Ignore,
            );
        }
    }
}
