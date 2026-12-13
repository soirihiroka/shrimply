//! One pending configuration and sticky native events, independent of worker progress.
use super::Configuration;
use std::{
    sync::{Condvar, Mutex},
    time::Duration,
};

pub(super) const SOURCE: u8 = 1 << 0;
pub(super) const REFRESH: u8 = 1 << 1;
pub(super) const FONTS: u8 = 1 << 2;
pub(super) const STOP: u8 = 1 << 3;

#[derive(Default)]
pub(super) struct Batch {
    pub flags: u8,
    pub error: Option<String>,
    pub configuration: Option<(u64, Configuration)>,
}
impl Batch {
    pub fn has(&self, flag: u8) -> bool {
        self.flags & flag != 0
    }
    fn is_empty(&self) -> bool {
        self.flags == 0 && self.error.is_none()
    }
    pub fn merge(&mut self, next: Self) {
        self.flags |= next.flags;
        if next.error.is_some() {
            self.error = next.error;
        }
        if next.configuration.is_some() {
            self.configuration = next.configuration;
        }
    }
}
pub(super) struct State {
    pub configuration: Configuration,
    pub serial: u64,
    changes: Batch,
}
pub(super) struct Pending {
    pub state: Mutex<State>,
    pub wake: Condvar,
}
impl Pending {
    pub fn new(configuration: Configuration) -> Self {
        Self {
            state: Mutex::new(State {
                configuration,
                serial: 0,
                changes: Batch {
                    flags: SOURCE,
                    ..Default::default()
                },
            }),
            wake: Condvar::new(),
        }
    }
    fn update(&self, f: impl FnOnce(&mut Batch)) {
        f(&mut self
            .state
            .lock()
            .expect("Ebi pending state poisoned")
            .changes);
        self.wake.notify_one();
    }
    pub fn mark(&self, flags: u8) {
        self.update(|b| b.flags |= flags);
    }
    pub fn fail(&self, error: String) {
        self.update(|b| b.error = Some(error));
    }
    pub fn take(&self, serial: u64, timeout: Option<Duration>) -> Option<Batch> {
        let state = self.state.lock().expect("Ebi pending state poisoned");
        let idle = |s: &mut State| s.changes.is_empty() && s.serial <= serial;
        let mut state = match timeout {
            Some(t) => {
                self.wake
                    .wait_timeout_while(state, t, idle)
                    .expect("Ebi pending state poisoned")
                    .0
            }
            None => self
                .wake
                .wait_while(state, idle)
                .expect("Ebi pending state poisoned"),
        };
        if state.changes.is_empty() && state.serial <= serial {
            return None;
        }
        let mut batch = std::mem::take(&mut state.changes);
        if state.serial > serial {
            batch.configuration = Some((state.serial, state.configuration.clone()));
        }
        Some(batch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn source_and_failure_flags_survive_coalesced_configuration_bursts() {
        let pending = Pending::new(Configuration::default());
        pending.take(0, Some(Duration::ZERO)).unwrap();
        for serial in 1..=10_000 {
            let mut state = pending.state.lock().unwrap();
            state.serial = serial;
            state.configuration.available_duration = Some(serial.into());
            drop(state);
            pending.mark(SOURCE);
        }
        pending.mark(FONTS);
        pending.mark(REFRESH);
        pending.fail("watch failed".into());
        let batch = pending.take(0, Some(Duration::ZERO)).unwrap();
        assert!(batch.has(SOURCE) && batch.has(FONTS) && batch.has(REFRESH));
        assert_eq!(batch.error.as_deref(), Some("watch failed"));
        let (serial, configuration) = batch.configuration.unwrap();
        assert_eq!(serial, 10_000);
        assert_eq!(configuration.available_duration, Some(10_000.into()));
        assert!(pending.take(serial, Some(Duration::ZERO)).is_none());
        // A notification during preparation belongs to the next batch, even
        // when there is no subsequent configuration or filesystem event.
        pending.mark(SOURCE);
        let next = pending.take(serial, Some(Duration::ZERO)).unwrap();
        assert!(next.has(SOURCE));
        assert!(next.configuration.is_none());
    }

    #[test]
    fn configuration_batches_share_large_input_snapshots() {
        let inputs = std::sync::Arc::new(std::collections::BTreeMap::from([(
            "data".into(),
            serde_json::json!((0..32_768).collect::<Vec<_>>()),
        )]));
        let pending = Pending::new(Configuration {
            inputs: inputs.clone(),
            ..Default::default()
        });
        for serial in 1..=128 {
            let mut state = pending.state.lock().unwrap();
            state.serial = serial;
            state.configuration.available_duration = Some(serial.into());
            drop(state);
            let batch = pending.take(serial - 1, Some(Duration::ZERO)).unwrap();
            assert!(std::sync::Arc::ptr_eq(
                &inputs,
                &batch.configuration.unwrap().1.inputs
            ));
        }
        assert_eq!(std::sync::Arc::strong_count(&inputs), 2);
    }

    #[test]
    #[ignore = "release coalesced runtime notification benchmark"]
    fn pending_event_benchmark() {
        const EVENTS: u64 = 100_000;
        let pending = Pending::new(Configuration::default());
        let started = Instant::now();
        for serial in 1..=EVENTS {
            let mut state = pending.state.lock().unwrap();
            state.serial = serial;
            state.configuration.available_duration = Some(serial.into());
            drop(state);
            pending.mark(SOURCE);
        }
        let batch = pending.take(0, Some(Duration::ZERO)).unwrap();
        assert!(batch.has(SOURCE));
        assert_eq!(batch.configuration.unwrap().0, EVENTS);
        println!(
            "{EVENTS} sticky source/configuration updates coalesced into one batch in {}us",
            started.elapsed().as_micros()
        );
    }
}
