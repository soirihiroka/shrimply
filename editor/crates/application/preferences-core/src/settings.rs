//! Shared settings commands, search, and page builders for Nori.

#[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
pub mod copilot;
#[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
mod desktop;
#[cfg(any(target_os = "linux", target_os = "macos", windows))]
mod nonfree;
#[cfg(not(target_arch = "wasm32"))]
mod trust;

use crate::{
    self as preferences, SharedPreferences,
    remote::{
        ActionTarget, ControlKind, FormTarget, SearchResult, ServerConfigPanel, ServerKind,
        SettingsAction, SettingsCommand, SettingsDocument, SettingsGroup, SettingsPage,
        SettingsRow,
    },
};
use shrimply_i18n::text;
use std::path::Path;

pub fn project_navigation(query: &str, location: &str, history: bool) -> SettingsDocument {
    let page = |id, label, icon, color, fields: &[(&str, &[&str])]| {
        let rows = fields
            .iter()
            .map(|(label, keywords)| {
                SettingsRow::text(text(label), "")
                    .keywords(keywords.iter().map(|&k| k.to_owned()).collect())
            })
            .collect();
        SettingsPage::new(id, label, icon, color, vec![SettingsGroup::new("", rows)])
    };
    let mut pages = vec![
        page(
            "project",
            "Settings",
            "sliders-symbolic",
            "#455DA5",
            &[
                ("Frame Rate", &["FPS"]),
                ("Resolution", &["width", "height", "canvas"]),
                ("Tags", &[]),
            ],
        ),
        page(
            "info",
            "Info",
            "dialog-information-symbolic",
            "#336AC6",
            &[
                ("Tracks", &[]),
                ("Duration", &[]),
                (location, &["Location"]),
            ],
        ),
    ];
    if history {
        pages.push(SettingsPage::new(
            "history",
            "History",
            "document-open-recent-symbolic",
            "#7651A6",
            Vec::new(),
        ));
    }
    category_search(SettingsDocument::new(pages), query)
}

pub fn category_search(mut document: SettingsDocument, query: &str) -> SettingsDocument {
    register_search(&mut document, &query.trim().to_lowercase());
    document
}

pub type ComputeProbe = async_channel::Receiver<Result<String, String>>;

pub fn probe_compute_server(input: &str) -> Result<ComputeProbe, String> {
    let url = preferences::normalize_server_url(input).map_err(str::to_owned)?;
    let (sender, receiver) = async_channel::bounded(1);
    let done = move |result: Result<preferences::ServerStatus, String>| {
        let _ = sender
            .try_send(result.map(|status| preferences::present_compute_server(&status).summary));
    };
    #[cfg(not(target_arch = "wasm32"))]
    std::thread::spawn(move || done(preferences::compute_server_status(&url)));
    #[cfg(target_arch = "wasm32")]
    wasm_bindgen_futures::spawn_local(async move {
        done(preferences::compute_server_status(&url).await)
    });
    Ok(receiver)
}

#[derive(Default)]
pub struct Preferences {
    pub extra_cache_bytes: u64,
    search_query: String,
    preferences: preferences::remote::PreferencesUi,
    #[cfg(not(target_arch = "wasm32"))]
    trust: trust::Sources,
    inference_config: Option<String>,
    #[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
    desktop: desktop::Settings,
}

impl Preferences {
    pub fn poll_servers(&mut self) -> bool {
        self.preferences.poll_servers()
    }

    pub fn has_pending_changes(&self) -> bool {
        #[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
        if self.desktop.pending() {
            return true;
        }
        #[cfg(target_arch = "wasm32")]
        return self.preferences.pending();
        #[cfg(not(target_arch = "wasm32"))]
        false
    }

    pub fn snapshot(&mut self, store: &SharedPreferences) -> SettingsDocument {
        self.snapshot_with(store, |_| {})
    }

