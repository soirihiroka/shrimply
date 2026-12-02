use super::*;
use block2::RcBlock;
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSModalResponseStop, NSProgressIndicator, NSTextField,
    NSView,
};
use objc2_foundation::{NSPoint, ns_string};
use shrimply_export_core::{
    job::{Event, Job, Outcome},
    video::progress,
};
use std::{path::PathBuf, sync::atomic::Ordering, time::Instant};

const ACCESSORY_WIDTH: f64 = 400.0;
const PROGRESS_HEIGHT: f64 = 20.0;
const LABEL_HEIGHT: f64 = 18.0;
const ROW_SPACING: f64 = 8.0;
const ROW_HEIGHT: f64 = LABEL_HEIGHT + PROGRESS_HEIGHT + ROW_SPACING;

pub(super) struct MediaExport {
    job: Job,
    alert: Retained<NSAlert>,
    progress: Vec<(Retained<NSTextField>, Retained<NSProgressIndicator>)>,
    pub destination: PathBuf,
    pub started: Instant,
}

impl CanvasView {
    pub(super) fn show_export_progress(
        &self,
        slot: &RefCell<Option<MediaExport>>,
        alert: Retained<NSAlert>,
        destination: PathBuf,
        job: Job,
        tracks: bool,
    ) {
        alert.addButtonWithTitle(ns_string!("Cancel"));
        let count = if tracks { 3 } else { 1 };
        let accessory = NSView::initWithFrame(
            NSView::alloc(self.mtm()),
            NSRect::new(
                NSPoint::ZERO,
                NSSize::new(ACCESSORY_WIDTH, ROW_HEIGHT * count as f64),
            ),
        );
        let progress = (0..count)
            .map(|index| {
                let y = (count - index - 1) as f64 * ROW_HEIGHT;
                let bar = NSProgressIndicator::initWithFrame(
                    NSProgressIndicator::alloc(self.mtm()),
                    NSRect::new(
                        NSPoint::new(0.0, y),
                        NSSize::new(ACCESSORY_WIDTH, PROGRESS_HEIGHT),
                    ),
                );
                bar.setIndeterminate(false);
                bar.setMinValue(0.0);
                bar.setMaxValue(1.0);
                let label = NSTextField::labelWithString(ns_string!(""), self.mtm());
                label.setFrame(NSRect::new(
                    NSPoint::new(0.0, y + PROGRESS_HEIGHT),
                    NSSize::new(ACCESSORY_WIDTH, LABEL_HEIGHT),
                ));
                accessory.addSubview(&label);
                accessory.addSubview(&bar);
                (label, bar)
            })
            .collect();
        alert.setAccessoryView(Some(&accessory));
        let cancelled = job.cancellation_flag();
        let completion = RcBlock::new(move |response| {
            if response == NSAlertFirstButtonReturn {
                cancelled.store(true, Ordering::Release);
            }
        });
        slot.replace(Some(MediaExport {
            job,
            alert: alert.clone(),
            progress,
            destination,
            started: Instant::now(),
        }));
        alert.beginSheetModalForWindow_completionHandler(
            &self.window().expect("canvas must be attached"),
            Some(&completion),
        );
    }
}

pub(super) fn poll_export(
    slot: &RefCell<Option<MediaExport>>,
) -> Result<Option<MediaExport>, String> {
    let outcome = {
        let mut active = slot.borrow_mut();
        let Some(task) = active.as_mut() else {
            return Ok(None);
        };
        task.job.poll().find_map(|event| match event {
            Event::Progress(event) => {
                let rows = progress::rows(event);
                if rows.len() == task.progress.len() {
                    task.alert.setInformativeText(ns_string!(""));
                    for ((label, bar), row) in task.progress.iter().zip(rows) {
                        label.setStringValue(&NSString::from_str(&row.text));
                        if let Some(fraction) = row.fraction {
                            bar.setDoubleValue(fraction);
                        }
                    }
                } else {
                    task.alert
                        .setInformativeText(&NSString::from_str(&rows[0].text));
                }
                None
            }
            Event::Finished(outcome) => Some(outcome),
            Event::Started | Event::Cancelling => None,
        })
    };
    let Some(outcome) = outcome else {
        return Ok(None);
    };
    let task = slot.borrow_mut().take().expect("export is active");
    if let Some(parent) = task.alert.window().sheetParent() {
        parent.endSheet_returnCode(&task.alert.window(), NSModalResponseStop);
    }
    match outcome {
        Outcome::Complete(()) => Ok(Some(task)),
        Outcome::Cancelled => Ok(None),
        Outcome::Failed(error) => Err(error),
    }
}
