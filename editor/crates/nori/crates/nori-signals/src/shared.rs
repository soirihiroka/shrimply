//! Native signals shared with workers. Only the UI subscribes and runs effects.
use super::{LocalTask, ReadSignal, Runtime, assert_write_phase};
use std::sync::{Arc, RwLock};

/// Keep this owner in the component. Dropping it closes the writer and
/// cancels pending publication. Surviving readers retain the last commit.
pub struct ArcSignal<T> {
    /// Tracked UI accessor. Reading it never locks.
    pub local: ReadSignal<Arc<T>>,
    /// Untracked worker accessor. Cloning a snapshot releases the lock before use.
    pub read: ArcReadSignal<T>,
    pub write: ArcWriteSignal<T>,
    _task: LocalTask,
}

pub struct ArcReadSignal<T>(Arc<RwLock<Arc<T>>>);
pub struct ArcWriteSignal<T>(async_channel::Sender<T>);

impl<T> Clone for ArcReadSignal<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T> Clone for ArcWriteSignal<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T> ArcReadSignal<T> {
    pub fn get(&self) -> Arc<T> {
        self.0.read().expect("shared signal").clone()
    }
}

impl<T> ArcWriteSignal<T> {
    /// The newest pending value wins. Return the value if the owner unmounted.
    pub fn set(&self, value: T) -> Result<(), T> {
        assert_write_phase();
        self.0.force_send(value).map(|_| ()).map_err(|err| err.0)
    }
}

impl Runtime {
    /// Opt in to cross-thread reads and writes. A worker wake schedules the
    /// normal UI flush, which publishes one immutable snapshot to both readers.
    pub fn create_arc_signal<T: Send + Sync + PartialEq + 'static>(
        &self,
        value: T,
    ) -> ArcSignal<T> {
        let initial = Arc::new(value);
        let (local, _) = self.create_signal(initial.clone());
        let state = local.0.clone();
        let snapshot = Arc::new(RwLock::new(initial));
        let read = ArcReadSignal(snapshot.clone());
        let (send, receive) = async_channel::bounded::<T>(1);
        let task = self.spawn_local(async move {
            while let Ok(next) = receive.recv().await {
                if **state.committed.borrow() != next {
                    let next = Arc::new(next);
                    *snapshot.write().expect("shared signal") = next.clone();
                    state.publish(next);
                }
                // A continuously writing worker must not monopolize a UI flush.
                if !receive.is_empty() {
                    let mut yielded = false;
                    std::future::poll_fn(|cx| {
                        if std::mem::replace(&mut yielded, true) {
                            return std::task::Poll::Ready(());
                        }
                        cx.waker().wake_by_ref();
                        std::task::Poll::Pending
                    })
                    .await;
                }
            }
        });
        ArcSignal {
            local,
            read,
            write: ArcWriteSignal(send),
            _task: task,
        }
    }
}
