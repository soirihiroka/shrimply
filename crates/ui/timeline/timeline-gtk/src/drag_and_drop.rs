use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, gio, glib};
use shrimply_components_gtk::drag_drop::ProjectFileDrag;
use shrimply_timeline_nori::external_content::PROJECT_FILE_DRAG_MIME;

use super::TimelineRuntime;
use super::external_content::{self, Origin, Placement};

pub(super) fn setup(area: &gtk::GLArea, runtime: Rc<RefCell<TimelineRuntime>>) {
    ProjectFileDrag::register_deserializer(PROJECT_FILE_DRAG_MIME);
    let target = gtk::DropTarget::new(glib::Type::INVALID, gdk::DragAction::COPY);
    target.set_types(&[
        ProjectFileDrag::static_type(),
        gdk::FileList::static_type(),
        gio::File::static_type(),
        gdk::Texture::static_type(),
        String::static_type(),
        glib::Bytes::static_type(),
    ]);
    target.set_preload(true);

    let position = Rc::new(Cell::new(None));
    let motion = {
        let area = area.clone();
        let runtime = runtime.clone();
        let position = position.clone();
        move |target: &gtk::DropTarget, x, y| {
            position.set(Some((x, y)));
            let offer = target
                .value()
                .as_ref()
                .and_then(external_content::from_value)
                .and_then(|content| content.normalize(Origin::Hover).ok());
            let copy = runtime
                .borrow_mut()
                .scene
                .preview_external_drop(offer, super::vec2(x as f32, y as f32));
            area.queue_render();
            if copy {
                gdk::DragAction::COPY
            } else {
                gdk::DragAction::empty()
            }
        }
    };
    target.connect_enter(motion.clone());
    target.connect_motion(motion.clone());
    target.connect_value_notify({
        let position = position.clone();
        move |target| {
            if let (Some((x, y)), Some(drop)) = (position.get(), target.current_drop()) {
                let action = motion(target, x, y);
                drop.status(action, action);
            }
        }
    });
    target.connect_leave({
        let area = area.clone();
        let runtime = runtime.clone();
        let position = position.clone();
        move |_| {
            position.set(None);
            runtime.borrow_mut().scene.clear_drop_preview();
            area.queue_render();
        }
    });
    target.connect_drop({
        let area = area.clone();
        move |_, value, x, y| {
            position.set(None);
            external_content::from_value(value).is_some_and(|content| {
                external_content::insert(
                    &area,
                    &runtime,
                    content,
                    Origin::Drop,
                    Placement::Timeline { x, y },
                )
            })
        }
    });
    area.add_controller(target);
}
