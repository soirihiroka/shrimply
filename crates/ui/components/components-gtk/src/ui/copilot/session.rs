use super::Inline;
use crate::tr;
use adw::prelude::*;
use gtk::{gio, glib};
use serde_json::{Value, json};
use shrimply_components_core::copilot::{
    Expression, Process, complete_login, device_login, saved_login, saved_login_request, settings,
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::{Rc, Weak},
    time::Duration,
};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
const SIGN_IN_TIMEOUT: Duration = Duration::from_secs(15 * 60);

thread_local! {
    static SESSION: RefCell<Option<Rc<Session>>> = const { RefCell::new(None) };
    static RESTORE_ATTEMPTED: Cell<bool> = const { Cell::new(false) };
    static ACCOUNT_BUTTONS: RefCell<Vec<AccountButtons>> = const { RefCell::new(Vec::new()) };
    static COMPLETION_SWITCHES: RefCell<Vec<glib::WeakRef<adw::SwitchRow>>> = const { RefCell::new(Vec::new()) };
}

struct AccountButtons {
    login: glib::WeakRef<gtk::Button>,
    logout: glib::WeakRef<gtk::Button>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Restoring,
    SigningIn,
    Connected,
    SigningOut,
}

type Reply = Box<dyn FnOnce(&Rc<Session>, Result<Value, String>)>;

struct OpenDocument {
    view: u64,
    uri: String,
    end: Value,
    inline: Weak<Inline>,
    area: glib::WeakRef<gtk::GLArea>,
}

impl OpenDocument {
    fn dismiss(&self) {
        if let Some(inline) = self.inline.upgrade() {
            inline.dismiss();
        }
        if let Some(area) = self.area.upgrade() {
            area.queue_render();
        }
    }
}

pub(super) struct Session {
    process: Process,
    workspace_folders: Value,
    phase: Cell<Phase>,
    inline_enabled: Cell<bool>,
    sign_in_code: Cell<Option<String>>,
    sign_in_dialog: glib::WeakRef<adw::AlertDialog>,
    parent: glib::WeakRef<gtk::Window>,
    next: Cell<u64>,
    pending: RefCell<HashMap<u64, (glib::SourceId, Reply)>>,
    document: RefCell<Option<OpenDocument>>,
}

