use super::{overlay, settings::validate_overlay};
use crate::app::{
    Action, App, Choice, Command, Dialog, MenuAnchor,
    app_settings::shortcuts::{ShortcutOverride, Shortcuts},
    settings::Page,
};
use shrimply_i18n::text;
use std::{rc::Rc, sync::LazyLock};

static PRESETS: LazyLock<Box<[(&str, Shortcuts)]>> = LazyLock::new(|| {
    overlay::PRESETS
        .iter()
        .map(|&(name, source)| {
            (
                name,
                parse(source).unwrap_or_else(|error| panic!("{name}: {error}")),
            )
        })
        .collect()
});

fn parse(source: &str) -> Result<Shortcuts, String> {
    let mut next = Shortcuts {
        overrides: overlay::decode(source)?
            .into_iter()
            .map(|(id, chords)| (id, ShortcutOverride(chords)))
            .collect(),
    };
    validate_overlay(&mut next)?;
    Ok(next)
}

pub(super) fn name(current: &Shortcuts) -> Option<&'static str> {
    PRESETS
        .iter()
        .find_map(|(label, map)| (map == current).then_some(*label))
}

#[derive(Clone, Copy)]
pub(in crate::app) enum FileAction {
    Import,
    Export,
}

impl FileAction {
    pub(in crate::app) const NAME: &'static str = "shrimply-shortcuts.toml";

    pub(in crate::app) fn label(self) -> std::borrow::Cow<'static, str> {
        match self {
            Self::Import => text("Import Shortcuts…"),
            Self::Export => text("Export Shortcuts…"),
        }
    }
}

impl App {
    pub(in crate::app) fn shortcut_presets(&mut self, anchor: Action) {
        let current = Shortcuts::current(&self.app_settings);
        let mut choices: Vec<_> = PRESETS
            .iter()
            .map(|(label, map)| {
                Choice::new(*label, Command::UseShortcuts(Rc::new(map.clone())))
                    .selected(map == &current)
            })
            .collect();
        let mut state = nori_ui::DropdownState::default();
        state.section_before(choices.len());
        choices.extend(
            [FileAction::Import, FileAction::Export]
                .map(|file| Choice::new(file.label(), Command::ShortcutFile(file))),
        );
        self.open_dropdown(MenuAnchor::Control(anchor), choices, None, state);
    }

    pub(in crate::app) fn export_shortcuts(&self) -> Result<String, String> {
        let mut current = Shortcuts::current(&self.app_settings);
        validate_overlay(&mut current)?;
        let bindings = current
            .overrides
            .into_iter()
            .map(|(id, chords)| (id, overlay::BindingValue::from(chords.0)))
            .collect();
        toml::to_string(&overlay::Overlay { bindings }).map_err(|e| e.to_string())
    }

    pub(in crate::app) fn import_shortcuts(&mut self, source: &str) -> Result<(), String> {
        self.use_shortcuts(Rc::new(parse(source)?))
    }

    pub(in crate::app) fn use_shortcuts(&mut self, map: Rc<Shortcuts>) -> Result<(), String> {
        let Some(Page::Shortcuts(key)) = self
            .ui
            .dialog
            .as_ref()
            .or_else(|| self.ui.modal_parents.last())
            .and_then(|d| d.panel.as_ref())
            .map(|p| p.category)
        else {
            return Err(text("Shortcut settings are unavailable.").into_owned());
        };
        if self.ui.dialog.is_some() {
            let current = Shortcuts::current(&self.app_settings);
            if current == *map {
                return Ok(());
            }
            if name(&current).is_none() {
                self.ui.push_modal(
                    Dialog::single(
                        text("Replace custom shortcuts?"),
                        text("Replace"),
                        Command::UseShortcuts(map),
                    )
                    .message(text("Export your shortcuts first to keep a copy."))
                    .cancel(),
                );
                return Ok(());
            }
        }
        Shortcuts::update(&self.app_settings, |next| {
            *next = Rc::unwrap_or_clone(map);
            Ok(())
        })?;
        self.show_settings(Page::Shortcuts(key));
        Ok(())
    }
}
