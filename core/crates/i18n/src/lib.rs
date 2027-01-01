use rust_i18n::t;
use std::borrow::Cow;

rust_i18n::i18n!("locales", fallback = "en");

include!(concat!(env!("OUT_DIR"), "/languages.rs"));

pub fn language_index(key: &str) -> Option<usize> {
    LANGUAGES.iter().position(|&(code, _)| code == key)
}

pub fn apply_language<I: Iterator<Item = String>>(preference: &str, system: impl FnOnce() -> I) {
    if preference != SYSTEM && language_index(preference).is_some() {
        rust_i18n::set_locale(preference);
        return;
    }
    let locale = system()
        .map(|locale| normalize_locale(&locale))
        .find(|locale| locale != SYSTEM && language_index(locale).is_some());
    rust_i18n::set_locale(locale.as_deref().unwrap_or(DEFAULT_LOCALE));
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
        let traditional = !parts.clone().any(|part| part == "hans")
            && parts.any(|part| matches!(part, "hant" | "tw" | "hk" | "mo"));
        return if traditional { "zh-TW" } else { "zh-CN" }.to_string();
    }
    if language == "iw" {
        return "he".to_string();
    }
    language.to_string()
}
