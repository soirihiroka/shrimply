use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::mpsc;

#[derive(Clone, Debug)]
pub enum CommitStatus {
    InProgress(Arc<str>),
    SavePending,
    Saving,
    SaveFailed(String),
    Idle,
}

#[derive(Clone)]
pub(super) enum SaveStatus {
    Saved,
    Pending,
    Saving,
    Failed(String),
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) enum StatusEvent {
    Finish,
    Save(SaveStatus),
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) struct StatusSender(mpsc::Sender<StatusEvent>);

#[cfg(not(target_arch = "wasm32"))]
impl StatusSender {
    pub(super) fn post(&self, event: StatusEvent) {
        let _ = self.0.send(event);
    }
}

type Listener = Rc<dyn Fn(CommitStatus)>;

struct Manager {
    listeners: Vec<Listener>,
    actions: Vec<Arc<str>>,
    save_status: SaveStatus,
}

thread_local! {
    static MANAGER: RefCell<Manager> = const { RefCell::new(Manager {
        listeners: Vec::new(),
        actions: Vec::new(),
        save_status: SaveStatus::Saved,
    }) };
    #[cfg(not(target_arch = "wasm32"))]
    static EVENTS: (mpsc::Sender<StatusEvent>, mpsc::Receiver<StatusEvent>) = mpsc::channel();
}

pub fn connect_commit_status(listener: impl Fn(CommitStatus) + 'static) {
    let listener = Rc::new(listener);
    let status = MANAGER.with(|manager| {
        let mut manager = manager.borrow_mut();
        manager.listeners.push(listener.clone());
        manager.current()
    });
    listener(status);
}

pub(super) fn begin(message: &str) -> Arc<str> {
    let label: Arc<str> = message.into();
    update(|manager| manager.actions.push(label.clone()));
    label
}

pub(super) fn finish() {
    update(|manager| {
        manager.actions.pop();
    });
}

pub(super) fn set_save(status: SaveStatus) {
    update(|manager| manager.save_status = status);
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn sender() -> StatusSender {
    EVENTS.with(|(sender, _)| StatusSender(sender.clone()))
}

pub fn poll() {
    #[cfg(not(target_arch = "wasm32"))]
    while let Ok(event) = EVENTS.with(|(_, receiver)| receiver.try_recv()) {
        match event {
            StatusEvent::Finish => finish(),
            StatusEvent::Save(status) => set_save(status),
        }
    }
}

fn update(change: impl FnOnce(&mut Manager)) {
    let (status, listeners) = MANAGER.with(|manager| {
        let mut manager = manager.borrow_mut();
        change(&mut manager);
        (manager.current(), manager.listeners.clone())
    });
    for listener in listeners {
        listener(status.clone());
    }
}

impl Manager {
    fn current(&self) -> CommitStatus {
        if matches!(self.save_status, SaveStatus::Saving) {
            return CommitStatus::Saving;
        }
        if let Some(message) = self.actions.last() {
            return CommitStatus::InProgress(message.clone());
        }
        match &self.save_status {
            SaveStatus::Saved => CommitStatus::Idle,
            SaveStatus::Pending => CommitStatus::SavePending,
            SaveStatus::Saving => CommitStatus::Saving,
            SaveStatus::Failed(error) => CommitStatus::SaveFailed(error.clone()),
        }
    }
}
