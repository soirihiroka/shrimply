use crate::tr;
use adw::prelude::*;
use gtk::{gio, glib};
use serde_json::{Value, json};
use shrimply_components_core::copilot::{Expression, Process};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
    time::Duration,
};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
const SIGN_IN_TIMEOUT: Duration = Duration::from_secs(15 * 60);
const DEVICE_FLOW: &str = "github.copilot.finishDeviceFlow";

thread_local! {
    static SESSION: RefCell<Option<Rc<Session>>> = const { RefCell::new(None) };
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    SigningIn,
    Connected,
    SigningOut,
}

type Reply = Box<dyn FnOnce(&Rc<Session>, Result<Value, String>)>;

struct OpenDocument {
    view: u64,
    uri: String,
    end: Value,
}

pub(super) struct Session {
    process: Process,
    workspace_folders: Value,
    phase: Cell<Phase>,
    status: RefCell<Option<String>>,
    parent: glib::WeakRef<gtk::Window>,
    next: Cell<u64>,
    pending: RefCell<HashMap<u64, (glib::SourceId, Reply)>>,
    document: RefCell<Option<OpenDocument>>,
    redraw: RefCell<Option<glib::WeakRef<gtk::GLArea>>>,
}

impl Session {
    fn start(parent: &gtk::Button) -> Result<(), String> {
        let process = Process::start(&glib::user_config_dir().join("shrimply/copilot"))?;
        let initialize = process.initialize(env!("CARGO_PKG_VERSION"))?;
        let incoming = process.incoming();
        let window = parent.root().and_downcast::<gtk::Window>();
        let session = Rc::new(Self {
            process,
            workspace_folders: initialize["workspaceFolders"].clone(),
            phase: Cell::new(Phase::SigningIn),
            status: RefCell::new(None),
            parent: window
                .as_ref()
                .map_or_else(glib::WeakRef::new, ObjectExt::downgrade),
            next: Cell::new(0),
            pending: RefCell::new(HashMap::new()),
            document: RefCell::new(None),
            redraw: RefCell::new(None),
        });
        SESSION.with_borrow_mut(|slot| *slot = Some(session.clone()));
        let weak = Rc::downgrade(&session);
        glib::spawn_future_local(async move {
            while let Ok(Ok(message)) = incoming.recv().await {
                let Some(session) = weak.upgrade() else {
                    return;
                };
                session.dispatch(message);
            }
            if let Some(session) = weak.upgrade() {
                session.fail(tr!("The Copilot language server stopped.").as_ref());
            }
        });
        if session
            .request(
                "initialize",
                initialize,
                REQUEST_TIMEOUT,
                |session, result| {
                    if let Err(error) = result {
                        session.fail(&error);
                        return;
                    }
                    if !session.notify("initialized", json!({}))
                        || !session.notify(
                            "workspace/didChangeConfiguration",
                            json!({"settings": settings()}),
                        )
                        || session
                            .request("signIn", json!({}), REQUEST_TIMEOUT, Self::sign_in_result)
                            .is_none()
                    {
                        session.fail(tr!("Could not start GitHub sign-in.").as_ref());
                    }
                },
            )
            .is_none()
        {
            session.stop();
            return Err(tr!("Could not initialize the Copilot language server.").to_string());
        }
        Ok(())
    }

    pub(super) fn active() -> Option<Rc<Self>> {
        SESSION.with_borrow(|slot| slot.as_ref().filter(|session| session.connected()).cloned())
    }

    pub(super) fn connected(&self) -> bool {
        self.phase.get() == Phase::Connected && self.current()
    }

    fn current(&self) -> bool {
        SESSION.with_borrow(|slot| {
            slot.as_ref()
                .is_some_and(|session| std::ptr::eq(self, &**session))
        })
    }

    fn stop(&self) {
        SESSION.with_borrow_mut(|slot| {
            if slot
                .as_ref()
                .is_some_and(|session| std::ptr::eq(self, &**session))
            {
                slot.take();
            }
        });
        self.redraw_editor();
    }

    fn redraw_editor(&self) {
        if let Some(area) = self
            .redraw
            .borrow()
            .as_ref()
            .and_then(glib::WeakRef::upgrade)
        {
            area.queue_render();
        }
    }

