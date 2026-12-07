use objc2::{
    DefinedClass, MainThreadOnly,
    rc::{Retained, Weak},
    runtime::ProtocolObject,
    sel,
};
use objc2_app_kit::{NSButton, NSStackView, NSTextAlignment, NSTextField};
use objc2_foundation::{NSRect, NSSize, NSString, ns_string};
use shrimply_components_appkit::{
    ActionButton, Spinner, column_append, column_append_intrinsic, column_stack, row_stack,
};

use super::{Editor, chrome};

pub struct Title {
    pub view: Retained<NSStackView>,
    label: Retained<NSButton>,
    field: Retained<NSTextField>,
    saving: Spinner,
    error: Retained<NSButton>,
}

impl Title {
    pub fn new(editor: &Editor) -> Self {
        let mtm = editor.mtm();
        let label = unsafe {
            NSButton::buttonWithTitle_target_action(
                ns_string!("Shrimply"),
                Some(editor),
                Some(sel!(editProjectTitle:)),
                mtm,
            )
        };
        label.setBordered(false);
        let field = NSTextField::initWithFrame(NSTextField::alloc(mtm), NSRect::ZERO);
        field.setAlignment(NSTextAlignment::Center);
        field.setHidden(true);
        unsafe { field.setDelegate(Some(ProtocolObject::from_ref(editor))) };
        let settings = super::layout::button("slider.horizontal.3", "Project Settings", mtm);
        settings.setBordered(false);
        settings.setEnabled(true);
        unsafe {
            settings.setTarget(Some(editor));
            settings.setAction(Some(sel!(projectSettings:)));
        }
        let view = row_stack(4.0, mtm);
        let controls: [&objc2_app_kit::NSView; 2] = [&label, &field];
        for control in controls {
            control
                .widthAnchor()
                .constraintEqualToConstant(180.0)
                .setActive(true);
            view.addArrangedSubview(control);
        }
        let leading = objc2_app_kit::NSView::new(mtm);
        let saving = Spinner::new(mtm);
        saving
            .view()
            .setTranslatesAutoresizingMaskIntoConstraints(false);
        leading.addSubview(saving.view());
        saving
            .view()
            .centerXAnchor()
            .constraintEqualToAnchor(&leading.centerXAnchor())
            .setActive(true);
        saving
            .view()
            .centerYAnchor()
            .constraintEqualToAnchor(&leading.centerYAnchor())
            .setActive(true);
        let error = super::layout::button("exclamationmark.circle", "Save failed", mtm);
        error.setBordered(false);
        error.setEnabled(true);
        unsafe {
            error.setTarget(Some(editor));
            error.setAction(Some(sel!(projectSaveError:)));
        }
        error.setTranslatesAutoresizingMaskIntoConstraints(false);
        leading.addSubview(&error);
        error
            .centerXAnchor()
            .constraintEqualToAnchor(&leading.centerXAnchor())
            .setActive(true);
        error
            .centerYAnchor()
            .constraintEqualToAnchor(&leading.centerYAnchor())
            .setActive(true);
        view.insertArrangedSubview_atIndex(&leading, 0);
        view.addArrangedSubview(&settings);
        leading
            .widthAnchor()
            .constraintEqualToAnchor(&settings.widthAnchor())
            .setActive(true);
        let this = Self {
            view,
            label,
            field,
            saving,
            error,
        };
        if let Some(session) = editor.ivars().session.get() {
            this.update(&session.title());
        }
        this
    }

    pub fn update(&self, title: &shrimply_cross_ui_core::editor::EditorTitle) {
        self.label.setTitle(&NSString::from_str(&title.name));
        self.saving.set_active(title.saving);
        self.error.setHidden(title.save_error.is_none());
    }

    pub fn begin(&self, name: &str) {
        self.field.setStringValue(&NSString::from_str(name));
        self.label.setHidden(true);
        self.field.setHidden(false);
        unsafe { self.field.selectText(None) };
    }

    fn finish(&self) -> Option<String> {
        if self.field.isHidden() {
            return None;
        }
        let value = self.field.stringValue().to_string();
        self.field.setHidden(true);
        self.label.setHidden(false);
        Some(value)
    }
}

impl Editor {
    pub(super) fn finish_project_title(&self, commit: bool) {
        let Some(value) = self.ivars().project_title.get().and_then(Title::finish) else {
            return;
        };
        if commit
            && let Err(error) = self
                .ivars()
                .session
                .get()
                .expect("project loaded")
                .rename_project(&value)
        {
            self.show_error(&error);
        }
    }

    pub(super) fn show_project_settings(&self) {
        let ivars = self.ivars();
        if ivars.project_settings.borrow().is_some() {
            return;
        }
        let mtm = self.mtm();
        let session = ivars.session.get().expect("project loaded");
        let parent = ivars.window.get().expect("window installed");
        let inspector = shrimply_inspector_appkit::Inspector::new(
            session.project.clone(),
            session.player_state.clone(),
            session.selection_state.clone(),
            session.property_clipboard.clone(),
            None,
            session.preferences.clone(),
            mtm,
        );
        let sheet = chrome::window(
            chrome::WindowRole::Sheet,
            "Project Settings",
            NSSize::new(480.0, 560.0),
            NSSize::new(360.0, 360.0),
            mtm,
        );
        let content = column_stack(8.0, mtm);
        column_append(&content, inspector.view());
        let done = ActionButton::new(
            "Done",
            {
                let parent = Weak::new(&**parent);
                let sheet = Weak::new(&*sheet);
                move || {
                    if let (Some(parent), Some(sheet)) = (parent.load(), sheet.load()) {
                        parent.endSheet(&sheet);
                    }
                }
            },
            mtm,
        );
        done.view().setKeyEquivalent(ns_string!("\x1b"));
        column_append_intrinsic(&content, done.view());
        sheet.setContentView(Some(&content));
        *ivars.project_settings.borrow_mut() = Some((sheet.clone(), inspector));
        let editor = Weak::new(self);
        let completed = block2::RcBlock::new(move |_| {
            if let Some(editor) = editor.load() {
                editor.ivars().project_settings.borrow_mut().take();
            }
        });
        parent.beginSheet_completionHandler(&sheet, Some(&completed));
    }
}