    pub fn snapshot_with(
        &mut self,
        store: &SharedPreferences,
        decorate: impl FnOnce(&mut SettingsDocument),
    ) -> SettingsDocument {
        let mut document = self.preferences.snapshot(store);
        decorate(&mut document);
        if let Some(url) = &self.inference_config {
            if preferences::snapshot(store)
                .compute_server_urls
                .contains(url)
            {
                document.server_config = Some(ServerConfigPanel {
                    title: text("Inference Server Config").into_owned(),
                    groups: self.preferences.server_config(url),
                });
            } else {
                self.inference_config = None;
            }
        }
        #[cfg(target_arch = "wasm32")]
        let (label, bytes) = ("Video", self.extra_cache_bytes);
        #[cfg(not(target_arch = "wasm32"))]
        let (label, bytes) = {
            *document
                .page_mut("preferences:trust")
                .expect("Trust settings page") = self.trust.page();
            (
                "Downloaded assets",
                shrimply_asset::remote::cached_bytes() as u64 + self.extra_cache_bytes,
            )
        };
        let display = if bytes > 0 && bytes < 1024 * 1024 {
            format!("{} KiB", bytes.div_ceil(1024))
        } else {
            format!("{:.1} MiB", bytes as f64 / (1024.0 * 1024.0))
        };
        *document
            .page_mut("preferences:cache")
            .expect("Cache settings page") = SettingsPage::for_preference(
            preferences::PreferencePage::Cache,
            vec![
                SettingsGroup::new(label, vec![SettingsRow::text(text("Cached"), display)])
                    .with_header_action(
                        SettingsAction::command(
                            text("Clear cache"),
                            SettingsCommand::HttpCacheClear,
                        )
                        .icon("user-trash-symbolic")
                        .enabled(bytes != 0),
                    ),
            ],
        );
        #[cfg(not(target_arch = "wasm32"))]
        self.trust.decorate(&mut document);
        #[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
        self.desktop.decorate(store, &mut document);
        register_search(&mut document, &self.search_query);
        document
    }

    pub fn apply_with_path(
        &mut self,
        store: &SharedPreferences,
        command: SettingsCommand,
        path: Option<&Path>,
    ) -> Result<(), String> {
        let _ = path;
        if let SettingsCommand::CategorySearch { query } = command {
            self.search_query = query.trim().to_lowercase();
            return Ok(());
        }
        match command {
            #[cfg(not(target_arch = "wasm32"))]
            SettingsCommand::HttpCacheClear => shrimply_asset::remote::clear_cache(),
            SettingsCommand::PreferencesClose => {
                #[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
                self.desktop.close();
                #[cfg(not(target_arch = "wasm32"))]
                {
                    self.trust = Default::default();
                }
                self.inference_config = None;
            }
            SettingsCommand::ServerConfig {
                kind: ServerKind::Inference,
                url,
            } => {
                if !preferences::snapshot(store)
                    .compute_server_urls
                    .iter()
                    .any(|i| i == &url)
                {
                    return Err("Server selection is no longer available".into());
                }
                self.preferences.check_server(&url);
                self.inference_config = Some(url);
            }
            SettingsCommand::ServerConfigClose => self.inference_config = None,
            #[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
            command @ (SettingsCommand::DesktopBlenderPick
            | SettingsCommand::DesktopBlenderCancel
            | SettingsCommand::DesktopBlenderClear
            | SettingsCommand::DesktopBlenderSet
            | SettingsCommand::DesktopCliInstall
            | SettingsCommand::DesktopCopilotInstall
            | SettingsCommand::DesktopCopilotLogin
            | SettingsCommand::DesktopCopilotLogout
            | SettingsCommand::DesktopCopilotCancel { .. }
            | SettingsCommand::DesktopCopilotBrowserOpened { .. }
            | SettingsCommand::DesktopCopilotMessage { .. }
            | SettingsCommand::DesktopCopilotSetInline { .. }
            | SettingsCommand::DesktopCodecInstall { .. }
            | SettingsCommand::DesktopCodecCancel
            | SettingsCommand::DesktopCodecAccept
            | SettingsCommand::DesktopCodecEnable { .. }) => {
                self.desktop.apply(store, &command, path)?;
            }
            SettingsCommand::FontSelectNative { family } => {
                if family.name().trim().is_empty() {
                    return Err("Font family is required".into());
                }
                preferences::set_default_text_font_family(store, family.clone());
                if preferences::snapshot(store).default_text_font_family != family {
                    return Err(text("Could not save the default text font").into_owned());
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            command @ (SettingsCommand::TrustPick { .. }
            | SettingsCommand::TrustCancel { .. }
            | SettingsCommand::TrustAdd { .. }
            | SettingsCommand::TrustRemove { .. }
            | SettingsCommand::TrustInfo { .. }
            | SettingsCommand::TrustShow { .. }
            | SettingsCommand::DialogClose) => {
                self.trust.apply(&command, path)?;
            }
            command => {
                if let Some((previous, updated_url)) = self.preferences.apply(store, &command)?
                    && let Some(url) = &mut self.inference_config
                    && previous == *url
                {
                    *url = updated_url;
                }
            }
        }
        Ok(())
    }
}

fn action_terms<'a>(action: &'a SettingsAction, words: &mut Vec<&'a str>) {
    words.push(&action.label);
    if let ActionTarget::Form(FormTarget::Confirm(prompt)) = &action.target {
        words.push(&prompt.title);
        for choice in &prompt.choices {
            action_terms(choice, words);
        }
    }
}

fn row_terms<'a>(row: &'a SettingsRow, words: &mut Vec<&'a str>) {
    words.extend([row.label.as_str(), row.subtitle.as_str()]);
    words.extend(row.search_keywords.iter().map(String::as_str));
    match &row.kind {
        ControlKind::Text(display)
        | ControlKind::Font { display, .. }
        | ControlKind::Shortcut { display, .. } => words.push(display),
        ControlKind::Choice {
            display, choices, ..
        } => {
            words.push(display);
            for choice in choices {
                action_terms(choice, words);
            }
        }
        ControlKind::Actions(actions) => {
            for action in actions {
                action_terms(action, words);
            }
        }
        ControlKind::Loading
        | ControlKind::Toggle { .. }
        | ControlKind::Number { .. }
        | ControlKind::Color { .. }
        | ControlKind::List { .. } => {}
    }
}

