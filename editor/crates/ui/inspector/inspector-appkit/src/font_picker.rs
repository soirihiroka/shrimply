use objc2_app_kit::NSWindow;
use objc2_foundation::MainThreadMarker;
use shrimply_components_appkit::{FontPicker, FontPickerItem};
use shrimply_i18n::text;
use shrimply_inspector_core::{
    font_cache::{self, FontFamily, FontSource, GoogleFamily},
    font_selector::{Browser, GOOGLE_LOOKUP_DELAY},
};
use shrimply_project_document::FontFamily as ProjectFontFamily;
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
    sync::{Arc, Mutex},
    time::Instant,
};

type Sources = Arc<Mutex<HashMap<String, (FontFamily, Option<GoogleFamily>)>>>;

pub fn show(
    parent: &NSWindow,
    selected: Option<ProjectFontFamily>,
    choose: impl Fn(ProjectFontFamily) -> Result<(), String> + 'static,
    mtm: MainThreadMarker,
) {
    let browser = Rc::new(RefCell::new(Browser::default()));
    browser.borrow_mut().open();
    let sources = Sources::default();
    let deadline = Rc::new(Cell::new(None::<(Instant, u64)>));
    let apply = Rc::new(move |picker: &FontPicker, family: FontFamily| {
        match choose(font_cache::project_family(&family)) {
            Ok(()) => picker.close(),
            Err(error) => {
                picker.set_busy(false);
                picker.set_status(&error);
            }
        }
    });
    let loader_sources = sources.clone();
    FontPicker::builder(move |item| {
        let (family, lookup) = loader_sources
            .lock()
            .expect("font preview sources lock")
            .get(&item.id)
            .cloned()
            .ok_or_else(|| "Font left the search results".to_string())?;
        font_cache::preview_face(
            &family.name,
            family.source,
            family.revision,
            lookup.as_ref(),
        )
    })
    .on_search({
        let browser = browser.clone();
        let sources = sources.clone();
        let deadline = deadline.clone();
        let selected = selected.clone();
        move |picker, query, immediate| {
            let mut browser = browser.borrow_mut();
            let generation = browser.set_query(query);
            if immediate {
                browser.begin_lookup(generation);
                deadline.set(None);
            } else {
                deadline.set(Some((Instant::now() + GOOGLE_LOOKUP_DELAY, generation)));
            }
            refresh(picker, &browser, &sources, selected.as_ref());
        }
    })
    .on_choose({
        let browser = browser.clone();
        let sources = sources.clone();
        let apply = apply.clone();
        move |picker, item| {
            let family = sources
                .lock()
                .expect("font preview sources lock")
                .get(&item.id)
                .map(|(family, _)| family.clone());
            let Some(family) = family else {
                return;
            };
            if family.source == FontSource::Local {
                apply(picker, family);
                return;
            }
            let result = browser.borrow_mut().activate(family);
            match result {
                Ok(()) => {
                    picker.set_busy(true);
                    picker.set_status(&text(browser.borrow().status()));
                }
                Err(error) => picker.set_status(&error),
            }
        }
    })
    .on_poll(move |picker| {
        if let Some((when, generation)) = deadline.get()
            && Instant::now() >= when
        {
            deadline.set(None);
            browser.borrow_mut().begin_lookup(generation);
            picker.set_status(&text(browser.borrow().status()));
        }
        let update = browser.borrow_mut().poll();
        if update.visible_changed {
            refresh(picker, &browser.borrow(), &sources, selected.as_ref());
        } else if update.changed {
            picker.set_status(&text(browser.borrow().status()));
        }
        for result in update.activations {
            match result {
                Ok(family) => apply(picker, family),
                Err(error) => {
                    picker.set_busy(false);
                    picker.set_status(&error);
                }
            }
        }
    })
    .show(parent, mtm)
    .set_status(&text("Loading installed fonts…"));
}

fn refresh(
    picker: &FontPicker,
    browser: &Browser,
    sources: &Sources,
    selected: Option<&ProjectFontFamily>,
) {
    let mut registry = sources.lock().expect("font preview sources lock");
    registry.clear();
    let mut selected_id = None;
    let items = browser
        .visible()
        .iter()
        .map(|family| {
            let id = format!(
                "{:?}:{}:{}",
                family.source,
                family.revision,
                family.name.to_lowercase()
            );
            if selected.is_some_and(|selected| {
                selected.name().eq_ignore_ascii_case(&family.name)
                    && matches!(selected, ProjectFontFamily::GoogleFonts { .. })
                        == (family.source == FontSource::Google)
            }) {
                selected_id = Some(id.clone());
            }
            let lookup = browser.lookup().filter(|_| family.revision < 0).cloned();
            registry.insert(id.clone(), (family.clone(), lookup));
            FontPickerItem {
                id,
                name: family.name.clone(),
                google: family.source == FontSource::Google,
            }
        })
        .collect();
    drop(registry);
    picker.set_items(items);
    picker.set_selected(selected_id);
    picker.set_status(&text(
        if browser.visible().is_empty() && browser.status().is_empty() {
            "No matching fonts"
        } else {
            browser.status()
        },
    ));
}
