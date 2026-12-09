use adw::prelude::*;
use gtk::{gdk, gio};
use shrimply_components_gtk::{tr, ui::settings_dialog};
use shrimply_inspector_core::preview::Preview;

use crate::InspectorContext;

pub(super) struct Page {
    pub root: gtk::Overlay,
    content: gtk::Stack,
    picture: gtk::Picture,
    label: gtk::Label,
    current: Option<Preview>,
}

impl Page {
    pub(super) fn new(details: &gtk::Box, context: &InspectorContext) -> Self {
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .child(details)
            .build();
        let (dialog, _) = settings_dialog(tr!("Info").as_ref(), (540, 550), &scroll);
        let button = gtk::Button::builder()
            .icon_name("info-outline-symbolic")
            .tooltip_text(tr!("Info").as_ref())
            .halign(gtk::Align::End)
            .valign(gtk::Align::Start)
            .margin_end(6)
            .margin_top(6)
            .css_classes(["circular"])
            .build();
        button.connect_clicked({
            let dialog = dialog.clone();
            move |button| dialog.present(Some(button))
        });

        let spinner = adw::Spinner::new();
        spinner.set_halign(gtk::Align::Center);
        spinner.set_valign(gtk::Align::Center);
        let picture = gtk::Picture::builder()
            .can_shrink(true)
            .content_fit(gtk::ContentFit::Contain)
            .build();
        let label = gtk::Label::builder()
            .wrap(true)
            .justify(gtk::Justification::Center)
            .valign(gtk::Align::Center)
            .margin_start(12)
            .margin_end(12)
            .build();
        let content = gtk::Stack::builder().vhomogeneous(false).build();
        content.add_child(&spinner);
        content.add_child(&picture);
        content.add_child(&label);
        let root = gtk::Overlay::builder()
            .child(&content)
            .height_request(120)
            .margin_start(16)
            .margin_end(16)
            .margin_top(4)
            .build();
        root.add_overlay(&button);
        root.connect_map({
            let controller = context.inspector_core.clone();
            let target = context.list_target.clone();
            let refresh = context.refresh.clone();
            move |_| {
                controller.set_preview_visible(&target, true);
                refresh();
            }
        });
        root.connect_unmap({
            let controller = context.inspector_core.clone();
            let target = context.list_target.clone();
            move |_| {
                controller.set_preview_visible(&target, false);
                if dialog.is_mapped() {
                    dialog.close();
                }
            }
        });
        Self {
            root,
            content,
            picture,
            label,
            current: None,
        }
    }

    pub(super) fn update(&mut self, model: Preview) {
        if self.current.as_ref() == Some(&model) {
            return;
        }
        self.current = Some(model.clone());
        let label = match model {
            Preview::Image(image) => {
                match gdk::Texture::from_file(&gio::File::for_path(image.path())) {
                    Ok(texture) => {
                        self.picture.set_paintable(Some(&texture));
                        self.content.set_visible_child(&self.picture);
                        return;
                    }
                    Err(error) => error.to_string(),
                }
            }
            Preview::Loading => {
                self.content
                    .set_visible_child(&self.content.first_child().expect("preview spinner"));
                return;
            }
            Preview::Empty => tr!("No preview available").into_owned(),
            Preview::Text(text) | Preview::Failed(text) => text,
        };
        self.label.set_label(&label);
        self.content.set_visible_child(&self.label);
    }
}
