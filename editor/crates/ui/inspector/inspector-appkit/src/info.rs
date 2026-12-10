use objc2::{AnyThread, ClassType, rc::Retained};
use objc2_app_kit::{
    NSFont, NSImage, NSImageScaling, NSImageView, NSLayoutConstraintOrientation,
    NSLayoutPriorityDefaultLow, NSTextField, NSView,
};
use objc2_foundation::{
    MainThreadMarker, NSArray, NSDate, NSDateFormatter, NSDateFormatterStyle, NSString,
};
use shrimply_components_appkit::{
    ReadOnlyField, Spinner, column_append_intrinsic, control_row, row_stack,
};
use shrimply_inspector_core::{ControlKind, InspectorControl, InspectorSection};
use std::borrow::Cow;

use crate::control;

unsafe extern "C" {
    fn shrimply_info_group(rows: *const NSArray<NSArray<NSString>>) -> *mut NSView;
}

pub(super) fn value(control: &InspectorControl) -> Cow<'_, str> {
    if control.value.is_empty() {
        Cow::Owned(control.components.join(", "))
    } else {
        Cow::Borrowed(&control.value)
    }
}

pub(super) fn group<'a>(
    rows: impl IntoIterator<Item = (&'a str, &'a str, bool)>,
) -> Retained<NSView> {
    let reveal = shrimply_i18n::text("Reveal in Finder");
    let rows = rows
        .into_iter()
        .map(|(label, value, file)| {
            let label = shrimply_i18n::text(label);
            let mut cells = vec![NSString::from_str(&label), NSString::from_str(value)];
            if file {
                cells.push(NSString::from_str(&reveal));
            }
            NSArray::from_retained_slice(&cells)
        })
        .collect::<Vec<_>>();
    let rows = NSArray::from_retained_slice(&rows);
    unsafe { Retained::from_raw(shrimply_info_group(&*rows)) }.expect("create grouped Info rows")
}

pub(super) fn append(
    column: &objc2_app_kit::NSStackView,
    section: &InspectorSection,
    context: &control::Context,
    mtm: MainThreadMarker,
) {
    let visible: Vec<_> = section
        .controls
        .iter()
        .filter(|control| control.visible)
        .collect();
    let detail = |control: &InspectorControl| {
        matches!(
            control.kind,
            ControlKind::ReadOnly | ControlKind::FileLocation
        )
    };
    for controls in visible.chunk_by(|a, b| detail(a) == detail(b)) {
        if detail(controls[0]) {
            let entries: Vec<_> = controls
                .iter()
                .map(|control| {
                    (
                        control.label.as_str(),
                        value(control),
                        control.kind == ControlKind::FileLocation,
                    )
                })
                .collect();
            let group = group(
                entries
                    .iter()
                    .map(|(label, value, file)| (*label, value.as_ref(), *file)),
            );
            column_append_intrinsic(column, &group);
        } else {
            for control in controls {
                column_append_intrinsic(column, &control::view(control, context, mtm));
            }
        }
    }
}

pub(super) fn format_date(seconds: i64) -> Option<String> {
    objc2::rc::autoreleasepool(|_| {
        Some(
            NSDateFormatter::localizedStringFromDate_dateStyle_timeStyle(
                &NSDate::dateWithTimeIntervalSince1970(seconds as f64),
                NSDateFormatterStyle::MediumStyle,
                NSDateFormatterStyle::ShortStyle,
            )
            .to_string(),
        )
    })
}

pub(super) fn view(control: &InspectorControl, mtm: MainThreadMarker) -> Retained<NSView> {
    match control.kind {
        ControlKind::InfoHeading => {
            let label = NSTextField::labelWithString(&NSString::from_str(&control.label), mtm);
            label.setFont(Some(
                &NSFont::boldSystemFontOfSize(NSFont::systemFontSize()),
            ));
            label.setUsesSingleLineMode(true);
            label.setLineBreakMode(objc2_app_kit::NSLineBreakMode::ByTruncatingTail);
            label.setToolTip(Some(&NSString::from_str(&control.label)));
            label.setContentCompressionResistancePriority_forOrientation(
                NSLayoutPriorityDefaultLow,
                NSLayoutConstraintOrientation::Horizontal,
            );
            label.as_super().as_super().into()
        }
        ControlKind::InfoLoading => {
            let row = row_stack(6.0, mtm);
            let spinner = Spinner::new(mtm);
            spinner.set_active(true);
            row.addArrangedSubview(spinner.view());
            row.addArrangedSubview(&NSTextField::labelWithString(
                &NSString::from_str(&control.value),
                mtm,
            ));
            row.addArrangedSubview(&NSView::new(mtm));
            control_row(&control.label, &row, mtm)
        }
        ControlKind::InfoArtwork => {
            let artwork = control
                .artwork
                .as_ref()
                .expect("artwork requires a thumbnail");
            let path = NSString::from_str(&artwork.path().to_string_lossy());
            let Some(image) = NSImage::initWithContentsOfFile(NSImage::alloc(), &path)
                .filter(|image| image.size().width > 0.0 && image.size().height > 0.0)
            else {
                return ReadOnlyField::new("Could not display the artwork thumbnail", false, mtm)
                    .view()
                    .as_super()
                    .into();
            };
            let view = NSImageView::new(mtm);
            view.setImage(Some(&image));
            view.setImageScaling(NSImageScaling::ScaleProportionallyDown);
            view.setToolTip(Some(&NSString::from_str(&control.label)));
            view.setContentCompressionResistancePriority_forOrientation(
                NSLayoutPriorityDefaultLow,
                NSLayoutConstraintOrientation::Horizontal,
            );
            view.heightAnchor()
                .constraintLessThanOrEqualToConstant(image.size().height)
                .setActive(true);
            view.setContentCompressionResistancePriority_forOrientation(
                NSLayoutPriorityDefaultLow,
                NSLayoutConstraintOrientation::Vertical,
            );
            let aspect = view.heightAnchor().constraintEqualToAnchor_multiplier(
                &view.widthAnchor(),
                image.size().height / image.size().width,
            );
            aspect.setPriority(objc2_app_kit::NSLayoutPriorityDefaultHigh);
            aspect.setActive(true);
            view.as_super().as_super().into()
        }
        _ => unreachable!("media-info renderer requires a media-info control"),
    }
}
