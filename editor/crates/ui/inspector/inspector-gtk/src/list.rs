use std::rc::Rc;

use adw::prelude::*;
use shrimply_components_gtk::tr;
use shrimply_components_gtk::ui::{InspectorCard, KeyedBox};
use shrimply_inspector_core::{
    ControlKind,
    preview::Preview,
    video::ebi_inspection::{Inspection, Source},
};
use shrimply_inspector_ffi::{CategoryIcon, InspectorDocument, InspectorItem, InspectorListItem};
use shrimply_project_document::project::ItemAddress;

use super::InspectorContext;
use super::item::{
    Header, HeaderAction, HeaderButtonToggle, HeaderModel, HeaderToggle, PreviewFocusTarget,
};
use super::section::SectionView;
use crate::preview_focus::{self, FocusedPreview};

#[derive(PartialEq)]
struct CategoryTab {
    key: &'static str,
    label: &'static str,
    icon: &'static str,
}

#[derive(PartialEq)]
enum ItemModel {
    Item(InspectorListItem),
    Code(Source, Option<(u64, Option<usize>)>),
    Inspect(Inspection),
}

#[derive(Eq, Hash, PartialEq)]
enum ItemKey {
    Card(String),
    Flat(usize),
    Code,
    Inspect,
}

struct CategoryView {
    tab: CategoryTab,
    items: KeyedBox<ItemKey, ItemView>,
    preview: Option<super::preview::Page>,
}

struct CategoryModel {
    tab: CategoryTab,
    items: Vec<(ItemKey, ItemModel)>,
    preview: Option<Preview>,
}

impl CategoryModel {
    fn from_document(document: InspectorDocument) -> Vec<Self> {
        let mut categories = document
            .categories
            .into_iter()
            .map(|category| {
                let inspection = document
                    .ebi
                    .as_ref()
                    .filter(|_| category.icon == CategoryIcon::Preview);
                let tab = CategoryTab {
                    key: category.key,
                    label: category.label,
                    icon: category.icon.symbolic_name(),
                };
                let mut items = Vec::with_capacity(category.items.len());
                if let Some(inspection) = inspection {
                    items.push((ItemKey::Inspect, ItemModel::Inspect(inspection.clone())));
                }
                let mut flat = 0;
                for mut item in category.items {
                    let key = match &mut item {
                        InspectorListItem::Item(item) => {
                            ItemKey::Card(item.presentation.key.clone())
                        }
                        InspectorListItem::Flat(section) => {
                            if inspection.is_some() {
                                section
                                    .controls
                                    .retain(|control| control.kind != ControlKind::FileLocation);
                            }
                            let key = ItemKey::Flat(flat);
                            flat += 1;
                            key
                        }
                    };
                    items.push((key, ItemModel::Item(item)));
                }
                let preview = (category.icon == CategoryIcon::Preview)
                    .then(|| document.preview.clone().expect("preview category model"));
                CategoryModel {
                    tab,
                    items,
                    preview,
                }
            })
            .collect::<Vec<_>>();
        if let Some(inspection) = document.ebi {
            categories.insert(1, inspection.source.into());
        }
        categories
    }
}

impl From<Source> for CategoryModel {
    fn from(source: Source) -> Self {
        let revision = if let Source::External(asset) = &source {
            asset
                .snapshot()
                .ok()
                .map(|snapshot| (snapshot.revision(), snapshot.bound_reader_identity()))
        } else {
            None
        };
        Self {
            tab: CategoryTab {
                key: "code",
                label: "Code",
                icon: "code-symbolic",
            },
            items: vec![(ItemKey::Code, ItemModel::Code(source, revision))],
            preview: None,
        }
    }
}

pub(super) struct DocumentView {
    stack: gtk::Stack,
    categories: Vec<CategoryView>,
    tab_binding: Option<gtk::glib::Binding>,
}

impl DocumentView {
    pub(super) fn new() -> Self {
        let stack = gtk::Stack::builder()
            .hexpand(true)
            .vexpand(true)
            .hhomogeneous(false)
            .vhomogeneous(false)
            .build();
        Self {
            stack,
            categories: Vec::new(),
            tab_binding: None,
        }
    }