impl Session {
    fn start(window: Option<&gtk::Window>, phase: Phase) -> Result<(), String> {
        let process = Process::start(
            &glib::user_config_dir().join("shrimply/copilot"),
            phase == Phase::Restoring,
        )?;
        let initialize = process.initialize(env!("CARGO_PKG_VERSION"))?;
        let incoming = process.incoming();
        let session = Rc::new(Self {
            inline_enabled: Cell::new(process.inline_enabled()),
            process,
            workspace_folders: initialize["workspaceFolders"].clone(),
            phase: Cell::new(phase),
            sign_in_code: Cell::new(None),
            sign_in_dialog: glib::WeakRef::new(),
            parent: window.map_or_else(glib::WeakRef::new, ObjectExt::downgrade),
            next: Cell::new(0),
            pending: RefCell::new(HashMap::new()),
            document: RefCell::new(None),
        });
        SESSION.with_borrow_mut(|slot| *slot = Some(session.clone()));
        update_controls();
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
                move |session, result| {
                    if let Err(error) = result {
                        session.fail(&error);
                        return;
                    }
                    if !session.notify("initialized", json!({}))
                        || !session.notify(
                            "workspace/didChangeConfiguration",
                            json!({"settings": settings()}),
                        )
                    {
                        session.fail(tr!("Could not start GitHub sign-in.").as_ref());
                        return;
                    }
                    if phase == Phase::Restoring {
                        let (method, params) = saved_login_request();
                        if session
                            .request(method, params, REQUEST_TIMEOUT, |session, result| {
                                if result.as_ref().is_ok_and(saved_login) {
                                    session.set_phase(Phase::Connected);
                                } else {
                                    session.stop();
                                }
                            })
                            .is_none()
                        {
                            session.stop();
                        }
                    } else if session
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
        SESSION
            .with_borrow(Clone::clone)
            .filter(|session| session.suggestions_enabled())
    }

    pub(super) fn suggestions_enabled(&self) -> bool {
        self.phase.get() == Phase::Connected && self.inline_enabled.get() && self.current()
    }

    fn set_phase(&self, phase: Phase) {
        self.phase.set(phase);
        update_controls();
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
        update_controls();
        self.close_sign_in_dialog();
        if let Some(document) = self.document.borrow_mut().take() {
            document.dismiss();
        }
    }

    fn fail(&self, message: &str) {
        if self.current() {
            self.stop();
            if self.phase.get() != Phase::Restoring {
                alert(self.parent.upgrade().as_ref(), message);
            }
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
            session.set_phase(Phase::Connected);
            return;
        }
        let Some((code, command)) = device_login(&result) else {
            session.fail(tr!("GitHub did not return a device code.").as_ref());
            return;
        };
        session.sign_in_code.set(Some(code.to_owned()));
        if session
            .request(
                "workspace/executeCommand",
                command.clone(),
                SIGN_IN_TIMEOUT,
                |session, result| match result {
                    Ok(result) if complete_login(&result) => {
                        session.set_phase(Phase::Connected);
                        session.close_sign_in_dialog();
                    }
                    Ok(_) => session.fail(tr!("GitHub Copilot sign-in did not complete.").as_ref()),
                    Err(error) => session.fail(&error),
                },
            )
            .is_none()
        {
            session.fail(tr!("Could not open GitHub sign-in.").as_ref());
        }
    }

    fn show_sign_in_dialog(self: &Rc<Self>, code: String, browser_link: Option<&str>) {
        let dialog = adw::AlertDialog::new(
            Some(tr!("Sign in to GitHub Copilot").as_ref()),
            Some(tr!("Enter this one-time code in the browser.").as_ref()),
        );
        let content = gtk::Box::new(gtk::Orientation::Vertical, 8);
        let code_label = gtk::Label::builder().label(&code).selectable(true).build();
        code_label.add_css_class("monospace");
        let copy = gtk::Button::with_label(tr!("Copy Code").as_ref());
        copy.set_halign(gtk::Align::Center);
        copy.connect_clicked(move |button| {
            button.clipboard().set_text(&code);
            crate::toast::show_confirmation_for_widget(button, "Code copied");
        });
        content.append(&code_label);
        content.append(&copy);
        if let Some(uri) = browser_link {
            content.append(&gtk::LinkButton::with_label(
                uri,
                tr!("Open GitHub").as_ref(),
            ));
        }
        let toasts = adw::ToastOverlay::new();
        toasts.set_child(Some(&content));
        dialog.set_extra_child(Some(&toasts));
        dialog.add_response("cancel", tr!("Cancel").as_ref());
        dialog.set_close_response("cancel");
        let weak = Rc::downgrade(self);
        dialog.connect_closed(move |_| {
            if let Some(session) = weak.upgrade()
                && session.current()
                && session.phase.get() == Phase::SigningIn
            {
                session.sign_in_dialog.set(None);
                session.stop();
            }
        });
        self.sign_in_dialog.set(Some(&dialog));
        dialog.present(self.parent.upgrade().as_ref());
    }

    fn close_sign_in_dialog(&self) {
        self.sign_in_code.take();
        if let Some(dialog) = self.sign_in_dialog.upgrade() {
            self.sign_in_dialog.set(None);
            dialog.force_close();
        }
    }

    fn sign_out(self: &Rc<Self>) {
        self.set_phase(Phase::SigningOut);
        self.close_document(None);
        if !self.current() {
            return;
        }
        if self
            .request(
                "signOut",
                json!({}),
                REQUEST_TIMEOUT,
                |session, result| match result {
                    Ok(_) => session.stop(),
                    Err(error) => {
                        session.set_phase(Phase::Connected);
                        alert(session.parent.upgrade().as_ref(), &error);
                    }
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
                "window/showDocument" if self.phase.get() == Phase::Restoring => {
                    self.respond(id, json!({"success":false}));
                }
                "window/showDocument" => {
                    let uri = params["uri"]
                        .as_str()
                        .filter(|uri| params["external"] == true && uri.starts_with("https://"));
                    let success = uri.is_some_and(|uri| {
                        gio::AppInfo::launch_default_for_uri(uri, None::<&gio::AppLaunchContext>)
                            .is_ok()
                    });
                    self.respond(id, json!({"success":success}));
                    if let Some(code) = self.sign_in_code.take() {
                        self.show_sign_in_dialog(code, uri.filter(|_| !success));
                    }
                }
                "window/showMessageRequest" if self.phase.get() == Phase::Restoring => {
                    self.respond(id, Value::Null);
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
        inline: &Rc<Inline>,
        area: &gtk::GLArea,
        expression: &Expression,
    ) -> Option<Value> {
        let view = inline.view;
        let uri = self.process.expression_uri(view).ok()?;
        let identifier = json!({"uri":uri, "version":expression.version()});
        if self
            .document
            .borrow()
            .as_ref()
            .is_some_and(|open| open.view != view)
        {
            self.close_document(None);
            if !self.suggestions_enabled() {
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
            inline: Rc::downgrade(inline),
            area: area.downgrade(),
        });
        Some(identifier)
    }

    pub(super) fn close_document(&self, view: Option<u64>) -> bool {
        let open = {
            let mut document = self.document.borrow_mut();
            if document
                .as_ref()
                .is_none_or(|open| view.is_some_and(|view| view != open.view))
            {
                return false;
            }
            document.take()
        };
        let Some(open) = open else {
            return false;
        };
        open.dismiss();
        if !(self.notify(
            "textDocument/didClose",
            json!({"textDocument":{"uri":open.uri}}),
        ) && self.notify("textDocument/didFocus", json!({})))
        {
            self.fail(tr!("Could not close the expression in GitHub Copilot.").as_ref());
        }
        true
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        for (_, (timer, _)) in self.pending.get_mut().drain() {
            timer.remove();
        }
    }
}

fn alert(parent: Option<&gtk::Window>, detail: &str) {
    let dialog = adw::AlertDialog::new(Some("GitHub Copilot"), Some(detail));
    dialog.add_response("close", tr!("Close").as_ref());
    dialog.present(parent);
}

fn update_controls() {
    let (phase, inline_enabled) = SESSION.with_borrow(|slot| {
        slot.as_ref().map_or((None, false), |session| {
            (Some(session.phase.get()), session.inline_enabled.get())
        })
    });
    ACCOUNT_BUTTONS.with_borrow_mut(|buttons| {
        buttons.retain(|buttons| {
            let (Some(login), Some(logout)) = (buttons.login.upgrade(), buttons.logout.upgrade())
            else {
                return false;
            };
            let show_logout = matches!(phase, Some(Phase::Connected | Phase::SigningOut));
            let signing_out = phase == Some(Phase::SigningOut);
            let login_label = if phase == Some(Phase::SigningIn) {
                tr!("Cancel Login")
            } else {
                tr!("Log In")
            };
            let logout_label = if signing_out {
                tr!("Logging Out…")
            } else {
                tr!("Log Out")
            };
            login.set_visible(!show_logout);
            login.set_label(login_label.as_ref());
            logout.set_visible(show_logout);
            logout.set_label(logout_label.as_ref());
            logout.set_sensitive(!signing_out);
            true
        });
    });
    COMPLETION_SWITCHES.with_borrow_mut(|rows| {
        rows.retain(|row| {
            let Some(row) = row.upgrade() else {
                return false;
            };
            let connected = phase == Some(Phase::Connected);
            row.set_visible(connected);
            row.set_active(connected && inline_enabled);
            true
        });
    });
}

pub fn restore_account(window: &gtk::Window) {
    if !RESTORE_ATTEMPTED.with(|attempted| attempted.replace(true))
        && SESSION.with_borrow(Option::is_none)
    {
        let _ = Session::start(Some(window), Phase::Restoring);
    }
}

pub fn account_controls() -> gtk::Box {
    let login = gtk::Button::new();
    login.connect_clicked(|button| {
        let session = SESSION.with_borrow(Clone::clone);
        let window = button.root().and_downcast::<gtk::Window>();
        if let Some(session) = session {
            match session.phase.get() {
                Phase::Restoring => session.stop(),
                Phase::SigningIn => {
                    session.stop();
                    return;
                }
                Phase::Connected | Phase::SigningOut => return,
            }
        }
        if let Err(error) = Session::start(window.as_ref(), Phase::SigningIn) {
            alert(window.as_ref(), &error);
        }
    });
    let logout = gtk::Button::new();
    logout.connect_clicked(|button| {
        let session = SESSION.with_borrow(Clone::clone);
        if let Some(session) = session.filter(|session| session.phase.get() == Phase::Connected) {
            session
                .parent
                .set(button.root().and_downcast::<gtk::Window>().as_ref());
            session.sign_out();
        }
    });
    let controls = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    controls.append(&login);
    controls.append(&logout);
    ACCOUNT_BUTTONS.with_borrow_mut(|buttons| {
        buttons.push(AccountButtons {
            login: login.downgrade(),
            logout: logout.downgrade(),
        });
    });
    update_controls();
    controls
}

pub fn completion_switch() -> adw::SwitchRow {
    let row = adw::SwitchRow::builder()
        .title(tr!("Inline Suggestions").as_ref())
        .build();
    row.connect_active_notify(|row| {
        let session = SESSION.with_borrow(Clone::clone);
        let Some(session) = session.filter(|session| session.phase.get() == Phase::Connected)
        else {
            return;
        };
        let enabled = row.is_active();
        if session.inline_enabled.get() == enabled {
            return;
        }
        match session.process.set_inline_enabled(enabled) {
            Ok(()) => {
                session.inline_enabled.set(enabled);
                if !enabled {
                    session.close_document(None);
                }
            }
            Err(error) => alert(
                row.root().and_downcast::<gtk::Window>().as_ref(),
                &error.to_string(),
            ),
        }
        update_controls();
    });
    COMPLETION_SWITCHES.with_borrow_mut(|rows| rows.push(row.downgrade()));
    update_controls();
    row
}