    fn fail(&self, message: &str) {
        if self.current() {
            self.stop();
            alert(self.parent.upgrade().as_ref(), message);
        }
    }

    fn sign_in_result(session: &Rc<Self>, result: Result<Value, String>) {
        let result = match result {
            Ok(result) => result,
            Err(error) => {
                session.fail(&error);
                return;
            }
        };
        if result["status"] == "AlreadySignedIn" {
            session.phase.set(Phase::Connected);
            return;
        }
        let command = &result["command"];
        let (Some(code), true) = (
            result["userCode"].as_str(),
            command["command"] == DEVICE_FLOW,
        ) else {
            session.fail(tr!("GitHub did not return a device code.").as_ref());
            return;
        };
        let dialog = adw::AlertDialog::new(
            Some(tr!("Sign in to GitHub Copilot").as_ref()),
            Some(tr!("Enter this one-time code in the browser.").as_ref()),
        );
        let code_label = gtk::Label::builder().label(code).selectable(true).build();
        code_label.add_css_class("monospace");
        dialog.set_extra_child(Some(&code_label));
        dialog.add_response("cancel", tr!("Cancel").as_ref());
        dialog.add_response("open", tr!("Copy Code and Open Browser").as_ref());
        dialog.set_default_response(Some("open"));
        dialog.set_close_response("cancel");
        let command = command.clone();
        let code = code.to_owned();
        let weak = Rc::downgrade(session);
        dialog.choose(
            session.parent.upgrade().as_ref(),
            None::<&gio::Cancellable>,
            move |response| {
                let Some(session) = weak.upgrade().filter(|session| session.current()) else {
                    return;
                };
                if response != "open" {
                    session.stop();
                    return;
                }
                if let Some(display) = gtk::gdk::Display::default() {
                    display.clipboard().set_text(&code);
                }
                if session
                    .request(
                        "workspace/executeCommand",
                        command,
                        SIGN_IN_TIMEOUT,
                        |session, result| match result {
                            Ok(result)
                                if !result["user"].is_null()
                                    || matches!(
                                        result["status"].as_str(),
                                        Some("OK" | "SignedIn" | "AlreadySignedIn")
                                    ) =>
                            {
                                session.phase.set(Phase::Connected);
                            }
                            Ok(_) => session
                                .fail(tr!("GitHub Copilot sign-in did not complete.").as_ref()),
                            Err(error) => session.fail(&error),
                        },
                    )
                    .is_none()
                {
                    session.fail(tr!("Could not open GitHub sign-in.").as_ref());
                }
            },
        );
    }

    fn sign_out(self: &Rc<Self>) {
        self.phase.set(Phase::SigningOut);
        self.redraw_editor();
        if self
            .request(
                "signOut",
                json!({}),
                REQUEST_TIMEOUT,
                |session, result| match result {
                    Ok(_) => session.stop(),
                    Err(error) => session.fail(&error),
                },
            )
            .is_none()
        {
            self.fail(tr!("Could not sign out of GitHub Copilot.").as_ref());
        }
    }

    pub(super) fn request(
        self: &Rc<Self>,
        method: &str,
        params: Value,
        timeout: Duration,
        reply: impl FnOnce(&Rc<Self>, Result<Value, String>) + 'static,
    ) -> Option<u64> {
        let id = self.next.get();
        self.next.set(id + 1);
        self.process
            .send(json!({"jsonrpc":"2.0", "id":id, "method":method, "params":params}))
            .ok()?;
        let weak = Rc::downgrade(self);
        let timer = glib::timeout_add_local_once(timeout, move || {
            let Some(session) = weak.upgrade() else {
                return;
            };
            let pending = session.pending.borrow_mut().remove(&id);
            if let Some((_, reply)) = pending {
                session.notify("$/cancelRequest", json!({"id":id}));
                reply(
                    &session,
                    Err(tr!("The Copilot request timed out.").to_string()),
                );
            }
        });
        self.pending
            .borrow_mut()
            .insert(id, (timer, Box::new(reply)));
        Some(id)
    }

