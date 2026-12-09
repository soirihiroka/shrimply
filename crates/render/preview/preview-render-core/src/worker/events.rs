use std::sync::{Arc, Mutex, mpsc};

pub type Wake = Arc<dyn Fn() + Send + Sync>;

enum Message<T> {
    Ordered(T),
    PreviewReady,
}

impl<T> Message<T> {
    fn ordered(self) -> T {
        let Self::Ordered(event) = self else {
            unreachable!("an ordered send cannot return a preview notification");
        };
        event
    }
}

pub struct EventSender<T> {
    sender: mpsc::SyncSender<Message<T>>,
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

    pub fn send(&self, event: T) -> Result<(), mpsc::SendError<T>> {
        // A consumer may need waking before this send can make room.
        self.notify();
        self.sender
            .send(Message::Ordered(event))
            .map_err(|error| mpsc::SendError(error.0.ordered()))?;
        self.notify();
        Ok(())
    }

    pub fn try_send(&self, event: T) -> Result<(), mpsc::TrySendError<T>> {
        self.sender
            .try_send(Message::Ordered(event))
            .map_err(|error| match error {
                mpsc::TrySendError::Full(message) => mpsc::TrySendError::Full(message.ordered()),
                mpsc::TrySendError::Disconnected(message) => {
                    mpsc::TrySendError::Disconnected(message.ordered())
                }
            })?;
        self.notify();
        Ok(())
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
        let _ = self.sender.try_send(Message::PreviewReady);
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
    receiver: mpsc::Receiver<Message<T>>,
    latest: Arc<Mutex<Option<T>>>,
}

impl<T> EventReceiver<T> {
    pub fn try_recv(&self) -> Result<T, mpsc::TryRecvError> {
        loop {
            match self.receiver.try_recv() {
                Ok(message) => {
                    if let Some(event) = self.unpack(message) {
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
            if let Some(event) = self.unpack(self.receiver.recv()?) {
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
            if let Some(event) = self.unpack(message) {
                return Ok(event);
            }
        }
    }

    fn unpack(&self, message: Message<T>) -> Option<T> {
        match message {
            Message::Ordered(event) => Some(event),
            Message::PreviewReady => self.take_preview(),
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
        send.try_send(1).unwrap();
        send.try_send(2).unwrap();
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
