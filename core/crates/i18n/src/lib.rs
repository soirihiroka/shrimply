use rust_i18n::t;
use std::borrow::Cow;

rust_i18n::i18n!("locales", fallback = "en");

const DEFAULT_LOCALE: &str = "en";
const SUPPORTED_LOCALES: &[&str] = &[
    "en", "es", "fr", "de", "ja", "zh-CN", "zh-TW", "ko", "pt", "ru", "tr", "it", "id", "pl", "ar",
    "vi", "hi", "he",
];

pub fn init_system_locale() {
    let mut candidates = Vec::new();
    for variable in ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(value) = std::env::var(variable) {
            candidates.extend(value.split(':').map(str::to_string));
        }
    }
    init_locales(&candidates);
}

/// Native hosts with no locale environment (including Android) supply their
/// ordered language preferences to the same normalization and fallback logic.
pub fn init_locales(candidates: &[String]) {
    let locale = candidates
        .iter()
        .map(|locale| normalize_locale(locale))
        .find(|locale| SUPPORTED_LOCALES.contains(&locale.as_str()))
        .unwrap_or_else(|| DEFAULT_LOCALE.to_string());
    rust_i18n::set_locale(&locale);
}

pub fn current_locale() -> String {
    rust_i18n::locale().to_string()
}

pub fn text(key: &str) -> Cow<'_, str> {
    t!(key)
}

pub fn text_args(key: &str, args: &[(&str, String)]) -> String {
    let translated = text(key);
    let patterns = args.iter().map(|(name, _)| *name).collect::<Vec<_>>();
    let values = args
        .iter()
        .map(|(_, value)| value.clone())
        .collect::<Vec<_>>();
    rust_i18n::replace_patterns(&translated, &patterns, &values)
}

fn normalize_locale(locale: &str) -> String {
    let locale = locale
        .split('.')
        .next()
        .unwrap_or(locale)
        .replace('_', "-")
        .to_ascii_lowercase();
    let mut parts = locale.split(['-', '@']);
    let language = parts.next().unwrap_or(DEFAULT_LOCALE);
    if language == "zh" {
        return if parts.any(|part| matches!(part, "hant" | "tw" | "hk" | "mo")) {
            "zh-TW"
        } else {
            "zh-CN"
        }
        .to_string();
    }
    if language == "iw" {
        return "he".to_string();
    }
    language.to_string()
}
