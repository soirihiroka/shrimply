use objc2::DefinedClass;
use shrimply_video_recording::{VideoRecording, VideoRecordingEvent as Event};
use std::sync::mpsc;

use super::{CanvasView, Content};

impl CanvasView {
    pub(super) fn update_video_recording(&self) -> Result<(), String> {
        let mut failure = None;
        loop {
            let event = match self.ivars().video_recording.borrow().as_ref() {
                Some(recording) => match recording.try_event() {
                    Ok(event) => Some(event),
                    Err(mpsc::TryRecvError::Empty) => None,
                    Err(mpsc::TryRecvError::Disconnected) => Some(Event::Finished(Err(
                        "Video capture stopped without a final event".into(),
                    ))),
                },
                None => None,
            };
            let Some(event) = event else {
                break;
            };
            let terminal = matches!(event, Event::Cancelled | Event::Finished(_));
            let result = {
                let mut content = self.ivars().content.borrow_mut();
                match &mut *content {
                    Content::Timeline(scene) => scene.handle_video_recording_event(event),
                    Content::Preview(_) | Content::Meter(_) => Ok(()),
                }
            };
            if terminal {
                self.ivars().video_recording.borrow_mut().take();
            }
            if let Err(error) = result {
                failure.get_or_insert(error);
            }
            if terminal {
                break;
            }
        }

        loop {
            let command = {
                let mut content = self.ivars().content.borrow_mut();
                match &mut *content {
                    Content::Timeline(scene) => scene.take_video_recording_command(),
                    Content::Preview(_) | Content::Meter(_) => None,
                }
            };
            let Some(command) = command else {
                break;
            };
            match command {
                shrimply_timeline_skia::recording::VideoRecordingCommand::Start { fps, source } => {
                    if self.ivars().video_recording.borrow().is_some() {
                        failure.get_or_insert_with(|| "A video recording is already active".into());
                        continue;
                    }
                    let started = VideoRecording::start(fps, source.as_deref());
                    match started {
                        Ok(recording) => {
                            self.ivars().video_recording.replace(Some(recording));
                        }
                        Err(error) => {
                            let result = {
                                let mut content = self.ivars().content.borrow_mut();
                                match &mut *content {
                                    Content::Timeline(scene) => scene
                                        .handle_video_recording_event(Event::Finished(Err(error))),
                                    Content::Preview(_) | Content::Meter(_) => Ok(()),
                                }
                            };
                            if let Err(error) = result {
                                failure.get_or_insert(error);
                            }
                        }
                    }
                }
                shrimply_timeline_skia::recording::VideoRecordingCommand::Stop => {
                    if let Some(recording) = self.ivars().video_recording.borrow().as_ref() {
                        recording.stop();
                    }
                }
            }
        }
        failure.map_or(Ok(()), Err)
    }
}
