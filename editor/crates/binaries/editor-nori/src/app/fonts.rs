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
    font_cache::{self, FontSource, GoogleFamily},
    font_selector::{Browser, GOOGLE_LOOKUP_DELAY},
};
use std::sync::{Arc, Mutex};
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;
#[cfg(target_arch = "wasm32")]
use web_time::Instant;
use winit::keyboard::{Key, NamedKey};

#[derive(Clone, Hash, Eq, PartialEq)]
pub(crate) struct KeyFace(pub String, pub FontSource, pub i64, pub bool);

pub(crate) struct Fonts {
    destination: Option<Destination>,
    pub browser: Browser,
    pub loader: FontLoader<KeyFace>,
    pub selected: (String, bool),
    pub columns: usize,
    lookup: Option<(Instant, u64)>,
    remote: Arc<Mutex<Option<GoogleFamily>>>,
}

impl Fonts {
    pub(super) fn search(&mut self, query: &str) {
        let generation = self.browser.set_query(query);
        if !cfg!(target_arch = "wasm32") {
            self.lookup = Some((Instant::now() + GOOGLE_LOOKUP_DELAY, generation));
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
        let remote = Arc::new(Mutex::new(None::<GoogleFamily>));
        #[cfg(not(target_arch = "wasm32"))]
        let lookup = remote.clone();
        #[cfg(not(target_arch = "wasm32"))]
        let loader = FontLoader::new(2, 128, move |key: &KeyFace| {
            let family = (key.2 < 0)
                .then(|| lookup.lock().expect("font lookup").clone())
                .flatten();
            let face = font_cache::preview_face(&key.0, key.1, key.2, family.as_ref())?;
            let color = if key.3 {
                panko::Color::<f32>::WHITE
            } else {
                panko::Color::<f32>::BLACK
            };
            FontSpecimen::prepare(&face, font_grid::SPECIMEN_SIZE, color)
        });
        #[cfg(target_arch = "wasm32")]
        let loader = FontLoader::new(2, 128, async |key: KeyFace| {
            let face = font_cache::browser_face(&key.0).await?;
            let color = if key.3 {
                panko::Color::<f32>::WHITE
            } else {
                panko::Color::<f32>::BLACK
            };
            FontSpecimen::prepare(&face, font_grid::SPECIMEN_SIZE, color)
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
            selected,
            destination,
            columns: 1,
            lookup: None,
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
            *fonts.remote.lock().expect("font lookup") = fonts.browser.lookup().cloned();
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
                self.settings_apply(
                    serde_json::json!({"action":"font_select_native","family":family}),
                )
            };
            if let Err(err) = result {
                self.report(err);
            }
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
                if let Err(err) = fonts.choose(0) {
                    self.report(err);
                }
                return true;
            }
            _ => return false,
        }
        .min(count - 1);
        self.ui.controls.focus(Some(Action::Font(next)));
        if let Some(bar) = dialog.scrollbar.bounds() {
            let cell = font_grid::cell_bounds(bar.width(), 0., next);
            dialog.scroll.offset = dialog
                .scroll
                .offset
                .clamp((cell.bottom() - bar.height()).min(cell.top()), cell.top())
                .clamp(0., dialog.settings_scroll_limit);
        }
        true
    }
}
