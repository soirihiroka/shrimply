//! Page-local RPC. Transfer the second port to a worker, or bind it in
//! the same Wasm instance. Each port belongs to exactly one session.
//! JSON strings keep 64-bit fields out of JavaScript's number conversion.
use futures_channel::oneshot;
use serde::{Serialize, de::DeserializeOwned};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    marker::PhantomData,
    rc::Rc,
};
use wasm_bindgen::{JsCast, JsValue, closure::Closure};
use wasm_bindgen_futures::spawn_local;
pub use web_sys::MessagePort;
use web_sys::{Event, MessageChannel, MessageEvent, Worker, js_sys::Array};

type Reply<T> = Result<T, String>;
type Pending<T> = RefCell<Option<HashMap<u64, oneshot::Sender<Reply<T>>>>>;
const CLOSED: &str = "Page IPC disconnected";

fn close(port: &MessagePort) {
    // Also notify browsers without the MessagePort close event.
    let _ = port.post_message(&JsValue::NULL);
    port.close();
}

/// Keep this guard alive for as long as the service should accept calls.
#[must_use = "dropping the listener disconnects its peer"]
pub struct Listener {
    port: MessagePort,
    handler: Closure<dyn FnMut(Event)>,
}

impl Listener {
    fn bind<T: DeserializeOwned>(
        port: MessagePort,
        mut receive: impl FnMut(&MessagePort, Option<(u64, T)>) + 'static,
    ) -> Result<Self, JsValue> {
        let peer = port.clone();
        let handler = Closure::new(move |event: Event| {
            let message = event
                .dyn_ref::<MessageEvent>()
                .filter(|e| e.type_() == "message")
                .and_then(|e| e.data().as_string())
                .and_then(|s| serde_json::from_str(&s).ok());
            if message.is_none() {
                close(&peer);
            }
            receive(&peer, message);
        });
        let callback = handler.as_ref().unchecked_ref();
        port.add_event_listener_with_callback("close", callback)?;
        port.set_onmessageerror(Some(callback));
        port.set_onmessage(Some(callback));
        Ok(Self { port, handler })
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.port.set_onmessage(None);
        self.port.set_onmessageerror(None);
        let _ = self
            .port
            .remove_event_listener_with_callback("close", self.handler.as_ref().unchecked_ref());
        close(&self.port);
    }
}

pub struct Channel<Q, R> {
    connection: Listener,
    worker: Option<Worker>,
    next: Cell<u64>,
    pending: Rc<Pending<R>>,
    request: PhantomData<fn(Q)>,
}

impl<Q, R> Drop for Channel<Q, R> {
    fn drop(&mut self) {
        if let Some(worker) = &self.worker {
            let _ = worker.remove_event_listener_with_callback(
                "error",
                self.connection.handler.as_ref().unchecked_ref(),
            );
        }
    }
}

struct Call<'a, R> {
    id: u64,
    pending: &'a Pending<R>,
}

impl<R> Drop for Call<'_, R> {
    fn drop(&mut self) {
        if let Some(calls) = self.pending.borrow_mut().as_mut() {
            calls.remove(&self.id);
        }
    }
}

impl<Q, R> Channel<Q, R>
where
    Q: Serialize + DeserializeOwned + 'static,
    R: Serialize + DeserializeOwned + 'static,
{
    /// Send the returned port in the worker's initial transfer list.
    pub fn pair() -> Result<(Self, MessagePort), JsValue> {
        let ports = MessageChannel::new()?;
        let pending = Rc::new(Pending::<R>::new(Some(HashMap::new())));
        let replies = pending.clone();
        let connection = Listener::bind::<Reply<R>>(ports.port1(), move |_, message| {
            let Some((id, result)) = message else {
                replies.take();
                return;
            };
            let sender = replies
                .borrow_mut()
                .as_mut()
                .and_then(|calls| calls.remove(&id));
            if let Some(sender) = sender {
                let _ = sender.send(result);
            }
        })?;
        Ok((
            Self {
                connection,
                worker: None,
                next: Cell::new(0),
                pending,
                request: PhantomData,
            },
            ports.port2(),
        ))
    }

    /// Give a worker the service port and reject pending requests on worker errors.
    pub fn connect_worker(worker: &Worker) -> Result<Self, JsValue> {
        let (mut client, port) = Self::pair()?;
        worker.add_event_listener_with_callback(
            "error",
            client.connection.handler.as_ref().unchecked_ref(),
        )?;
        client.worker = Some(worker.clone());
        worker.post_message_with_transfer(&port, &Array::of1(&port))?;
        Ok(client)
    }

    /// Call before forcibly terminating a worker. Browsers need not emit an error on termination.
    pub fn disconnect(&self) {
        if self.pending.take().is_some() {
            close(&self.connection.port);
        }
    }

    /// Calls may finish out of order. Dropping the future forgets its reply.
    pub async fn request(&self, command: Q) -> Reply<R> {
        let id = self.next.get();
        self.next
            .set(id.checked_add(1).expect("page IPC request ID exhausted"));
        let message = serde_json::to_string(&(id, command)).map_err(|e| e.to_string())?;
        let (tx, rx) = oneshot::channel();
        self.pending
            .borrow_mut()
            .as_mut()
            .ok_or(CLOSED)?
            .insert(id, tx);
        let _call = Call {
            id,
            pending: &self.pending,
        };
        self.connection
            .port
            .post_message(&message.into())
            .map_err(|e| format!("Page IPC send failed: {e:?}"))?;
        rx.await.map_err(|_| CLOSED.to_owned())?
    }

    /// Bind the other end on the page or inside a dedicated worker.
    pub fn serve<F: Future<Output = Reply<R>> + 'static>(
        port: MessagePort,
        handle: impl Fn(Q) -> F + 'static,
    ) -> Result<Listener, JsValue> {
        Listener::bind::<Q>(port, move |peer, message| {
            let Some((id, command)) = message else {
                return;
            };
            let response = handle(command);
            let peer = peer.clone();
            spawn_local(async move {
                let result = response.await;
                let message = serde_json::to_string(&(id, result)).unwrap_or_else(|e| {
                    serde_json::to_string(&(id, Reply::<()>::Err(e.to_string())))
                        .expect("string reply")
                });
                if peer.post_message(&message.into()).is_err() {
                    close(&peer);
                }
            });
        })
    }
}
