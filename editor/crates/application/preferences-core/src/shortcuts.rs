use std::{collections::BTreeMap, fmt};

#[cfg(target_arch = "wasm32")]
use crate::write_string;
use crate::{SharedPreferences, read_string_or_default};
use shrimply_i18n::{text, text_args};

const SETTINGS_KEY: &str = "keyboard_shortcuts";

#[derive(Default, Clone, PartialEq, Eq)]
pub struct Shortcuts {
    pub overrides: BTreeMap<String, Option<String>>,
}

impl Shortcuts {
    pub(crate) fn load(conn: Option<&crate::Connection>) -> Self {
        let overrides = conn
            .and_then(|conn| {
                let raw = read_string_or_default(conn, SETTINGS_KEY, "{}", |v| {
                    serde_json::from_str::<BTreeMap<String, Option<String>>>(v).is_ok()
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
