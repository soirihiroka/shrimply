use super::{Action, App, Dialog, Property, preferences};
use shrimply_inspector_core::font_selector::FamilyEdit;
use shrimply_project_document::project::FontFamily;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FamilyAction {
    Add,
    Replace(usize),
    Up(usize),
    Down(usize),
    Remove(usize),
}

pub(super) struct Destination {
    property: Property,
    replace: Option<usize>,
}
use shrimply_components_nori::font_grid::{self, FontLoader, FontSpecimen};
use shrimply_inspector_core::{
    font_cache::{self, FontSource},
    font_selector::Browser,
};
use winit::keyboard::{Key, NamedKey};
#[cfg(not(target_arch = "wasm32"))]
use {
    shrimply_inspector_core::{font_cache::GoogleFamily, font_selector::GOOGLE_LOOKUP_DELAY},
    std::sync::{Arc, Mutex},
    web_time::Instant,
};

#[derive(Clone, Hash, Eq, PartialEq)]
pub(crate) struct KeyFace(pub String, pub FontSource, pub i64, pub bool);

pub(crate) struct Fonts {
    destination: Option<Destination>,
    pub browser: Browser,
    pub loader: FontLoader<KeyFace>,
    pub rows: nori_ui::RecycledList<Action, (usize, usize, u64, u64, u64, u64)>,
    pub selected: (String, bool),
    pub columns: usize,
    #[cfg(not(target_arch = "wasm32"))]
    lookup: Option<(Instant, u64)>,
    #[cfg(not(target_arch = "wasm32"))]
    remote: Arc<Mutex<Option<GoogleFamily>>>,
}

impl Fonts {
    pub(super) fn search(&mut self, query: &str) {
        let _generation = self.browser.set_query(query);
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.lookup = Some((Instant::now() + GOOGLE_LOOKUP_DELAY, _generation));
        }
    }

    pub(super) fn choose(&mut self, index: usize) -> Result<(), String> {
        if !self.browser.activating()
            && let Some(font) = self.browser.visible().get(index).cloned()
        {
            self.browser.activate(font)?;
        }
        Ok(())
    }
}

impl App {
    pub(super) fn font_family(&mut self, i: usize, action: FamilyAction) -> Result<(), String> {
        let tab = self.inspector_tab;
        let editor = self.active_editor()?;
        let control = editor
            .inspector_control(tab, i)
            .filter(|c| c.value_editable())
            .ok_or("Font list is unavailable")?;
        let families = editor
            .inspector_state
            .families
            .get(&i)
            .ok_or("Font list is no longer visible")?;
        let target = &editor.document.target;
        let edit = match action {
            FamilyAction::Up(index) => FamilyEdit::Move { index, offset: -1 },
            FamilyAction::Down(index) => FamilyEdit::Move { index, offset: 1 },
            FamilyAction::Remove(index) => FamilyEdit::Remove(index),
            FamilyAction::Replace(_) | FamilyAction::Add => {
                let replace = if let FamilyAction::Replace(index) = action {
                    Some(index)
                } else {
                    None
                };
                let selection = replace
                    .and_then(|index| families.get(index))
                    .map(|family| {
                        (
                            family.name().to_string(),
                            matches!(family, FontFamily::GoogleFonts { .. }),
                        )
                    })
                    .unwrap_or_default();
                let property = Property {
                    target: target.clone(),
                    control: control.clone(),
                };
                self.open_fonts(selection, Some(Destination { property, replace }));
                return Ok(());
            }
        };
        editor
            .inspector
            .edit_control_font_family(target, control, edit)
    }

    pub(super) fn open_fonts(
        &mut self,
        selected: (String, bool),
        destination: Option<Destination>,
    ) {
        let specimen_color = |dark: bool| {
            if dark {
                panko::Color::<f32>::WHITE
            } else {
                panko::Color::<f32>::BLACK
            }
        };
        #[cfg(not(target_arch = "wasm32"))]
        let remote = Arc::new(Mutex::new(None::<GoogleFamily>));
        #[cfg(not(target_arch = "wasm32"))]
        let lookup = remote.clone();
        #[cfg(not(target_arch = "wasm32"))]
        let loader = FontLoader::new(2, 128, move |key: &KeyFace| {
            let family = (key.2 < 0)
                .then(|| lookup.lock().expect("font lookup").clone())
                .flatten();
            let face = font_cache::preview_face(&key.0, key.1, key.2, family.as_ref())?;
            FontSpecimen::prepare(&face, font_grid::SPECIMEN_SIZE, specimen_color(key.3))
        });
        #[cfg(target_arch = "wasm32")]
        let loader = FontLoader::new(2, 128, async move |key: KeyFace| {
            let face = font_cache::browser_face(&key.0).await?;
            FontSpecimen::prepare(&face, font_grid::SPECIMEN_SIZE, specimen_color(key.3))
        });
        let mut browser = Browser::default();
        browser.open();
        let mut dialog = Dialog::new("Fonts", Vec::new()).input(String::new());
        if destination.is_none() {
            dialog = dialog.return_to(preferences::PreferencePage::Appearance);
        }
        dialog.fonts = Some(Box::new(Fonts {
            browser,
            loader,
            rows: nori_ui::RecycledList::default(),
            selected,
            destination,
            columns: 1,
            #[cfg(not(target_arch = "wasm32"))]
            lookup: None,
            #[cfg(not(target_arch = "wasm32"))]
            remote,
        }));
        self.ui.dialog = Some(dialog);
    }