    pub(super) fn widget(&self) -> &gtk::Stack {
        &self.stack
    }

    pub(super) fn reconcile(&mut self, document: InspectorDocument, context: &InspectorContext) {
        assert_eq!(document.target, context.list_target);
        let categories = CategoryModel::from_document(document);

        let remembered = context
            .list_state
            .borrow()
            .active_category(&context.list_target)
            .map(str::to_owned);
        let pages_changed = !self
            .categories
            .iter()
            .map(|page| &page.tab)
            .eq(categories.iter().map(|page| &page.tab));
        if pages_changed {
            if let Some(binding) = self.tab_binding.take() {
                binding.unbind();
            }
            while let Some(child) = context.category_bar.first_child() {
                context.category_bar.remove(&child);
            }
        }
        let mut previous = std::mem::take(&mut self.categories);
        for CategoryModel {
            tab,
            items,
            preview,
        } in categories
        {
            let mut page =
                if let Some(index) = previous.iter().position(|page| page.tab.key == tab.key) {
                    let mut page = previous.remove(index);
                    page.tab = tab;
                    page
                } else {
                    let items = KeyedBox::new(gtk::Orientation::Vertical, 8);
                    let list = items.widget();
                    if tab.key != "code" {
                        list.set_margin_top(4);
                        list.set_margin_bottom(16);
                        list.set_margin_start(16);
                        list.set_margin_end(16);
                    }
                    let preview = preview
                        .as_ref()
                        .map(|_| super::preview::Page::new(list, context));
                    let widget: &gtk::Widget = preview
                        .as_ref()
                        .map_or_else(|| list.upcast_ref(), |page| page.root.upcast_ref());
                    self.stack.add_named(widget, Some(tab.key));
                    CategoryView {
                        tab,
                        items,
                        preview,
                    }
                };
            if let (Some(page), Some(model)) = (&mut page.preview, preview) {
                page.update(model);
            }
            page.items.reconcile(
                items,
                |view, model| view.update(model, context),
                |model| ItemView::build(model, context),
            );
            self.categories.push(page);
        }
        for removed in previous {
            if let Some(preview) = removed.preview {
                self.stack.remove(&preview.root);
            } else {
                self.stack.remove(removed.items.widget());
            }
        }
        if pages_changed {
            if let Some(page) = self
                .categories
                .iter()
                .find(|page| remembered.as_deref() == Some(page.tab.key))
                .or_else(|| self.categories.first())
            {
                self.stack.set_visible_child_name(page.tab.key);
            }
            self.update_tabs(context);
        }
    }

    pub(super) fn connect_category_changed(&self, context: &InspectorContext) {
        let target = context.list_target.clone();
        let list_state = context.list_state.clone();
        self.stack.connect_visible_child_name_notify(move |stack| {
            if let Some(category) = stack.visible_child_name() {
                list_state
                    .borrow_mut()
                    .set_active_category(&target, &category);
            }
        });
    }

    fn update_tabs(&mut self, context: &InspectorContext) {
        let toggles = self
            .categories
            .iter()
            .map(|page| {
                let tab = &page.tab;
                let label = tr!(tab.label);
                adw::Toggle::builder()
                    .name(tab.key)
                    .label(label.as_ref())
                    .tooltip(label.as_ref())
                    .icon_name(tab.icon)
                    .build()
            })
            .collect::<Vec<_>>();
        let show_categories = toggles.len() > 1;
        let (selector, binding) =
            shrimply_components_gtk::ui::bind_stack_tabs(&self.stack, toggles);
        self.tab_binding = Some(binding);
        context.category_bar.append(&selector);
        context.category_bar.set_visible(show_categories);
    }
}

enum ItemView {
    Card(Box<CardView>),
    Flat(SectionView),
    Custom(ItemModel, Option<gtk::EventControllerFocus>),
}

