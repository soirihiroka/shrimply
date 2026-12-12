use std::{cell::RefCell, rc::Rc};

use adw::prelude::*;
use gtk::glib;
use serde_json::Value;
use shrimply_components_core::layout::category_dialog as size;

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

/// The native navigation and search shell for application and project settings.
pub struct CategoryDialog {
    pub dialog: adw::Dialog,
    pub header: adw::HeaderBar,
    navigation: gtk::Stack,
    results: gtk::ListBox,
    current_results: Rc<RefCell<Value>>,
}

impl CategoryDialog {
    pub fn new(
        document: &Value,
        pages: &gtk::Stack,
        search: impl Fn(&str) -> Value + 'static,
        reveal: impl Fn(usize, &Value) + 'static,
    ) -> Self {
        let title = text(&document["title"]);
        let dialog = adw::Dialog::builder()
            .title(title)
            .content_width(size::WIDTH)
            .content_height(size::HEIGHT)
            .width_request(360)
            .height_request(240)
            .build();
        let categories = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::Single)
            .css_classes(["navigation-sidebar"])
            .build();
        let results = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .css_classes(["navigation-sidebar"])
            .build();
        let page_models = document["controls"]
            .as_array()
            .expect("settings categories");
        for model in page_models {
            let item = gtk::Box::builder()
                .spacing(12)
                .margin_top(8)
                .margin_bottom(8)
                .margin_start(6)
                .margin_end(6)
                .build();
            item.append(&gtk::Image::from_icon_name(text(&model["icon"])));
            item.append(
                &gtk::Label::builder()
                    .label(text(&model["label"]))
                    .wrap(true)
                    .build(),
            );
            categories.append(&gtk::ListBoxRow::builder().child(&item).build());
        }
        categories.select_row(categories.row_at_index(0).as_ref());

        let navigation = gtk::Stack::new();
        for (name, list) in [("categories", &categories), ("results", &results)] {
            let scroll = gtk::ScrolledWindow::builder()
                .hscrollbar_policy(gtk::PolicyType::Never)
                .child(list)
                .build();
            navigation.add_named(&scroll, Some(name));
        }

        let sidebar = adw::ToolbarView::new();
        let header = adw::HeaderBar::new();
        sidebar.add_top_bar(&header);
        sidebar.set_content(Some(&navigation));
        let sidebar_page = adw::NavigationPage::builder()
            .title(title)
            .child(&sidebar)
            .build();
        let content = adw::ToolbarView::new();
        let content_header = adw::HeaderBar::new();
        content.add_top_bar(&content_header);
        content.set_content(Some(pages));
        let page = adw::NavigationPage::builder()
            .title(text(&page_models[0]["label"]))
            .child(&content)
            .build();
        let split = adw::NavigationSplitView::builder()
            .sidebar(&sidebar_page)
            .content(&page)
            .min_sidebar_width(size::SIDEBAR_MIN.into())
            .max_sidebar_width(size::SIDEBAR_MAX.into())
            .sidebar_width_fraction(size::SIDEBAR_FRACTION.into())
            .build();

        let models = page_models
            .iter()
            .map(|model| {
                (
                    text(&model["id"]).to_owned(),
                    text(&model["label"]).to_owned(),
                )
            })
            .collect::<Vec<_>>();
        let select = {
            let split = split.downgrade();
            let categories = categories.downgrade();
            let pages = pages.clone();
            move |index: usize| {
                let (id, title) = &models[index];
                pages.set_visible_child_name(id);
                page.set_title(title);
                if let Some(categories) = categories.upgrade() {
                    categories.select_row(categories.row_at_index(index as i32).as_ref());
                }
                if let Some(split) = split.upgrade() {
                    split.set_show_content(true);
                }
            }
        };
        categories.connect_row_activated({
            let select = select.clone();
            move |_, row| select(row.index() as usize)
        });