fn matches_words(query: &str, words: &[&str]) -> bool {
    let haystack = words.join(" ").to_lowercase();
    query.split_whitespace().all(|word| haystack.contains(word))
}

fn register_search(document: &mut SettingsDocument, query: &str) {
    if query.is_empty() {
        document.search_results = None;
        return;
    }
    let mut results = Vec::new();
    let mut push = |category: &str, label: &str, context: &str, icon: &str, section, row| {
        results.push(SearchResult {
            category: category.to_owned(),
            label: label.to_owned(),
            context: context.to_owned(),
            icon: icon.to_owned(),
            section,
            row,
        });
    };
    if let Some(header) = &document.header_action {
        let mut words = Vec::new();
        action_terms(&header.action, &mut words);
        if matches_words(query, &words)
            && let Some(page) = document
                .pages
                .iter()
                .find(|p| header.category.as_deref().is_none_or(|id| id == p.id))
        {
            push(&page.id, &header.action.label, "", &page.icon, 0, None);
        }
    }
    for page in &document.pages {
        if matches_words(query, &[&page.label]) {
            push(&page.id, &page.label, "", &page.icon, 0, None);
        }
        if !page.searchable {
            continue;
        }
        for (section, group) in page.groups.iter().enumerate() {
            if !group.label.is_empty()
                && group.label != page.label
                && matches_words(query, &[&page.label, &group.label])
            {
                push(&page.id, &group.label, &page.label, &page.icon, section, None);
            }
            let context = if group.label.is_empty() || group.label == page.label {
                page.label.clone()
            } else {
                format!("{} › {}", page.label, group.label)
            };
            if let Some(action) = &group.header_action
                && !action.label.is_empty()
            {
                let mut words = vec![page.label.as_str(), group.label.as_str()];
                action_terms(action, &mut words);
                if matches_words(query, &words) {
                    push(&page.id, &action.label, &context, &page.icon, section, None);
                }
            }
            for (index, row) in group.rows.iter().enumerate() {
                if row.label.is_empty() {
                    continue;
                }
                let mut words = vec![page.label.as_str(), group.label.as_str()];
                row_terms(row, &mut words);
                if matches_words(query, &words) {
                    push(&page.id, &row.label, &context, &page.icon, section, Some(index));
                }
            }
        }
    }
    document.search_results = Some(results);
}
