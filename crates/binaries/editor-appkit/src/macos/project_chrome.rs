use objc2::{
    DefinedClass, MainThreadOnly,
    rc::{Retained, Weak},
    runtime::ProtocolObject,
    sel,
};
use objc2_app_kit::{
    NSButton, NSLayoutConstraintOrientation, NSLayoutPriorityDefaultHigh,
    NSLayoutPriorityDefaultLow, NSLineBreakMode, NSStackView, NSTextAlignment, NSTextField, NSView,
};
use objc2_foundation::{NSRect, NSString, ns_string};
use shrimply_components_appkit::{Spinner, row_stack};

use super::{Editor, settings::SettingsWindow};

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
        label.setAlignment(NSTextAlignment::Center);
        label.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        label.setContentCompressionResistancePriority_forOrientation(
            NSLayoutPriorityDefaultHigh,
            NSLayoutConstraintOrientation::Horizontal,
        );
        let field = NSTextField::initWithFrame(NSTextField::alloc(mtm), NSRect::ZERO);
        field.setAlignment(NSTextAlignment::Center);
        field.setUsesSingleLineMode(true);
        field.setContentCompressionResistancePriority_forOrientation(
            NSLayoutPriorityDefaultLow,
            NSLayoutConstraintOrientation::Horizontal,
        );
        field.setHidden(true);
        unsafe { field.setDelegate(Some(ProtocolObject::from_ref(editor))) };
        let settings = super::layout::button(
            "slider.horizontal.3",
            &shrimply_i18n::text("Project Settings"),
            mtm,
        );
        settings.setBordered(false);
        settings.setEnabled(true);
        unsafe {
            settings.setTarget(Some(editor));
            settings.setAction(Some(sel!(projectSettings:)));
        }
        let view = row_stack(4.0, mtm);
        let name = NSView::new(mtm);
        let controls: [&NSView; 2] = [&label, &field];
        for control in controls {
            control.setTranslatesAutoresizingMaskIntoConstraints(false);
            name.addSubview(control);
            control
                .widthAnchor()
                .constraintEqualToAnchor(&name.widthAnchor())
                .setActive(true);
            control
                .centerXAnchor()
                .constraintEqualToAnchor(&name.centerXAnchor())
                .setActive(true);
            control
                .centerYAnchor()
                .constraintEqualToAnchor(&name.centerYAnchor())
                .setActive(true);
        }
        view.addArrangedSubview(&name);
        let leading = NSView::new(mtm);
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
        name.heightAnchor()
            .constraintEqualToAnchor(&settings.heightAnchor())
            .setActive(true);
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
        let name = NSString::from_str(&title.name);
        self.label.setTitle(&name);
        self.label.setToolTip(Some(&name));
        self.label.invalidateIntrinsicContentSize();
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
        if parent.attachedSheet().is_some() {
            return;
        }
        let inspector = shrimply_inspector_appkit::Inspector::new(
            session.project.clone(),
            session.player_state.clone(),
            session.selection_state.clone(),
            session.property_clipboard.clone(),
            shrimply_inspector_appkit::InspectorScope::Project,
            session.preferences.clone(),
            mtm,
        );
        let sheet = SettingsWindow::new_project(mtm, session.preferences.clone(), inspector);
        ivars.project_settings.replace(Some(sheet.clone()));
        let editor = Weak::new(self);
        sheet.present_from_launcher(parent, move || {
            if let Some(editor) = editor.load() {
                editor.ivars().project_settings.borrow_mut().take();
            }
        });
    }
}