impl ItemView {
    fn build(model: ItemModel, context: &InspectorContext) -> (gtk::Widget, Self) {
        match model {
            ItemModel::Item(InspectorListItem::Item(model)) => {
                let context = context.with_listener_scope();
                let key = model.presentation.key.clone();
                let expanded = context
                    .list_state
                    .borrow()
                    .expanded(&context.list_target, &key);
                let list_state = context.list_state.clone();
                let target = context.list_target.clone();
                let header_model = HeaderModel::from(model.as_ref());
                let header = Header::new(&header_model, &context);
                let card = InspectorCard::with_expansion(
                    tr!(&model.presentation.title).as_ref(),
                    expanded,
                    header.reset.clone(),
                    move |expanded| {
                        list_state
                            .borrow_mut()
                            .set_expanded(&target, &key, expanded)
                    },
                );
                add_preview_focus(
                    card.root(),
                    &model.presentation.key,
                    model.presentation.preview_target,
                    &context,
                );
                let actions = append_header(&card, header);
                let mut section = SectionView::new();
                section.reconcile(&model.section, &context);
                card.append(section.widget());
                let widget = card.widget().clone();
                (
                    widget,
                    Self::Card(Box::new(CardView {
                        header_model,
                        card,
                        section,
                        actions,
                        _listener_scope: context.listener_scope,
                    })),
                )
            }
            ItemModel::Item(InspectorListItem::Flat(model)) => {
                let mut section = SectionView::new();
                section.reconcile(&model, context);
                (section.widget().clone().upcast(), Self::Flat(section))
            }
            model => {
                let widget = match &model {
                    ItemModel::Code(source, _) => super::ebi::code(context, source.clone()),
                    ItemModel::Inspect(inspection) => super::ebi::inspect(context, inspection),
                    ItemModel::Item(_) => unreachable!("ordinary inspector item"),
                };
                let focus = matches!(model, ItemModel::Code(_, _)).then(|| {
                    let focus = gtk::EventControllerFocus::new();
                    let refresh = context.refresh.clone();
                    focus.connect_leave(move |_| refresh());
                    widget.add_controller(focus.clone());
                    focus
                });
                (widget, Self::Custom(model, focus))
            }
        }
    }

    fn update(&mut self, model: &ItemModel, context: &InspectorContext) -> bool {
        match (self, model) {
            (Self::Card(card), ItemModel::Item(InspectorListItem::Item(model))) => {
                card.update(model, context)
            }
            (Self::Flat(section), ItemModel::Item(InspectorListItem::Flat(model))) => {
                section.reconcile(model, context);
                true
            }
            (Self::Custom(previous, focus), model) => {
                &*previous == model
                    || focus
                        .as_ref()
                        .is_some_and(gtk::EventControllerFocus::contains_focus)
            }
            _ => false,
        }
    }
}

struct CardView {
    header_model: HeaderModel,
    card: InspectorCard,
    section: SectionView,
    actions: Vec<gtk::Button>,
    _listener_scope: Rc<()>,
}

impl CardView {
    fn update(&mut self, model: &InspectorItem, context: &InspectorContext) -> bool {
        let old = &self.header_model;
        if old.presentation != model.presentation || old.reset != model.reset {
            return false;
        }
        if old.toggle != model.toggle
            || old.button_toggle != model.button_toggle
            || old.actions.len() != model.actions.len()
            || old
                .actions
                .iter()
                .zip(&model.actions)
                .any(|(old, next)| old.activate != next.activate)
        {
            self.card.clear_header_actions();
            self.actions =
                append_header(&self.card, Header::new(&HeaderModel::from(model), context));
        } else {
            for ((old, new), button) in old.actions.iter().zip(&model.actions).zip(&self.actions) {
                if old != new {
                    button.set_icon_name(new.icon);
                    button.set_tooltip_text(Some(tr!(new.tooltip).as_ref()));
                    button.set_sensitive(new.sensitive);
                }
            }
        }
        self.section.reconcile(&model.section, context);
        self.header_model = HeaderModel::from(model);
        true
    }
}