    pub(super) fn cancel(&self, id: u64) {
        if let Some((timer, _)) = self.pending.borrow_mut().remove(&id) {
            timer.remove();
            self.notify("$/cancelRequest", json!({"id":id}));
        }
    }

    pub(super) fn notify(&self, method: &str, params: Value) -> bool {
        self.process
            .send(json!({"jsonrpc":"2.0", "method":method, "params":params}))
            .is_ok()
    }

    fn respond(&self, id: &Value, result: Value) {
        let _ = self
            .process
            .send(json!({"jsonrpc":"2.0", "id":id, "result":result}));
    }

    fn dispatch(self: &Rc<Self>, message: Value) {
        if let Some(method) = message["method"].as_str() {
            let params = &message["params"];
            let id = &message["id"];
            match method {
                "workspace/configuration" => {
                    let config = settings();
                    let result = params["items"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|item| match item["section"].as_str() {
                            Some(section) => config[section].clone(),
                            None => config.clone(),
                        })
                        .collect::<Vec<_>>();
                    self.respond(id, json!(result));
                }
                "workspace/workspaceFolders" => {
                    self.respond(id, self.workspace_folders.clone());
                }
                "window/showDocument" => {
                    let success = params["external"] == true
                        && params["uri"].as_str().is_some_and(|uri| {
                            uri.starts_with("https://")
                                && gio::AppInfo::launch_default_for_uri(
                                    uri,
                                    None::<&gio::AppLaunchContext>,
                                )
                                .is_ok()
                        });
                    self.respond(id, json!({"success":success}));
                }
                "window/showMessageRequest" => {
                    let dialog =
                        adw::AlertDialog::new(Some("GitHub Copilot"), params["message"].as_str());
                    let actions = params["actions"].as_array().cloned().unwrap_or_default();
                    for (index, action) in actions.iter().enumerate() {
                        if let Some(title) = action["title"].as_str() {
                            dialog.add_response(&index.to_string(), title);
                        }
                    }
                    dialog.add_response("close", tr!("Close").as_ref());
                    dialog.set_close_response("close");
                    let weak = Rc::downgrade(self);
                    let id = id.clone();
                    dialog.choose(
                        self.parent.upgrade().as_ref(),
                        None::<&gio::Cancellable>,
                        move |response| {
                            if let Some(session) = weak.upgrade() {
                                let action = response
                                    .parse::<usize>()
                                    .ok()
                                    .and_then(|index| actions.get(index))
                                    .cloned();
                                session.respond(&id, json!(action));
                            }
                        },
                    );
                }
                "didChangeStatus" => {
                    let status = match params["kind"].as_str() {
                        Some("Normal") => None,
                        _ => params["message"]
                            .as_str()
                            .filter(|message| !message.is_empty())
                            .map(str::to_owned),
                    };
                    self.status.replace(status);
                }
                _ if !id.is_null() => {
                    let _ = self.process.send(json!({
                        "jsonrpc":"2.0", "id":id, "error":{"code":-32601, "message":"Method not supported"}
                    }));
                }
                _ => {}
            }
        } else if let Some(id) = message["id"].as_u64() {
            let pending = self.pending.borrow_mut().remove(&id);
            if let Some((timer, reply)) = pending {
                timer.remove();
                let result = if message["error"].is_null() {
                    Ok(message["result"].clone())
                } else {
                    Err(message["error"]["message"]
                        .as_str()
                        .unwrap_or("Copilot request failed")
                        .to_owned())
                };
                reply(self, result);
            }
        }
    }

