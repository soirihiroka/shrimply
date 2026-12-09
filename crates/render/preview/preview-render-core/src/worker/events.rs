use std::sync::{Arc, Mutex, mpsc};

pub type Wake = Arc<dyn Fn() + Send + Sync>;

pub struct EventSender<T> {
    sender: mpsc::SyncSender<Option<T>>,
    latest: Arc<Mutex<Option<T>>>,
    wake: Option<Wake>,
}

impl<T> Clone for EventSender<T> {
    fn clone(&self) -> Self {
        Self {
            sender: self.sender.clone(),
            latest: self.latest.clone(),
            wake: self.wake.clone(),
        }
    }
}

impl<T> EventSender<T> {
    pub(super) fn channel(capacity: usize, wake: Option<Wake>) -> (Self, EventReceiver<T>) {
        let (sender, receiver) = mpsc::sync_channel(capacity);
        let latest = Arc::new(Mutex::new(None));
        (
            Self {
                sender,
                latest: latest.clone(),
                wake,
            },
            EventReceiver { receiver, latest },
        )
    }

    pub fn send(&self, event: T) -> bool {
        // A consumer may need waking before this send can make room.
        self.notify();
        if self.sender.send(Some(event)).is_err() {
            return false;
        }
        self.notify();
        true
    }

    pub fn try_send(&self, event: T) -> bool {
        let queued = self.sender.try_send(Some(event)).is_ok();
        if queued {
            self.notify();
        }
        queued
    }

    /// Keep the most recent completed playback visual while the consumer is busy.
    pub(super) fn replace_preview(&self, event: T) -> bool {
        let old = self
            .latest
            .lock()
            .expect("preview mailbox poisoned")
            .replace(event);
        if old.is_some() {
            return true;
        }
        // If the ordered channel is full, draining it will also check the slot.
        let _ = self.sender.try_send(None);
        self.notify();
        false
    }

    fn notify(&self) {
        if let Some(wake) = &self.wake {
            wake();
        }
    }
}

pub struct EventReceiver<T> {
    receiver: mpsc::Receiver<Option<T>>,
    latest: Arc<Mutex<Option<T>>>,
}

impl<T> EventReceiver<T> {
    pub fn try_recv(&self) -> Result<T, mpsc::TryRecvError> {
        loop {
            match self.receiver.try_recv() {
                Ok(message) => {
                    if let Some(event) = message.or_else(|| self.take_preview()) {
                        return Ok(event);
                    }
                }
                Err(error) => return self.take_preview().ok_or(error),
            }
        }
    }

    pub fn recv(&self) -> Result<T, mpsc::RecvError> {
        if let Ok(event) = self.try_recv() {
            return Ok(event);
        }
        loop {
            if let Some(event) = self.receiver.recv()?.or_else(|| self.take_preview()) {
                return Ok(event);
            }
        }
    }

    #[cfg(test)]
    pub(super) fn recv_timeout(
        &self,
        timeout: std::time::Duration,
    ) -> Result<T, mpsc::RecvTimeoutError> {
        let started = std::time::Instant::now();
        if let Ok(event) = self.try_recv() {
            return Ok(event);
        }
        loop {
            let message = self
                .receiver
                .recv_timeout(timeout.saturating_sub(started.elapsed()))?;
            if let Some(event) = message.or_else(|| self.take_preview()) {
                return Ok(event);
            }
        }
    }

    fn take_preview(&self) -> Option<T> {
        self.latest.lock().expect("preview mailbox poisoned").take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playback_keeps_the_newest_frame_when_the_receiver_falls_behind() {
        let (send, receive) = EventSender::channel(2, None);
        assert!(send.try_send(1));
        assert!(send.try_send(2));
        assert!(!send.replace_preview(3));
        assert!(send.replace_preview(4));
        assert_eq!(receive.recv().unwrap(), 1);
        assert_eq!(receive.recv().unwrap(), 2);
        assert_eq!(receive.recv().unwrap(), 4);
        assert!(matches!(receive.try_recv(), Err(mpsc::TryRecvError::Empty)));

        assert!(!send.replace_preview(5));
        assert!(send.replace_preview(6));
        assert_eq!(receive.recv().unwrap(), 6);
        assert!(matches!(receive.try_recv(), Err(mpsc::TryRecvError::Empty)));
    }
}