        let narrow = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
            adw::BreakpointConditionLengthType::MaxWidth,
            size::COLLAPSE_WIDTH.into(),
            adw::LengthUnit::Sp,
        ));
        narrow.add_setter(&split, "collapsed", Some(&true.to_value()));
        dialog.add_breakpoint(narrow);
        dialog.set_child(Some(&split));

        let current_results = Rc::new(RefCell::new(Value::Null));
        let ids = page_models
            .iter()
            .map(|page| page["id"].clone())
            .collect::<Vec<_>>();
        results.connect_row_activated({
            let current = current_results.clone();
            move |_, row| {
                let result = current.borrow()[row.index() as usize].clone();
                if let Some(index) = ids.iter().position(|id| *id == result["category"]) {
                    select(index);
                    reveal(index, &result);
                }
            }
        });

        let search_model = &document["search"];
        let placeholder = text(&search_model["placeholder"]);
        let entry = gtk::SearchEntry::builder()
            .placeholder_text(placeholder)
            .hexpand(true)
            .build();
        let search_bar = gtk::SearchBar::builder().child(&entry).build();
        sidebar.add_top_bar(&search_bar);
        let button = gtk::ToggleButton::builder()
            .icon_name("system-search-symbolic")
            .tooltip_text(placeholder)
            .css_classes(["flat"])
            .build();
        header.pack_start(&button);
        search_bar
            .bind_property("search-mode-enabled", &button, "active")
            .bidirectional()
            .build();

        let find = gtk::ShortcutController::new();
        find.set_scope(gtk::ShortcutScope::Managed);
        find.add_shortcut(gtk::Shortcut::new(
            gtk::ShortcutTrigger::parse_string("<Control>f"),
            Some(gtk::CallbackAction::new({
                let split = split.downgrade();
                let search_bar = search_bar.downgrade();
                let entry = entry.downgrade();
                move |_, _| {
                    if let (Some(split), Some(search_bar), Some(entry)) =
                        (split.upgrade(), search_bar.upgrade(), entry.upgrade())
                    {
                        split.set_show_content(false);
                        search_bar.set_search_mode(true);
                        entry.grab_focus();
                    }
                    glib::Propagation::Stop
                }
            })),
        ));
        dialog.add_controller(find);

        let shell = Self {
            dialog,
            header: content_header,
            navigation,
            results,
            current_results,
        };
        entry.connect_search_changed({
            let update = shell.search_update();
            move |entry| update(&search(entry.text().as_str()))
        });
        entry.connect_activate({
            let results = shell.results.downgrade();
            move |_| {
                if let Some(list) = results.upgrade()
                    && let Some(row) = list.row_at_index(0).filter(|row| row.is_activatable())
                {
                    list.emit_by_name::<()>("row-activated", &[&row]);
                }
            }
        });
        shell
    }

    pub fn search_update(&self) -> impl Fn(&Value) + use<> {
        let navigation = self.navigation.downgrade();
        let results = self.results.downgrade();
        let current = self.current_results.clone();
        move |document| {
            let next = &document["search_results"];
            if *current.borrow() == *next {
                return;
            }
            current.replace(next.clone());
            let (Some(navigation), Some(results)) = (navigation.upgrade(), results.upgrade())
            else {
                return;
            };
            results.remove_all();
            if let Some(matches) = next.as_array() {
                for result in matches {
                    let row = adw::ActionRow::builder()
                        .title(text(&result["label"]))
                        .subtitle(text(&result["context"]))
                        .use_markup(false)
                        .activatable(true)
                        .build();
                    row.add_prefix(&gtk::Image::from_icon_name(text(&result["icon"])));
                    results.append(&row);
                }
                if matches.is_empty() {
                    let label = gtk::Label::builder()
                        .label(text(&document["search"]["empty"]))
                        .wrap(true)
                        .margin_top(16)
                        .build();
                    results.append(
                        &gtk::ListBoxRow::builder()
                            .activatable(false)
                            .focusable(false)
                            .child(&label)
                            .build(),
                    );
                }
            }
            navigation.set_visible_child_name(if next.is_array() {
                "results"
            } else {
                "categories"
            });
        }
    }
}