    pub(super) fn sync(
        &self,
        view: u64,
        area: &gtk::GLArea,
        expression: &Expression,
    ) -> Option<Value> {
        let uri = self.process.expression_uri(view).ok()?;
        let identifier = json!({"uri":uri, "version":expression.version()});
        if self
            .document
            .borrow()
            .as_ref()
            .is_some_and(|open| open.view != view)
        {
            self.close_document(None);
            if !self.connected() {
                return None;
            }
        }
        let mut document = self.document.borrow_mut();
        let sent = match document.as_ref() {
            Some(open) => self.notify("textDocument/didChange", json!({
                "textDocument":identifier,
                "contentChanges":[{"range":{"start":{"line":0,"character":0},"end":open.end}, "text":expression.text()}]
            })),
            None => self.notify("textDocument/didOpen", json!({
                    "textDocument":{
                        "uri":uri, "version":expression.version(),
                        "languageId":"ebi", "text":expression.text()
                    }
                })) && self.notify("textDocument/didFocus", json!({"textDocument":{"uri":uri}})),
        };
        if !sent {
            drop(document);
            self.fail(tr!("Could not synchronize the expression with GitHub Copilot.").as_ref());
            return None;
        }
        *document = Some(OpenDocument {
            view,
            uri,
            end: expression.end(),
        });
        self.redraw.replace(Some(area.downgrade()));
        Some(identifier)
    }

    pub(super) fn close_document(&self, view: Option<u64>) {
        let open = {
            let mut document = self.document.borrow_mut();
            if document
                .as_ref()
                .is_none_or(|open| view.is_some_and(|view| view != open.view))
            {
                return;
            }
            document.take()
        };
        if let Some(open) = open
            && !(self.notify(
                "textDocument/didClose",
                json!({"textDocument":{"uri":open.uri}}),
            ) && self.notify("textDocument/didFocus", json!({})))
        {
            self.fail(tr!("Could not close the expression in GitHub Copilot.").as_ref());
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        for (_, (timer, _)) in self.pending.get_mut().drain() {
            timer.remove();
        }
    }
}

fn settings() -> Value {
    json!({"telemetry":{"telemetryLevel":"off"}})
}

fn alert(parent: Option<&gtk::Window>, detail: &str) {
    let dialog = adw::AlertDialog::new(Some("GitHub Copilot"), Some(detail));
    dialog.add_response("close", tr!("Close").as_ref());
    dialog.present(parent);
}

pub fn button() -> gtk::Button {
    let button = gtk::Button::builder()
        .label("Copilot")
        .css_classes(["flat"])
        .build();
    button.connect_clicked(|button| {
        let session = SESSION.with_borrow(Clone::clone);
        let (body, action, title) = match session.as_deref().map(|session| session.phase.get()) {
            Some(Phase::Connected) => (
                session.as_ref().and_then(|session| session.status.borrow().clone())
                    .unwrap_or_else(|| tr!("Copilot is on for Shrimply expression editors in this session.").to_string()),
                "disconnect", tr!("Sign Out").to_string(),
            ),
            Some(Phase::SigningIn) => (
                tr!("Waiting for GitHub sign-in.").to_string(),
                "stop", tr!("Cancel Sign-in").to_string(),
            ),
            Some(Phase::SigningOut) => (
                tr!("Signing out of GitHub Copilot.").to_string(), "close", tr!("Close").to_string(),
            ),
            None => (
                tr!("Enable inline suggestions for this session. Shrimply sends the active expression and relevant Ebi reference text to GitHub Copilot. Install the GitHub Copilot language server on your PATH first.").to_string(),
                "connect", tr!("Connect GitHub Copilot").to_string(),
            ),
        };
        let dialog = adw::AlertDialog::new(Some("GitHub Copilot"), Some(&body));
        dialog.add_response("close", tr!("Close").as_ref());
        if action != "close" {
            dialog.add_response(action, &title);
        }
        dialog.set_close_response("close");
        let button_ref = button.downgrade();
        let session = session.as_ref().map(Rc::downgrade);
        dialog.choose(Some(button), None::<&gio::Cancellable>, move |response| {
            match response.as_str() {
                "connect" if SESSION.with_borrow(Option::is_none) => {
                    if let Some(button) = button_ref.upgrade()
                        && let Err(error) = Session::start(&button)
                    {
                        alert(button.root().and_downcast::<gtk::Window>().as_ref(), &error);
                    }
                }
                "disconnect" | "stop" => {
                    if let Some(session) = session.as_ref().and_then(std::rc::Weak::upgrade)
                        && session.current()
                    {
                        if response == "disconnect" {
                            session.sign_out();
                        } else {
                            session.stop();
                        }
                    }
                }
                _ => {}
            }
        });
    });
    button
}
