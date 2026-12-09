//! Android capture runs in the app that owns Camera2 and MediaProjection consent.
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    sync::mpsc::TryRecvError,
};

use shrimply_project_types::LiveTelemetryMap;
use shrimply_video_recording::{LiveSessionEvent, LiveVideoConfig};
use uuid::Uuid;

pub struct AndroidCapture {
    pub id: Uuid,
    pub camera_id: Option<String>,
    pub config: LiveVideoConfig,
    pub preview_only: bool,
    pub features: RefCell<LiveTelemetryMap>,
    pub stopping: Cell<bool>,
    events: RefCell<VecDeque<LiveSessionEvent>>,
}

impl AndroidCapture {
    pub(super) fn new(
        camera_id: Option<String>,
        config: LiveVideoConfig,
        features: LiveTelemetryMap,
        preview_only: bool,
    ) -> Self {
        Self {
            id: Uuid::new_v4(),
            camera_id,
            config,
            preview_only,
            features: RefCell::new(features),
            stopping: Cell::new(false),
            events: RefCell::default(),
        }
    }

    pub(super) fn apply_features(&self, value: LiveTelemetryMap) {
        self.features.replace(value);
    }

    pub(super) fn try_event(&self) -> Result<LiveSessionEvent, TryRecvError> {
        self.events
            .borrow_mut()
            .pop_front()
            .ok_or(TryRecvError::Empty)
    }

    pub(super) fn stop_recording(&self) {
        self.stopping.set(true);
    }

    pub(crate) fn deliver(&self, event: LiveSessionEvent) {
        self.events.borrow_mut().push_back(event);
    }
}
