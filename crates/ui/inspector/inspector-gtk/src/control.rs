use std::rc::Rc;

use super::{InspectorContext, section::InspectorSection};
use adw::prelude::*;
use shrimply_components_gtk::tr;
use shrimply_inspector_core::{ControlKind, ControlRowRole, InspectorControl, InspectorTarget};
mod expression;
pub(crate) mod layered;
mod media_file;
mod value;

pub(super) fn media_bin(
    actions: &[InspectorControl],
    files: &[InspectorControl],
    context: &InspectorContext,
) -> gtk::Widget {
    let content = gtk::Box::new(gtk::Orientation::Vertical, 2);
    content.set_vexpand(true);
    let toolbar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    toolbar.set_margin_start(12);
    toolbar.set_margin_end(12);
    toolbar.set_margin_top(4);
    toolbar.set_margin_bottom(4);
    let search = gtk::SearchEntry::builder()
        .placeholder_text(tr!("Search files").as_ref())
        .hexpand(true)
        .build();
    search.set_text(&context.list_state.borrow().media_query);
    toolbar.append(&search);
    let menu = gtk::gio::Menu::new();
    let commands = gtk::gio::SimpleActionGroup::new();
    for (index, action) in actions.iter().enumerate() {
        let name = format!("file-{index}");
        let model = shrimply_inspector_ffi::control::action(action);
        menu.append(
            Some(tr!(model.label).as_ref()),
            Some(&format!("media-bin.{name}")),
        );
        let activate = value::action_handler(context, &context.list_target, action);
        let anchor = content.downgrade();
        let command = gtk::gio::SimpleAction::new(&name, None);
        command.set_enabled(model.enabled);
        command.connect_activate(move |_, _| {
            if let Some(anchor) = anchor.upgrade() {
                activate(anchor.upcast_ref());
            }
        });
        commands.add_action(&command);
    }
    let add = gtk::MenuButton::builder()
        .icon_name("plus-symbolic")
        .tooltip_text(tr!("Add to Media Bin").as_ref())
        .has_frame(false)
        .popover(&gtk::PopoverMenu::from_model(Some(&menu)))
        .build();
    toolbar.insert_action_group("media-bin", Some(&commands));
    content.insert_action_group("media-bin", Some(&commands));
    toolbar.append(&add);
    context.category_bar.append(&toolbar);
    context.category_bar.set_visible(true);
    let right_click = gtk::GestureClick::new();
    right_click.set_button(gtk::gdk::BUTTON_SECONDARY);
    right_click.connect_pressed(move |gesture, _, x, y| {
        let Some(parent) = gesture.widget() else {
            return;
        };
        let popover = gtk::PopoverMenu::from_model(Some(&menu));
        popover.set_has_arrow(false);
        popover.set_halign(gtk::Align::Start);
        popover.set_parent(&parent);
        popover.set_pointing_to(Some(&gtk::gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
        shrimply_components_gtk::ui::unparent_on_close(&popover);
        popover.popup();
    });
    content.add_controller(right_click);
    let drop = gtk::DropTarget::new(
        gtk::gdk::FileList::static_type(),
        gtk::gdk::DragAction::COPY,
    );
    drop.connect_drop({
        let controller = context.inspector_core.clone();
        let refresh = context.refresh.clone();
        move |drop, value, _, _| {
            let Ok(files) = value.get::<gtk::gdk::FileList>() else {
                return false;
            };
            let Some(paths) = files
                .files()
                .iter()
                .map(|file| file.path())
                .collect::<Option<Vec<_>>>()
            else {
                return false;
            };
            match controller.add_bin_files(paths) {
                Ok(()) => {
                    refresh();
                    true
                }
                Err(error) => {
                    if let Some(widget) = drop.widget() {
                        shrimply_components_gtk::toast::show_confirmation_text_for_widget(
                            &widget, &error,
                        );
                    }
                    false
                }
            }
        }
    });
    content.add_controller(drop);
    let file_list = gtk::ListBox::new();
    file_list.set_selection_mode(gtk::SelectionMode::Multiple);
    file_list.set_activate_on_single_click(false);
    file_list.add_css_class("navigation-sidebar");
    file_list.set_margin_start(12);
    file_list.set_margin_end(12);
    content.append(&file_list);
    let payloads: Rc<[String]> = files.iter().map(|file| file.drag_payload.clone()).collect();
    let rows = files
        .iter()
        .map(|file| {
            let cells = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            let row = gtk::ListBoxRow::builder()
                .child(&cells)
                .activatable(false)
                .selectable(!file.path.is_empty())
                .build();
            if !file.prefix_icon.is_empty() {
                cells.append(&gtk::Image::from_icon_name(&file.prefix_icon));
            }
            cells.append(
                &gtk::Label::builder()
                    .label(&file.label)
                    .hexpand(true)
                    .xalign(0.0)
                    .ellipsize(gtk::pango::EllipsizeMode::Middle)
                    .build(),
            );
            if !file.value.is_empty() {
                cells.append(&gtk::Label::new(Some(tr!(&file.value).as_ref())));
            }
            if let Some((icon, label)) = file.media_access {
                let image = gtk::Image::from_icon_name(icon);
                image.set_tooltip_text(Some(tr!(label).as_ref()));
                cells.append(&image);
            }
            if !file.tooltip.is_empty() {
                row.set_tooltip_text(Some(&file.tooltip));
            }
            if !file.drag_payload.is_empty() {
                let drag = gtk::DragSource::builder()
                    .actions(gtk::gdk::DragAction::COPY)
                    .build();
                drag.connect_prepare({
                    let list = file_list.downgrade();
                    let row = row.downgrade();
                    let payloads = payloads.clone();
                    move |_, _, _| {
                        let (list, row) = (list.upgrade()?, row.upgrade()?);
                        let mut indices: Vec<_> = if row.is_selected() {
                            list.selected_rows()
                                .into_iter()
                                .filter(|row| row.is_visible())
                                .map(|row| row.index())
                                .collect()
                        } else {
                            vec![row.index()]
                        };
                        indices.sort_unstable();
                        let payload = shrimply_inspector_ffi::media_bin_drag_payload(
                            indices
                                .iter()
                                .filter_map(|index| payloads.get(*index as usize))
                                .map(String::as_str),
                        )?;
                        Some(
                            shrimply_components_gtk::drag_drop::ProjectFileDrag(payload)
                                .provider(shrimply_inspector_ffi::PROJECT_FILE_DRAG_MIME),
                        )
                    }
                });
                row.add_controller(drag);
            }
            if !file.path.is_empty() {
                media_file::attach(row.upcast_ref(), file.path.clone(), context);
            }
            file_list.append(&row);
            (file.path.clone(), row)
        })
        .collect::<Vec<_>>();
    let list = context.list_state.clone();
    let filter = move |query: &str| {
        list.borrow_mut().media_query = query.to_owned();
        for (path, row) in &rows {
            row.set_visible(shrimply_inspector_ffi::media_bin_matches(path, query));
        }
    };
    filter(&search.text());
    search.connect_search_changed(move |entry| filter(&entry.text()));
    content.upcast()
}

pub(super) fn section(
    model: &shrimply_inspector_core::InspectorSection,
    context: &InspectorContext,
) -> Vec<gtk::Widget> {
    let section = InspectorSection::controls();
    let mut information: Option<adw::PreferencesGroup> = None;
    let mut controls = model
        .controls
        .iter()
        .filter(|control| control.visible)
        .peekable();
    while let Some(control) = controls.next() {
        if let Some(group) = control.row_group {
            information = None;
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            let mut grouped = vec![control];
            while controls
                .peek()
                .is_some_and(|control| control.row_group == Some(group))
            {
                grouped.push(controls.next().expect("matching grouped control"));
            }
            for control in grouped {
                let native = InspectorSection::controls();
                let mut control = control.clone();
                let primary = control.row_role == ControlRowRole::Primary;
                if control.row_role == ControlRowRole::Auxiliary {
                    control.tooltip = control.label.clone();
                    control.label.clear();
                }
                add_control(&native, context, &context.list_target, control);
                let native = native.into_widget();
                native.set_hexpand(primary);
                row.append(&native);
            }
            section.add_wide_control(&row);
            continue;
        }
        match control.kind {
            ControlKind::InfoHeading => {
                let group = adw::PreferencesGroup::builder()
                    .title(tr!(&control.label).as_ref())
                    .build();
                section.add_wide_control(&group);
                information = Some(group);
            }
            ControlKind::ReadOnly if control.preview_focus.is_none() => {
                let group = information.get_or_insert_with(|| {
                    let group = adw::PreferencesGroup::new();
                    section.add_wide_control(&group);
                    group
                });
                group.add(&super::info::property_row(&control.label, &control.value));
            }
            _ => {
                information = None;
                add_control(&section, context, &context.list_target, control.clone());
            }
        }
    }
    vec![section.into_widget()]
}

pub(super) fn add_control(
    section: &InspectorSection,
    context: &InspectorContext,
    target: &InspectorTarget,
    control: InspectorControl,
) {
    let previous_row = section.rows.last_child();
    let focus = control.preview_focus.clone();
    match control.kind {
        ControlKind::Action => value::action(section, context, target, control),
        ControlKind::AudioCache | ControlKind::VisualCache | ControlKind::Analysis => {
            section.add_wide_control(&super::progress::widget(control, context));
        }
        ControlKind::Selector
        | ControlKind::OptionalSelector
        | ControlKind::OptionalNumberSelector
        | ControlKind::VoiceModel
        | ControlKind::AudioCachePreset
        | ControlKind::VisualCacheQuality
        | ControlKind::LayeredSelector => value::selector(section, context, target, control),
        ControlKind::Number | ControlKind::LayeredNumber => {
            layered::number(section, context, target, control)
        }
        ControlKind::Fraction => layered::fraction(section, context, target, control),
        ControlKind::Boolean | ControlKind::LayeredBoolean => {
            value::boolean(section, context, target, control)
        }
        ControlKind::Color | ControlKind::LayeredColor => {
            value::color(section, context, target, control)
        }
        ControlKind::Tags
        | ControlKind::Text
        | ControlKind::MultilineText
        | ControlKind::LayeredText => value::text(section, context, target, control),
        ControlKind::Vector2
        | ControlKind::Vector3
        | ControlKind::LayeredVector2
        | ControlKind::LayeredVector3 => value::vector(section, context, target, control),
        ControlKind::ReadOnly => {
            let group = adw::PreferencesGroup::new();
            group.add(&super::info::property_row(&control.label, &control.value));
            section.add_wide_control(&group);
        }
        ControlKind::TtsEditor
        | ControlKind::BeatDetection
        | ControlKind::AudioModifierMenu
        | ControlKind::VisualModifierMenu => {
            section.add_wide_control(&super::audio::control(&control, context));
        }
        ControlKind::FontFamilies => value::fonts(section, context, target, control),
        ControlKind::LayeredDrawing => value::drawing(section, context, target, control),
        ControlKind::Performance => {
            section.add_wide_control(&shrimply_components_gtk::ui::live_performance());
        }
        ControlKind::ProjectSettings => super::project::settings(section, context, control),
        ControlKind::InfoHeading => unreachable!("information heading handled by section"),
        ControlKind::FileLocation => {
            section.add_wide_control(&super::info::file_row(control.value.into(), &control.label))
        }
        ControlKind::InfoLoading => {
            let group = adw::PreferencesGroup::new();
            let row = adw::ActionRow::builder()
                .title(tr!(&control.label).as_ref())
                .subtitle(tr!(&control.value).as_ref())
                .build();
            row.add_suffix(&adw::Spinner::new());
            group.add(&row);
            section.add_wide_control(&group);
        }
        ControlKind::InfoArtwork => {
            if let Some(artwork) = control.artwork
                && let Some(group) = super::info::artwork(artwork.path(), &control.label)
            {
                section.add_wide_control(&group);
            }
        }
    }
    if let Some(focus) = focus {
        let controller = context.inspector_core.clone();
        let target = target.clone();
        let state = context.preview_focus.clone();
        let activate: std::rc::Rc<dyn Fn()> = std::rc::Rc::new(move || {
            if let Some(focused) = controller.resolve_preview_focus(&target, &focus) {
                crate::preview_focus::set(&state, focused);
            }
        });
        let first = previous_row.as_ref().map_or_else(
            || section.rows.first_child(),
            |widget| widget.next_sibling(),
        );
        for widget in std::iter::successors(first, |widget| widget.next_sibling()) {
            let click = gtk::GestureClick::new();
            click.set_button(0);
            click.set_propagation_phase(gtk::PropagationPhase::Capture);
            let pressed = activate.clone();
            click.connect_pressed(move |_, _, _, _| pressed());
            widget.add_controller(click);
            let focus = gtk::EventControllerFocus::new();
            let entered = activate.clone();
            focus.connect_enter(move |_| entered());
            widget.add_controller(focus);
        }
    }
}
