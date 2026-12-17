use std::{collections::BTreeMap, fmt};

#[cfg(target_arch = "wasm32")]
use crate::write_string;
use crate::{SharedPreferences, read_string_or_default};
use shrimply_i18n::{text, text_args};

const SETTINGS_KEY: &str = "keyboard_shortcuts";

/// Stored shortcut override: `null` (cleared), a single chord string, or multiple chords.
#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct ShortcutOverride(pub Vec<String>);

impl ShortcutOverride {
    pub fn empty() -> Self {
        Self(Vec::new())
    }

    pub fn single(chord: String) -> Self {
        Self(vec![chord])
    }
}

impl AsRef<[String]> for ShortcutOverride {
    fn as_ref(&self) -> &[String] {
        &self.0
    }
}

impl serde::Serialize for ShortcutOverride {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self.0.as_slice() {
            [] => serializer.serialize_none(),
            [single] => serializer.serialize_str(single),
            many => many.serialize(serializer),
        }
    }
}

impl<'de> serde::Deserialize<'de> for ShortcutOverride {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(serde::Deserialize)]
        #[serde(untagged)]
        enum Raw {
            Single(String),
            Multiple(Vec<String>),
        }
        Ok(match Option::<Raw>::deserialize(deserializer)? {
            None => Self::empty(),
            Some(Raw::Single(chord)) if chord.is_empty() => Self::empty(),
            Some(Raw::Single(chord)) => Self::single(chord),
            Some(Raw::Multiple(chords)) => Self(chords),
        })
    }
}

#[derive(Default, Clone, PartialEq, Eq)]
pub struct Shortcuts {
    pub overrides: BTreeMap<String, ShortcutOverride>,
}

impl Shortcuts {
    pub(crate) fn load(conn: Option<&crate::Connection>) -> Self {
        let overrides = conn
            .and_then(|conn| {
                let raw = read_string_or_default(conn, SETTINGS_KEY, "{}", |v| {
                    serde_json::from_str::<BTreeMap<String, ShortcutOverride>>(v).is_ok()
                });
                serde_json::from_str(&raw).ok()
            })
            .unwrap_or_default();
        Self { overrides }
    }

    pub fn current(store: &SharedPreferences) -> Self {
        store.borrow().snapshot.shortcuts.clone()
    }

    pub fn update(
        store: &SharedPreferences,
        edit: impl FnOnce(&mut Self) -> Result<(), String>,
    ) -> Result<(), String> {
        let save_err = |e: &dyn fmt::Display| {
            text_args(
                "Could not save shortcuts: %{error}",
                &[("error", e.to_string())],
            )
        };
        let mut state = store.borrow_mut();
        let conn = state
            .conn
            .as_mut()
            .ok_or_else(|| text("Shortcut settings are unavailable.").into_owned())?;
        #[cfg(target_arch = "wasm32")]
        let next = {
            let mut next = Shortcuts::load(Some(conn));
            edit(&mut next)?;
            write_string(
                conn,
                SETTINGS_KEY,
                &serde_json::to_string(&next.overrides).expect("serialize shortcut settings"),
            )
            .map_err(|e| save_err(&e))?;
            next
        };
        #[cfg(not(target_arch = "wasm32"))]
        let next = shrimply_rpc::db::run(shrimply_rpc::db::write_tx(
            conn,
            |e| save_err(&e),
            async |tx| {
                let mut next = Shortcuts {
                    overrides: crate::read_raw_async(tx, SETTINGS_KEY)
                        .await
                        .ok()
                        .flatten()
                        .and_then(|v| serde_json::from_str(&v).ok())
                        .unwrap_or_default(),
                };
                edit(&mut next)?;
                let encoded =
                    serde_json::to_string(&next.overrides).expect("serialize shortcut settings");
                crate::write_string_async(tx, SETTINGS_KEY, &encoded)
                    .await
                    .map_err(|e| save_err(&e))?;
                Ok(next)
            },
        ))?;
        if next != state.snapshot.shortcuts {
            state.snapshot.shortcuts = next;
            crate::notify_listeners(state);
        }
        Ok(())
    }
}
