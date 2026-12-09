use std::rc::Rc;

use block2::RcBlock;
use objc2::{
    AnyThread, ClassType,
    rc::{Retained, Weak},
};
use objc2_app_kit::{NSImage, NSImageScaling, NSImageView, NSTextField, NSView, NSWindow};
use objc2_foundation::{MainThreadMarker, NSEdgeInsets, NSSize, NSString};
use shrimply_components_appkit::{
    ActionButton, ScrollingColumn, Spinner, ViewHost, column_append, column_append_intrinsic,
    column_stack, inset, row_stack,
};
use shrimply_i18n::text;
use shrimply_inspector_core::{InspectorTarget, preview::Preview};

use crate::State;

pub type SettingsWindow = fn(&str, NSSize, NSSize, MainThreadMarker) -> Retained<NSWindow>;

pub(super) struct InfoSheet {
    window: Retained<NSWindow>,
    pub content: ViewHost,
    pub target: InspectorTarget,
}

impl InfoSheet {
    pub(super) fn set_content(&self, scroll: &ScrollingColumn) {
        let position = self
            .content
            .view()
            .subviews()
            .firstObject()
            .and_then(|view| view.downcast::<objc2_app_kit::NSScrollView>().ok())
            .map(|view| view.contentView().bounds().origin.y);
        self.content.set_content(scroll.view().as_super().into());
        if let Some(position) = position {
            self.content.view().layoutSubtreeIfNeeded();
            scroll.set_position(position);
        }
    }

    pub(super) fn close(&self) {
        if let Some(parent) = self.window.sheetParent() {
            parent.endSheet(&self.window);
        }
    }
}

pub(super) fn present(state: &Rc<State>, scroll: &ScrollingColumn, mtm: MainThreadMarker) {
    let Some(parent) = state.host.view().window() else {
        return;
    };
    if parent.attachedSheet().is_some() {
        return;
    }
    let title = text("Info");
    let window = state
        .settings_window
        .expect("inspector settings window factory")(
        &title,
        NSSize::new(540.0, 550.0),
        NSSize::new(320.0, 240.0),
        mtm,
    );
    let header = row_stack(8.0, mtm);
    header.addArrangedSubview(&NSTextField::labelWithString(
        &NSString::from_str(&title),
        mtm,
    ));
    header.addArrangedSubview(&NSView::new(mtm));
    let weak = Weak::new(&*window);
    let done = ActionButton::new(
        &text("Done"),
        move || {
            if let Some(window) = weak.load()
                && let Some(parent) = window.sheetParent()
                && window.makeFirstResponder(None)
            {
                parent.endSheet(&window);
            }
        },
        mtm,
    );
    done.view().setKeyEquivalent(&NSString::from_str("\u{1b}"));
    header.addArrangedSubview(done.view());
    let column = column_stack(8.0, mtm);
    let content = ViewHost::new(mtm);
    column_append_intrinsic(&column, &header);
    column_append(&column, content.view());
    window.setContentView(Some(&inset(
        &column,
        NSEdgeInsets {
            top: 16.0,
            left: 16.0,
            bottom: 12.0,
            right: 16.0,
        },
        mtm,
    )));
    let sheet = InfoSheet {
        window: window.clone(),
        content,
        target: state.controller.target(),
    };
    sheet.set_content(scroll);
    state.info_sheet.replace(Some(sheet));
    let state = Rc::downgrade(state);
    let completed = RcBlock::new(move |_| {
        if let Some(state) = state.upgrade() {
            state.info_sheet.take();
        }
    });
    parent.beginSheet_completionHandler(&window, Some(&completed));
}

pub(super) fn view(
    model: &Preview,
    open: impl Fn() + 'static,
    mtm: MainThreadMarker,
) -> Retained<NSView> {
    let root = NSView::new(mtm);
    root.heightAnchor()
        .constraintEqualToConstant(180.0)
        .setActive(true);
    let content: Retained<NSView> = match model {
        Preview::Image(image) | Preview::Waveform { image, .. } => {
            let path = NSString::from_str(&image.path().to_string_lossy());
            let picture = NSImageView::new(mtm);
            picture.setImage(NSImage::initWithContentsOfFile(NSImage::alloc(), &path).as_deref());
            picture.setImageScaling(NSImageScaling::ScaleProportionallyUpOrDown);
            picture.as_super().as_super().into()
        }
        Preview::Loading => {
            let spinner = Spinner::new(mtm);
            spinner.set_active(true);
            spinner.view().as_super().into()
        }
        Preview::Empty => NSTextField::wrappingLabelWithString(
            &NSString::from_str(&text("No preview available")),
            mtm,
        )
        .as_super()
        .as_super()
        .into(),
        Preview::Text(value) | Preview::Failed(value) => {
            NSTextField::wrappingLabelWithString(&NSString::from_str(value), mtm)
                .as_super()
                .as_super()
                .into()
        }
    };
    content.setTranslatesAutoresizingMaskIntoConstraints(false);
    root.addSubview(&content);
    let button = ActionButton::symbol("info-outline-symbolic", &text("Info"), open, mtm);
    button
        .view()
        .setTranslatesAutoresizingMaskIntoConstraints(false);
    root.addSubview(button.view());
    for constraint in [
        content
            .centerXAnchor()
            .constraintEqualToAnchor(&root.centerXAnchor()),
        content
            .centerYAnchor()
            .constraintEqualToAnchor(&root.centerYAnchor()),
        content
            .widthAnchor()
            .constraintLessThanOrEqualToAnchor_constant(&root.widthAnchor(), -24.0),
        content
            .heightAnchor()
            .constraintLessThanOrEqualToAnchor_constant(&root.heightAnchor(), -12.0),
        button
            .view()
            .topAnchor()
            .constraintEqualToAnchor(&root.topAnchor()),
        button
            .view()
            .trailingAnchor()
            .constraintEqualToAnchor_constant(&root.trailingAnchor(), -8.0),
    ] {
        constraint.setActive(true);
    }
    root
}
