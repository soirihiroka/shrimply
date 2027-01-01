use std::{env, fs, path::PathBuf};

fn main() {
    // rust-i18n reads these files during macro expansion, outside rustc's dep-info.
    println!("cargo::rerun-if-changed=locales");
    println!("cargo::rerun-if-changed=languages.toml");

    let config: toml::Table = toml::from_str(include_str!("languages.toml")).unwrap();
    let default = config["default"].as_str().unwrap();
    let system = &config["system"];
    let languages: Vec<_> = std::iter::once(system)
        .chain(config["locales"].as_array().unwrap())
        .map(|item| {
            (
                item["code"].as_str().unwrap(),
                item["name"].as_str().unwrap(),
            )
        })
        .collect();
    let system = languages[0].0;
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(
        out.join("languages.rs"),
        format!(
            "const DEFAULT_LOCALE: &str = {default:?};
             pub const SYSTEM: &str = {system:?};
             pub const LANGUAGES: &[(&str, &str)] = &{languages:?};"
        ),
    )
    .unwrap();
}
