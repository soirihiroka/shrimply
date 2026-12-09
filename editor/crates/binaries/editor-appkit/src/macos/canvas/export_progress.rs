use super::*;
use block2::RcBlock;
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSModalResponseStop, NSProgressIndicator,
    NSProgressIndicatorStyle, NSTextField,
};
use objc2_foundation::ns_string;
use shrimply_components_appkit::{column_append, column_stack};
use shrimply_export_core::{
    job::{Job, Outcome, Update},
    media::Completion,
};
use std::sync::atomic::Ordering;

pub(super) struct MediaExport {
    job: Job<Completion>,
    alert: Retained<NSAlert>,
    progress: Vec<(Retained<NSTextField>, Retained<NSProgressIndicator>)>,
}

impl CanvasView {
    pub(super) fn show_export_progress(
        &self,
        slot: &RefCell<Option<MediaExport>>,
        alert: Retained<NSAlert>,
        job: Job<Completion>,
    ) {
        alert.addButtonWithTitle(ns_string!("Cancel"));
        let cancelled = job.cancellation_flag();
        let completion = RcBlock::new(move |response| {
            if response == NSAlertFirstButtonReturn {
                cancelled.store(true, Ordering::Release);
            }
        });
        slot.replace(Some(MediaExport {
            job,
            alert: alert.clone(),
            progress: Vec::new(),
        }));
        alert.beginSheetModalForWindow_completionHandler(
            &self.window().expect("canvas must be attached"),
            Some(&completion),
        );
    }
}

pub(super) fn poll_export(
    slot: &RefCell<Option<MediaExport>>,
) -> Result<Option<Completion>, String> {
    let outcome = {
        let mut active = slot.borrow_mut();
        let Some(task) = active.as_mut() else {
            return Ok(None);
        };
        match task.job.poll() {
            Some(Update::Finished(outcome)) => outcome,
            Some(Update::Progress { rows, .. }) => {
                let stack = if task.progress.len() != rows.len() {
                    let mtm = task.alert.mtm();
                    let stack = column_stack(6.0, mtm);
                    stack
                        .widthAnchor()
                        .constraintEqualToConstant(400.0)
                        .setActive(true);
                    task.progress = rows
                        .iter()
                        .map(|_| {
                            let label = NSTextField::labelWithString(ns_string!(""), mtm);
                            let bar = NSProgressIndicator::new(mtm);
                            bar.setStyle(NSProgressIndicatorStyle::Bar);
                            bar.setIndeterminate(false);
                            bar.setMaxValue(1.0);
                            column_append(&stack, &label);
                            column_append(&stack, &bar);
                            (label, bar)
                        })
                        .collect();
                    Some(stack)
                } else {
                    None
                };
                for ((label, bar), row) in task.progress.iter().zip(rows) {
                    label.setStringValue(&NSString::from_str(&row.text));
                    let indeterminate = row.fraction.is_none();
                    if bar.isIndeterminate() != indeterminate {
                        bar.setIndeterminate(indeterminate);
                        unsafe {
                            if indeterminate {
                                bar.startAnimation(None);
                            } else {
                                bar.stopAnimation(None);
                            }
                        }
                    }
                    if let Some(fraction) = row.fraction {
                        bar.setDoubleValue(fraction);
                    }
                }
                if let Some(stack) = stack {
                    stack.setFrameSize(stack.fittingSize());
                    task.alert.setAccessoryView(Some(&stack));
                    task.alert.layout();
                }
                return Ok(None);
            }
            None => return Ok(None),
        }
    };
    let task = slot.borrow_mut().take().expect("export is active");
    if let Some(parent) = task.alert.window().sheetParent() {
        parent.endSheet_returnCode(&task.alert.window(), NSModalResponseStop);
    }
    match outcome {
        Outcome::Complete(completion) => Ok(Some(completion)),
        Outcome::Cancelled => Ok(None),
        Outcome::Failed(error) => Err(error),
    }
}
