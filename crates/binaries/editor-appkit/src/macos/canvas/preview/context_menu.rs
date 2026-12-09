use super::*;
use objc2::sel;
use objc2_app_kit::{NSControlStateValueOff, NSControlStateValueOn, NSMenu, NSMenuItem};
use objc2_foundation::{NSNumber, NSString, ns_string};
use shrimply_preview_render_core::playback::toolbar::{self, ContextRequest};

impl CanvasView {
    pub(in crate::macos::canvas) fn copy_preview_text(&self) -> bool {
        let content = self.ivars().content.borrow();
        let Content::Preview(state) = &*content else {
            return false;
        };
        let Some(text) = state
            .surface
            .recognized_text(self.preview_clock())
            .and_then(|selection| selection.text())
        else {
            return false;
        };
        let clipboard = objc2_app_kit::NSPasteboard::generalPasteboard();
        clipboard.clearContents();
        unsafe {
            clipboard.setString_forType(
                &NSString::from_str(&text),
                objc2_app_kit::NSPasteboardTypeString,
            )
        }
    }

    fn create_preview_text_selection(&self) -> Result<(), String> {
        let (media, items) = {
            let content = self.ivars().content.borrow();
            let Content::Preview(state) = &*content else {
                return Err("Preview is unavailable".into());
            };
            (
                state.media.clone(),
                state.media.insert_text_highlights(&state.surface)?,
            )
        };
        media.select_text_highlights(&self.ivars().session.selection_state, items);
        Ok(())
    }

    pub(in crate::macos::canvas) fn open_preview_context_menu(&self, event: &NSEvent) {
        let preferences =
            shrimply_editor_state::preferences::snapshot(&self.ivars().session.preferences);
        let text = {
            let mut content = self.ivars().content.borrow_mut();
            if let Content::Preview(state) = &mut *content {
                let configuration = self.preview_configuration(state, &preferences);
                let layout = state
                    .surface
                    .layout(&self.ivars().session.project.borrow(), configuration);
                state
                    .surface
                    .select_text_context(self.preview_clock(), layout, self.point(event))
            } else {
                false
            }
        };
        if text {
            self.ivars().surface_dirty.set(true);
        }
        let enabled = matches!(
            &*self.ivars().content.borrow(),
            Content::Preview(state)
                if state.presenter.has_frame()
                    && (!state.presenter.scaled_preview()
                        || state.surface.presented_position(self.preview_clock().revision).is_some())
        );
        self.ivars().menu_choice.set(None);
        let menu = NSMenu::initWithTitle(NSMenu::alloc(self.mtm()), ns_string!("Preview"));
        menu.setAutoenablesItems(false);
        // The existing menu callback only records a tag; image work starts after tracking ends.
        let preferences = &self.ivars().session.preferences;
        let actions = toolbar::context_menu(preferences, true);
        let entries = if text {
            [toolbar::COPY_TEXT_LABEL, toolbar::CREATE_SELECTION_LABEL]
                .map(|label| (shrimply_i18n::text(label).into_owned(), None))
                .to_vec()
        } else {
            actions
                .iter()
                .map(|entry| (entry.label.clone(), entry.checked))
                .collect()
        };
        for (index, (label, checked)) in entries.into_iter().enumerate() {
            let item = unsafe {
                NSMenuItem::initWithTitle_action_keyEquivalent(
                    NSMenuItem::alloc(self.mtm()),
                    &NSString::from_str(&label),
                    Some(sel!(chooseCanvasContext:)),
                    ns_string!(""),
                )
            };
            item.setTag(index.try_into().expect("preview menu index fits NSInteger"));
            item.setEnabled(text || checked.is_some() || enabled);
            if let Some(checked) = checked {
                unsafe {
                    item.setRepresentedObject(Some(&NSNumber::new_bool(checked)));
                }
                item.setState(if checked {
                    NSControlStateValueOn
                } else {
                    NSControlStateValueOff
                });
            }
            unsafe {
                item.setTarget(Some(self));
            }
            menu.addItem(&item);
        }
        crate::macos::menu_sheet::present(self, &menu, self.point(event), false);
        let choice = self.ivars().menu_choice.take();
        let result = if text {
            match choice {
                Some(0) => {
                    self.copy_preview_text();
                    Ok(())
                }
                Some(1) => self.create_preview_text_selection(),
                _ => Ok(()),
            }
        } else {
            match choice.and_then(|index| actions[index].action.activate(preferences)) {
                Some(ContextRequest::CopyImage) => self.capture_preview_image(false),
                Some(ContextRequest::SaveImage) => self.capture_preview_image(true),
                None => Ok(()),
            }
        };
        if let Err(error) = result {
            self.show_error(&error);
        }
    }
}
