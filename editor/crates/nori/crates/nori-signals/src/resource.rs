//! Async derivations owned by the memo's readers.
use super::{Memo, Publication, Runtime, untrack};
use std::rc::Rc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AsyncState<T, E> {
    Pending(Option<T>),
    Ready(T),
    Error { error: E, previous: Option<T> },
}

impl<T, E> AsyncState<T, E> {
    fn into_latest(self) -> Option<T> {
        match self {
            Self::Ready(value) => Some(value),
            Self::Pending(previous) | Self::Error { previous, .. } => previous,
        }
    }
}

impl Runtime {
    /// Track the synchronous source like a memo. A changed key replaces the
    /// in-flight load. Reads inside the future are untracked. The last success
    /// remains available while refreshing and after errors.
    ///
    /// Dropping the last memo cancels the local future and any queued delivery.
    /// Blocking work already running on a worker may still finish.
    pub fn create_resource<K, T, E>(
        &self,
        mut source: impl FnMut() -> K + 'static,
        load: impl AsyncFn(K) -> Result<T, E> + 'static,
    ) -> Memo<AsyncState<T, E>>
    where
        K: Clone + PartialEq + 'static,
        T: 'static,
        E: 'static,
    {
        let read = self.create_signal(Some(AsyncState::Pending(None))).0;
        let state = read.0.clone();
        let runtime = self.clone();
        let load = Rc::new(load);
        let mut active = None;
        let node = self.node(super::Phase::Resource, move || {
            let key = source();
            if active.as_ref().is_some_and(|(last, _, _)| *last == key) {
                return None;
            }
            untrack(|| {
                if active.take().is_some() {
                    let previous = state.committed.take().and_then(AsyncState::into_latest);
                    state.publish(Some(AsyncState::Pending(previous)));
                }
                // The key owns the queued result. Replacing it or unmounting
                // cancels delivery even if the future completed this flush.
                let publication = Rc::<Publication>::default();
                let slot = publication.clone();
                let scheduler = runtime.0.clone();
                let state = state.clone();
                let publish = move |result| {
                    let next = match result {
                        Ok(value) => AsyncState::Ready(value),
                        Err(error) => AsyncState::Error {
                            error,
                            previous: state.committed.take().and_then(AsyncState::into_latest),
                        },
                    };
                    state.publish(Some(next));
                };
                let input = key.clone();
                let load = load.clone();
                let future = async move { load(input).await };
                let operation = runtime.operation(future, move |result| {
                    slot.set(Some(Box::new(move || publish(result))));
                    scheduler
                        .publications
                        .borrow_mut()
                        .push_back(Rc::downgrade(&slot));
                });
                active = Some((key, operation, publication));
            });
            None
        });
        node.run();
        Memo { read, _owner: node }
    }
}