    pub(super) fn poll_fonts(&mut self) -> bool {
        let Some(fonts) = self.ui.dialog.as_mut().and_then(|d| d.fonts.as_mut()) else {
            return false;
        };
        #[cfg(not(target_arch = "wasm32"))]
        let lookup = fonts
            .lookup
            .take_if(|(at, _)| Instant::now() >= *at)
            .is_some_and(|(_, generation)| fonts.browser.begin_lookup(generation));
        #[cfg(target_arch = "wasm32")]
        let lookup = false;
        let poll = fonts.browser.poll();
        if poll.visible_changed {
            #[cfg(not(target_arch = "wasm32"))]
            {
                *fonts.remote.lock().expect("font lookup") = fonts.browser.lookup().cloned();
            }
            if matches!(self.ui.controls.captured(), Some(Action::Font(_))) {
                self.ui.controls.dispatch(nori_ui::ControlEvent::Cancel);
            }
        }
        if let Some(Ok(font)) = poll.activations.into_iter().next() {
            let family = font_cache::project_family(&font);
            let result = if let Some(destination) = fonts.destination.take() {
                let closing = self.ui.dialog.take();
                self.animate_closed_dialog(closing);
                self.active_editor().and_then(|editor| {
                    let property = destination.property;
                    if editor.document.target != property.target
                        || !editor
                            .document
                            .categories
                            .iter()
                            .flat_map(|tab| tab.controls())
                            .any(|c| {
                                c.value_editable()
                                    && shrimply_inspector_core::same_graph_control(
                                        c,
                                        &property.control,
                                    )
                                    && c.value == property.control.value
                            })
                    {
                        return Err("The selected font list has changed".into());
                    }
                    let edit = match destination.replace {
                        Some(index) => FamilyEdit::Replace { index, family },
                        None => FamilyEdit::Append(family),
                    };
                    editor.inspector.edit_control_font_family(
                        &property.target,
                        &property.control,
                        edit,
                    )
                })
            } else {
                self.apply_settings_command(
                    preferences::remote::SettingsCommand::FontSelectNative { family },
                    None,
                )
            };
            self.report_err(result);
        }
        lookup || poll.changed
    }

    pub(super) fn font_key(&mut self, key: &Key) -> bool {
        let Some(dialog) = &mut self.ui.dialog else {
            return false;
        };
        let Some(fonts) = &mut dialog.fonts else {
            return false;
        };
        let count = fonts.browser.visible().len();
        if count == 0 {
            return false;
        }
        let current = match self.ui.controls.focused() {
            Some(Action::Font(index)) => Some(index),
            _ => None,
        };
        let columns = fonts.columns;
        let next = match (key, current) {
            (Key::Named(NamedKey::ArrowDown), current) => current.map_or(0, |i| i + columns),
            (Key::Named(NamedKey::ArrowUp), Some(i)) if i < columns => {
                self.ui.controls.focus(Some(Action::Entry));
                return true;
            }
            (Key::Named(NamedKey::ArrowUp), Some(i)) => i - columns,
            (Key::Named(NamedKey::ArrowLeft), Some(i)) => i.saturating_sub(1),
            (Key::Named(NamedKey::ArrowRight), Some(i)) => i + 1,
            (Key::Named(NamedKey::Enter), _)
                if self.ui.controls.focused() == Some(Action::Entry) =>
            {
                let res = fonts.choose(0);
                self.report_err(res);
                return true;
            }
            _ => return false,
        }
        .min(count - 1);
        self.ui.controls.focus(Some(Action::Font(next)));
        if let Some(bar) = dialog.scroll.bounds() {
            let cell = font_grid::cell_bounds(bar.width(), 0., next);
            dialog.scroll.reveal(cell.top()..cell.bottom());
        }
        true
    }
}