fn append_header(card: &InspectorCard, header: Header) -> Vec<gtk::Button> {
    if let Some(toggle) = &header.toggle {
        card.append_before_reset(&toggle_widget(toggle));
    }
    if let Some(toggle) = &header.button_toggle {
        card.append_before_reset(&button_toggle_widget(toggle));
    }
    header
        .actions
        .iter()
        .map(|action| {
            let button = action_widget(action);
            card.append_after_reset(&button);
            button
        })
        .collect()
}

fn add_preview_focus(
    row: &gtk::Box,
    card_key: &str,
    target: PreviewFocusTarget,
    context: &InspectorContext,
) {
    let Some(item) = context.preview_item.clone() else {
        return;
    };
    let Some(item_id) = context
        .project
        .borrow()
        .video_item(&item)
        .map(|item| item.id)
    else {
        return;
    };
    let target = target.resolve(item_id);
    let card_key = card_key.to_string();
    sync_preview_focus_class(
        row,
        preview_focus::snapshot(&context.preview_focus).as_ref(),
        &item,
        &card_key,
    );

    let click = gtk::GestureClick::new();
    click.set_button(0);
    click.set_propagation_phase(gtk::PropagationPhase::Capture);
    let click_focus = context.preview_focus.clone();
    let click_card_key = card_key.clone();
    let click_item = item.clone();
    click.connect_pressed(move |_, _, _, _| {
        preview_focus::set(
            &click_focus,
            FocusedPreview {
                item: click_item.clone(),
                card_key: click_card_key.clone(),
                target,
            },
        );
    });
    row.add_controller(click);

    let focus = gtk::EventControllerFocus::new();
    let keyboard_focus = context.preview_focus.clone();
    let keyboard_card_key = card_key.clone();
    let keyboard_item = item.clone();
    focus.connect_enter(move |_| {
        preview_focus::set(
            &keyboard_focus,
            FocusedPreview {
                item: keyboard_item.clone(),
                card_key: keyboard_card_key.clone(),
                target,
            },
        );
    });
    row.add_controller(focus);

    let weak_row = row.downgrade();
    let listener_scope = Rc::downgrade(&context.listener_scope);
    let listener_focus = context.preview_focus.clone();
    preview_focus::connect_while_alive_named(
        &context.preview_focus,
        "inspector preview focus style",
        move || listener_scope.upgrade().is_some(),
        move || {
            let Some(row) = weak_row.upgrade() else {
                return;
            };
            sync_preview_focus_class(
                &row,
                preview_focus::snapshot(&listener_focus).as_ref(),
                &item,
                &card_key,
            );
        },
    );
}

fn sync_preview_focus_class(
    row: &gtk::Box,
    focused: Option<&FocusedPreview>,
    item: &ItemAddress,
    card_key: &str,
) {
    if focused.is_some_and(|focused| &focused.item == item && focused.card_key == card_key) {
        row.add_css_class("accent");
    } else {
        row.remove_css_class("accent");
    }
}

fn toggle_widget(toggle: &HeaderToggle) -> gtk::Switch {
    let switch = gtk::Switch::builder()
        .active(toggle.active)
        .tooltip_text(tr!(toggle.tooltip).as_ref())
        .valign(gtk::Align::Center)
        .build();
    let activate = toggle.activate.clone();
    switch.connect_active_notify(move |switch| activate(switch.is_active()));
    switch
}

fn button_toggle_widget(toggle: &HeaderButtonToggle) -> gtk::ToggleButton {
    let button = gtk::ToggleButton::builder()
        .icon_name(toggle.icon)
        .active(toggle.active)
        .tooltip_text(tr!(toggle.tooltip).as_ref())
        .valign(gtk::Align::Center)
        .css_classes(["flat"])
        .build();
    let activate = toggle.activate.clone();
    button.connect_toggled(move |button| activate(button.is_active()));
    button
}

fn action_widget(action: &HeaderAction) -> gtk::Button {
    let button = gtk::Button::builder()
        .icon_name(action.icon)
        .tooltip_text(tr!(action.tooltip).as_ref())
        .sensitive(action.sensitive)
        .valign(gtk::Align::Center)
        .css_classes(["flat"])
        .build();
    let activate = action.activate.clone();
    button.connect_clicked(move |_| activate());
    button
}
